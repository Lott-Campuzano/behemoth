#!/usr/bin/env node
/* FLMX — pruebas unitarias de negocio, catálogo y seguridad.
   Se ejecutan sin red y sin navegador: solo leen el repositorio y el dist.
   Behemoth las invoca automáticamente si existen (`run-qa.mjs`). */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { validateProject } from "../tools/validate.mjs";
import { readLicenseIds } from "../tools/catalog.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const results = [];
let failed = 0;

async function test(name, fn) {
  try {
    const detail = await fn();
    results.push({ name, ok: true, detail: detail || "" });
    console.log(`  [PASS] ${name}${detail ? ` — ${detail}` : ""}`);
  } catch (error) {
    failed += 1;
    results.push({ name, ok: false, detail: error.message });
    console.error(`  [FAIL] ${name} — ${error.message}`);
  }
}

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function readJson(rel) {
  return JSON.parse(fs.readFileSync(path.join(ROOT, rel), "utf8"));
}

function readText(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function walk(dir, filter = () => true, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(full, filter, out);
    else if (filter(full)) out.push(full);
  }
  return out;
}

const rel = (full) => path.relative(ROOT, full).replaceAll("\\", "/");

/* — URLs y texto — */

const PRIVATE_V4 =
  /^(?:0\.|10\.|100\.(?:6[4-9]|[7-9]\d|1[01]\d|12[0-7])\.|127\.|169\.254\.|172\.(?:1[6-9]|2\d|3[01])\.|192\.0\.0\.|192\.0\.2\.|192\.168\.|198\.(?:18|19)\.|198\.51\.100\.|203\.0\.113\.|224\.|225\.|226\.|227\.|228\.|229\.|23\d\.|24\d\.|25[0-5]\.)/;
const UNSAFE_TEXT = /[\u0000-\u001f\u007f\u200e\u200f\u202a-\u202e\u2066-\u2069]/;
const ACTIVE_TAG = /<\s*(?:script|iframe|object|embed|svg)\b|javascript:[^\s]|on(?:error|load|click|mouseover|focus)\s*=/i;

function isSafeHttpsUrl(value) {
  if (typeof value !== "string" || !value) return false;
  let url;
  try {
    url = new URL(value);
  } catch {
    return false;
  }
  if (url.protocol !== "https:") return false;
  if (url.username || url.password) return false;
  const host = url.hostname.toLowerCase();
  if (!host || host.includes("xn--")) return false;
  if (host === "localhost" || host.endsWith(".localhost")) return false;
  if (host.startsWith("[")) {
    const inner = host.slice(1, -1);
    if (
      inner === "::" ||
      inner === "::1" ||
      inner.startsWith("::ffff:") ||
      inner.startsWith("fe80:") ||
      inner.startsWith("fc") ||
      inner.startsWith("fd")
    ) {
      return false;
    }
  }
  if (PRIVATE_V4.test(host)) return false;
  if (UNSAFE_TEXT.test(value)) return false;
  return true;
}

