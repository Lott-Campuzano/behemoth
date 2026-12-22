#!/usr/bin/env node
/**
 * Comprueba los enlaces del catálogo FLMX.
 *
 * - Revisa las páginas oficiales (`source.url`) y los enlaces de cada ficha.
 * - Con --all incluye también pósters y muestras de vídeo/audio.
 * - Marca HTTP inseguro, acortadores y archivos binarios directos.
 * - Escribe tools/link-report.json y devuelve código 1 si hay enlaces roto.
 *
 * Uso:
 *   node tools/check-links.mjs
 *   node tools/check-links.mjs --all
 *   node tools/check-links.mjs --timeout=20000 --concurrency=4
 */

import { readFile, writeFile, access } from "node:fs/promises";
import { constants } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const catalog = JSON.parse(await readFile(path.join(root, "src/data/catalog.json"), "utf8"));

const args = process.argv.slice(2);
const includeMedia = args.includes("--all");
const timeout = Number((args.find((arg) => arg.startsWith("--timeout=")) || "").split("=")[1]) || 15000;
const concurrency = Number((args.find((arg) => arg.startsWith("--concurrency=")) || "").split("=")[1]) || 6;

const SHORTENERS = new Set([
  "bit.ly",
  "cutt.ly",
  "goo.gl",
  "is.gd",
  "ow.ly",
  "rebrand.ly",
  "shorturl.at",
  "t.co",
  "tinyurl.com",
]);
const BINARY_EXT = /\.(exe|msi|msix|dmg|pkg|apk|appimage|deb|rpm|zip|rar|7z|tar|gz|iso|bin)(?:$|[?#])/i;

const targets = new Map();

function add(url, meta) {
  if (!url || typeof url !== "string") return;
  if (url.startsWith("/")) {
    targets.set(`local:${url}`, { ...meta, url, local: true });
    return;
  }
  if (!/^https?:\/\//i.test(url)) return;
  const key = url.replace(/#.*$/, "");
  if (!targets.has(key)) targets.set(key, { ...meta, url: key });
}

function collect(asset) {
  const where = { id: asset.id, title: asset.title };
  if (asset.source?.url) add(asset.source.url, { ...where, field: "source" });
  for (const link of asset.links || []) add(link.url, { ...where, field: `link:${link.label}` });
  if (includeMedia) {
    if (asset.media?.poster) add(asset.media.poster, { ...where, field: "poster", media: true });
    if (asset.media?.sample) add(asset.media.sample, { ...where, field: "sample", media: true });
  }
}

for (const asset of catalog.assets) collect(asset);

async function localExists(url) {
  const clean = decodeURIComponent(url.split("?")[0].split("#")[0]);
  const file = path.join(root, "public", clean.replace(/^\/+/, ""));
  try {
    await access(file, constants.R_OK);
    return { ok: true, status: "file", file: path.relative(root, file) };
  } catch {
    return { ok: false, status: "missing", file: path.relative(root, file) };
  }
}

async function fetchStatus(url, method) {
  const response = await fetch(url, {
    method,
    redirect: "follow",
    signal: AbortSignal.timeout(timeout),
    headers: {
      "user-agent":
        "Mozilla/5.0 (compatible; FLMX-LinkCheck/1.0; +https://github.com/Lott-Campuzano/filmix)",
      accept: "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
    },
  });
  return {
    status: response.status,
    finalUrl: response.url,
    contentType: response.headers.get("content-type") || "",
  };
}

async function check(item) {
  if (item.local) return { ...item, ...(await localExists(item.url)) };

  const warnings = [];
  const host = new URL(item.url).hostname.replace(/^www\./, "");
  if (item.url.startsWith("http://")) warnings.push("http sin cifrar");
  if (SHORTENERS.has(host)) warnings.push("acortador");
  if (BINARY_EXT.test(item.url)) warnings.push("descarga binaria directa");

  try {
    let result = await fetchStatus(item.url, "HEAD");
    if ([403, 405, 429, 501].includes(result.status)) {
      result = await fetchStatus(item.url, "GET");
    }
    const ok = result.status >= 200 && result.status < 400;
    return { ...item, ...result, ok, warnings };
  } catch (error) {
    try {
      const result = await fetchStatus(item.url, "GET");
      const ok = result.status >= 200 && result.status < 400;
      return { ...item, ...result, ok, warnings: [...warnings, "HEAD falló; se usó GET"] };
    } catch (second) {
      return { ...item, ok: false, status: "error", error: second.name + ": " + second.message, warnings };
    }
  }
}

const queue = [...targets.values()];
const results = [];
function worker() {
  const next = queue.shift();
  if (!next) return Promise.resolve();
  return check(next).then((result) => {
    results.push(result);
    const mark = result.ok ? "OK " : "ERR";
    const code = result.status;
    const extra = result.warnings?.length ? ` [${result.warnings.join(", ")}]` : "";
    console.log(`${mark} ${String(code).padEnd(5)} ${result.id} · ${result.field} · ${result.url}${extra}`);
    return worker();
  });
}

await Promise.all(Array.from({ length: Math.max(1, concurrency) }, worker));

results.sort((a, b) => a.id.localeCompare(b.id) || a.field.localeCompare(b.field));
const failed = results.filter((item) => !item.ok);
const warned = results.filter((item) => item.ok && item.warnings?.length);
const report = {
  checkedAt: new Date().toISOString(),
  total: results.length,
  ok: results.length - failed.length,
  failed: failed.length,
  warnings: warned.length,
  results,
};

await writeFile(path.join(root, "tools/link-report.json"), JSON.stringify(report, null, 2) + "\n", "utf8");

console.log(`\n${report.ok}/${report.total} enlaces correctos · ${report.failed} fallos · ${report.warnings} avisos`);
console.log("Informe: tools/link-report.json");

if (failed.length) process.exitCode = 1;