function collectUrlStrings(value, keyPath = "", out = []) {
  if (typeof value === "string") {
    const isUrlField = /(?:^|\.)(?:url|repo|homepage|photo|poster|link)$/i.test(keyPath);
    if (/^https?:\/\//i.test(value)) out.push([keyPath, value]);
    else if (isUrlField && value && !value.startsWith("/") && !value.startsWith("#") && !value.startsWith("data:")) {
      out.push([keyPath, value]);
    }
  } else if (Array.isArray(value)) {
    value.forEach((item, index) => collectUrlStrings(item, `${keyPath}[${index}]`, out));
  } else if (value && typeof value === "object") {
    for (const [key, item] of Object.entries(value)) {
      collectUrlStrings(item, keyPath ? `${keyPath}.${key}` : key, out);
    }
  }
  return out;
}

function collectStrings(value, out = []) {
  if (typeof value === "string") out.push(value);
  else if (Array.isArray(value)) value.forEach((item) => collectStrings(item, out));
  else if (value && typeof value === "object") Object.values(value).forEach((item) => collectStrings(item, out));
  return out;
}

/* — Datos — */

const catalog = readJson("src/data/catalog.json");
const credits = readJson("src/data/credits.json");
const fonts = readJson("src/data/font-sources.json");
const grants = readJson("data/license-grants.json");
const queue = readJson("tools/inbox/queue.json");
const latest = readJson("tools/inbox/latest.json");

const CATEGORY_IDS = ["fonts", "video", "audio", "color", "textures", "design", "extensions", "code", "stock", "tools"];
const OPEN_LICENSES = new Set([
  "CC0-1.0",
  "PUBLIC-DOMAIN",
  "MIT",
  "ISC",
  "0BSD",
  "Unlicense",
  "Zlib",
  "BSL-1.0",
  "EPL-2.0",
  "EUPL-1.2",
  "Apache-2.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "OFL-1.1",
  "CC-BY-3.0",
  "CC-BY-4.0",
  "CC-BY-SA-4.0",
  "GPL-2.0",
  "GPL-3.0",
  "LGPL-2.1",
  "LGPL-3.0",
  "MPL-2.0",
  "AGPL-3.0",
]);

console.log("\nFLMX · pruebas unitarias\n───────────────────────");

/* 1. Catálogo y licencias */

const validation = await validateProject({ quiet: true });
await test("catálogo válido según tools/validate.mjs", () => {
  assert(validation.errors.length === 0, validation.errors.join("; "));
  return `${validation.stats.assets} recursos, ${validation.stats.files} archivos`;
});

await test("exactamente 1000 recursos y 10 categorías", () => {
  assert(catalog.assets.length === 1000, `hay ${catalog.assets.length} recursos`);
  const ids = catalog.categories.map((category) => category.id);
  assert(
    ids.length === 10 && CATEGORY_IDS.every((id) => ids.includes(id)),
    `categorías inesperadas: ${ids.join(", ")}`,
  );
  return `${catalog.assets.length} recursos / ${ids.length} categorías`;
});

await test("ids únicos en kebab-case y campos obligatorios completos", () => {
  const seen = new Set();
  const required = [
    "id",
    "title",
    "category",
    "origin",
    "author",
    "summary",
    "description",
    "license",
    "cost",
    "account",
    "updated",
    "verified",
  ];
  for (const asset of catalog.assets) {
    assert(/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(asset.id), `id inválido: ${asset.id}`);
    assert(!seen.has(asset.id), `id duplicado: ${asset.id}`);
    seen.add(asset.id);
    for (const key of required) {
      assert(typeof asset[key] === "string" && asset[key].trim(), `${asset.id}: falta ${key}`);
    }
    assert(["local", "external"].includes(asset.origin), `${asset.id}: origin inválido`);
    assert(
      asset.source && asset.source.site && asset.source.editor && asset.source.thanks,
      `${asset.id}: crédito incompleto`,
    );
    assert(Array.isArray(asset.tags) && asset.tags.length > 0, `${asset.id}: sin tags`);
    assert(Array.isArray(asset.formats) && asset.formats.length > 0, `${asset.id}: sin formatos`);
  }
  return `${seen.size} ids únicos`;
});

await test("todas las licencias del catálogo son abiertas (23 del registro)", async () => {
  const declared = await readLicenseIds();
  assert(declared.size === OPEN_LICENSES.size, `licenses.ts declara ${declared.size} licencias`);
  for (const id of OPEN_LICENSES) {
    assert(declared.has(id), `falta licencia abierta en licenses.ts: ${id}`);
  }
  for (const asset of catalog.assets) {
    assert(OPEN_LICENSES.has(asset.license), `${asset.id}: licencia no abierta (${asset.license})`);
  }
  const used = new Set(catalog.assets.map((asset) => asset.license));
  return `${used.size} licencias abiertas usadas`;
});

await test("externos sin binarios y locales existentes dentro de su categoría", () => {
  const categoryById = new Map(catalog.categories.map((category) => [category.id, category]));
  const external = catalog.assets.filter((asset) => asset.origin === "external");
  const local = catalog.assets.filter((asset) => asset.origin === "local");
  assert(external.length > 0 && local.length > 0, "deben existir recursos externos y locales");
  for (const asset of external) {
    assert(!Array.isArray(asset.files) || asset.files.length === 0, `${asset.id}: externo con files`);
  }
  for (const asset of local) {
    assert(Array.isArray(asset.files) && asset.files.length > 0, `${asset.id}: local sin files`);
    const category = categoryById.get(asset.category);
    for (const file of asset.files) {
      assert(file.path.startsWith("assets/"), `${asset.id}: ruta fuera de assets/`);
      assert(file.path === file.path.replaceAll("\\", "/") && !file.path.includes(".."), `${asset.id}: ruta insegura`);
      if (category?.dir) {
        assert(file.path.startsWith(`${category.dir}/`), `${asset.id}: ${file.path} fuera de ${category.dir}/`);
      }
      const absolute = path.join(ROOT, "public", file.path);
      assert(fs.existsSync(absolute), `${asset.id}: no existe public/${file.path}`);
      const folder = path.dirname(absolute);
      const entries = fs.readdirSync(folder);
      assert(
        entries.some((entry) => /^readme\.md$/i.test(entry)),
        `${asset.id}: falta README.md en public/${path.dirname(file.path)}/`,
      );
    }
  }
  return `${external.length} externos / ${local.length} locales`;
});

await test("URLs de catálogo, créditos, fuentes, permisos y cola son https seguras", () => {
  const urls = [
    ...collectUrlStrings(catalog, "catalog"),
    ...collectUrlStrings(credits, "credits"),
    ...collectUrlStrings(fonts, "fonts"),
    ...collectUrlStrings(grants, "grants"),
    ...collectUrlStrings(queue, "queue"),
    ...collectUrlStrings(latest, "latest"),
  ];
  const bad = urls.filter(([, value]) => !isSafeHttpsUrl(value));
  assert(bad.length === 0, `URLs no seguras: ${bad.slice(0, 5).map(([key, value]) => `${key}=${value}`).join(" | ")}`);
  return `${urls.length} URLs comprobadas`;
});

await test("sin etiquetas activas ni caracteres de control en datos públicos", () => {
  const strings = [
    ...collectStrings(catalog),
    ...collectStrings(credits),
    ...collectStrings(fonts),
    ...collectStrings(queue),
  ];
  const bad = strings.filter((value) => ACTIVE_TAG.test(value) || UNSAFE_TEXT.test(value));
  assert(bad.length === 0, `contenido activo o de control: ${bad.slice(0, 3).join(" | ").slice(0, 200)}`);
  return `${strings.length} cadenas limpias`;
});

/* 2. Créditos, fuentes y permisos */

await test("credits.json: 3 perfiles verificados con foto, enlaces y método", () => {
  assert(Array.isArray(credits.profiles), "falta profiles");
  assert(credits.profiles.length === 3, `hay ${credits.profiles.length} perfiles`);
  const ids = new Set();
  for (const profile of credits.profiles) {
    for (const key of ["id", "name", "photo", "photoAlt", "how", "verified"]) {
      assert(typeof profile[key] === "string" && profile[key].trim(), `${profile.id || "?"}: falta ${key}`);
    }
    assert(!ids.has(profile.id), `perfil duplicado: ${profile.id}`);
    ids.add(profile.id);
    assert(isSafeHttpsUrl(profile.photo), `${profile.id}: foto no segura`);
    assert(Array.isArray(profile.links) && profile.links.length > 0, `${profile.id}: sin enlaces`);
    for (const link of profile.links) {
      assert(link.label && isSafeHttpsUrl(link.url), `${profile.id}: enlace inválido`);
    }
  }
  return credits.profiles.map((profile) => profile.name).join(", ");
});

await test("font-sources.json: 5 grupos y 99 sitios sin OnlineWebFonts", () => {
  assert(Array.isArray(fonts.groups) && fonts.groups.length === 5, `grupos: ${fonts.groups.length}`);
  let items = 0;
  const names = new Set();
  for (const group of fonts.groups) {
    assert(group.id && group.title && Array.isArray(group.items), `grupo inválido: ${group.id}`);
    for (const item of group.items) {
      assert(item.name && item.license && item.note, `ítem incompleto en ${group.id}`);
      assert(isSafeHttpsUrl(item.url), `${item.name}: URL inválida`);
      assert(!/onlinewebfonts/i.test(`${item.name} ${item.url}`), "OnlineWebFonts no debe estar");
      assert(!names.has(item.url), `sitio duplicado: ${item.url}`);
      names.add(item.url);
      items += 1;
    }
  }
  assert(items === 99, `se esperaban 99 sitios y hay ${items}`);
  return `${fonts.groups.length} grupos / ${items} sitios`;
});

await test("registro de permisos y cola diaria coherentes", () => {
  assert(Array.isArray(grants.grants), "grants debe ser un array");
  assert(queue.target === 1000, `queue.target = ${queue.target}`);
  assert(Array.isArray(queue.pending), "queue.pending debe ser un array");
  assert(queue.pending.length === 1000, `pending = ${queue.pending.length}`);
  const ids = new Set();
  for (const item of queue.pending) {
    assert(item.id && item.url && item.title && item.summary, `candidato incompleto: ${item.id}`);
    assert(!ids.has(item.id), `candidato duplicado: ${item.id}`);
    ids.add(item.id);
    assert(OPEN_LICENSES.has(item.license), `${item.id}: licencia no abierta (${item.license})`);
    assert(CATEGORY_IDS.includes(item.category), `${item.id}: categoría inválida (${item.category})`);
    assert(isSafeHttpsUrl(item.url), `${item.id}: url inválida`);
  }
  assert(latest.queue && latest.queue.total === queue.pending.length, "latest.queue.total no coincide con la cola");
  assert(latest.catalog && latest.catalog.assets === catalog.assets.length, "latest.catalog.assets no coincide");
  assert(latest.catalog.version === catalog.version, "latest.catalog.version no coincide");
  return `${queue.pending.length} candidatos pendientes`;
});

/* 3. Marca y reglas del proyecto */

await test("sin marca prohibida en interfaz, datos, docs ni plantillas", () => {
  const forbidden = /\bFilmix\b|\bTienda Abierta\b|\bOpenCreativa\b|\bFX\b/;
  const forbiddenLoose = /tienda abierta|opencreativa/i;
  const targets = [
    ...walk(path.join(ROOT, "src"), (file) => /\.(?:astro|ts|json|css|md)$/.test(file)),
    ...walk(path.join(ROOT, "public"), (file) => /\.(?:js|css|md|json|html|txt|webmanifest|xml)$/.test(file)),
    ...walk(path.join(ROOT, "docs"), (file) => /\.(?:md|txt)$/.test(file)),
    ...walk(path.join(ROOT, ".github"), (file) => /\.(?:md|ya?ml)$/.test(file)),
    ...["README.md", "CONTRIBUTING.md", "CODE_OF_CONDUCT.md", "SECURITY.md"]
      .map((name) => path.join(ROOT, name))
      .filter((file) => fs.existsSync(file)),
  ];
  const hits = [];
  for (const file of targets) {
    if (rel(file) === ".github/workflows/test-gate.yml") continue;
    if (/\.(?:woff2?|png|jpe?g|webp|mp3|wav|mp4|webm|svg|ttf|otf|cube|amxd|maxpat)$/i.test(file)) continue;
    const text = fs.readFileSync(file, "utf8");
    if (forbidden.test(text) || forbiddenLoose.test(text)) hits.push(rel(file));
  }
  assert(hits.length === 0, `marca prohibida en: ${hits.join(", ")}`);
  return `${targets.length} archivos revisados`;
});

await test("recursos locales propios sin marcadores de plantilla ni formato antiguo", () => {
  const files = walk(path.join(ROOT, "public", "assets"), (file) =>
    /\.(?:json|md|css|js|html|cube)$/i.test(file),
  );
  const bad = [];
  for (const file of files) {
    const text = fs.readFileSync(file, "utf8");
    if (/TU-USUARIO|filmix-vital-recipe|"author":\s*"Filmix"|#\s*Filmix\b/i.test(text)) bad.push(rel(file));
  }
  assert(bad.length === 0, `restos antiguos en: ${bad.slice(0, 6).join(", ")}`);
  assert(!fs.existsSync(path.join(ROOT, "public/assets/bitcrush.js")), "bitcrush.js huérfano debe estar eliminado");
  return `${files.length} archivos locales revisados`;
});

await test("Behemoth vendorizado con licencia MIT, commit fijado y ficha en catálogo", () => {
  const dir = path.join(ROOT, "tools", "behemoth");
  for (const name of ["LICENSE", "README.md", "FLMX.md", "package.json", "bin/scan-malware.mjs", "bin/run-qa.mjs"]) {
    assert(fs.existsSync(path.join(dir, name)), `falta tools/behemoth/${name}`);
  }
  const license = readText("tools/behemoth/LICENSE");
  assert(/MIT License/i.test(license), "LICENSE no parece MIT");
  const vendorPkg = readJson("tools/behemoth/package.json");
  assert(vendorPkg.license === "MIT", `package.json license = ${vendorPkg.license}`);
  const doc = readText("tools/behemoth/FLMX.md");
  assert(doc.includes("fd88654982c18d4e3195d7fc94d96a0d453c61d8"), "FLMX.md no fija el commit de Behemoth");
  assert(/pathToFileURL/.test(readText("tools/behemoth/bin/scan-malware.mjs")), "falta el parche Windows");
  const pkg = readJson("package.json");
  assert(pkg.scripts["behemoth:qa"] && pkg.scripts["behemoth:verify"], "faltan scripts behemoth en package.json");
  const asset = catalog.assets.find((item) => item.id === "repo-behemoth");
  assert(asset && asset.license === "MIT" && asset.repo, "repo-behemoth no está en el catálogo");
  return "MIT · commit fijado";
});

await test("Nuke y la app Affinity no entran; librerías abiertas sí", () => {
  const banned = /\bnuke\b/i;
  const affinityApp = /(?:affinity\.serif\.com|blackmagicdesign\.com)/i;
  for (const asset of catalog.assets) {
    const identity = `${asset.id} ${asset.title} ${asset.source?.site} ${asset.source?.url}`;
    assert(!banned.test(identity), `Nuke presente: ${asset.id}`);
    assert(!affinityApp.test(`${asset.source?.url || ""} ${asset.repo || ""}`), `app cerrada presente: ${asset.id}`);
  }
  const required = ["design-threejs", "design-freecad", "design-artcraft"];
  for (const id of required) {
    const asset = catalog.assets.find((item) => item.id === id);
    assert(asset && asset.origin === "external", `falta librería abierta ${id}`);
    assert(OPEN_LICENSES.has(asset.license), `${id}: licencia no abierta`);
  }
  return required.join(", ");
});

await test("Inter y JetBrains Mono son las únicas fuentes autoalojadas", () => {
  const fontsDir = path.join(ROOT, "public", "assets", "fonts");
  const files = fs.readdirSync(fontsDir).filter((name) => /\.(?:woff2?|ttf|otf)$/i.test(name)).sort();
  assert(files.length === 4, `hay ${files.length} fuentes: ${files.join(", ")}`);
  for (const name of files) {
    assert(/^(inter|jetbrains-mono)-latin(?:-ext)?\.woff2$/.test(name), `fuente no permitida: ${name}`);
  }
  const layout = readText("src/layouts/BaseLayout.astro");
  assert(!/fonts\.googleapis\.com|fonts\.gstatic\.com/.test(layout), "Google Fonts no debe cargarse");
  return files.join(", ");
});

await test("scripts npm de la compuerta declarados", () => {
  const pkg = readJson("package.json");
  for (const name of [
    "test",
    "test:unit",
    "check:types",
    "qa",
    "behemoth:qa",
    "behemoth:scan",
    "behemoth:selftest",
    "behemoth:verify",
    "test:e2e",
  ]) {
    assert(typeof pkg.scripts[name] === "string" && pkg.scripts[name].trim(), `falta script npm: ${name}`);
  }
  return "scripts completos";
});

/* Resultado */

const passed = results.filter((item) => item.ok).length;
console.log(`\nRESULTADO: ${passed}/${results.length} pruebas unitarias aprobadas`);
if (failed > 0) {
  console.error(`FALLARON ${failed} pruebas unitarias.`);
  process.exit(1);
}
console.log("OK · pruebas unitarias aprobadas.");
