#!/usr/bin/env node
/* FLMX — suite de calidad y seguridad del proyecto.
   13 dominios adaptados de ISO/IEC 25010 e ISO/IEC 27001.
   Ejecutar después de `npm run build`: node scripts/qa-suite.mjs
   Sin red: solo lee el repositorio y dist/. */

import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const DIST = path.join(ROOT, "dist");
const PUBLIC = path.join(ROOT, "public");
const SRC = path.join(ROOT, "src");

let totalChecks = 0;
let totalFails = 0;
const domainResults = [];

const rel = (full) => path.relative(ROOT, full).replaceAll("\\", "/");
const exists = (relPath) => fs.existsSync(path.join(ROOT, relPath));
const read = (relPath) => fs.readFileSync(path.join(ROOT, relPath), "utf8");
const readJson = (relPath) => JSON.parse(read(relPath));
const size = (relPath) => fs.statSync(path.join(ROOT, relPath)).size;
const kb = (bytes) => `${(bytes / 1024).toFixed(1)} KB`;

function walk(dir, filter = () => true, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(full, filter, out);
    else if (filter(full)) out.push(full);
  }
  return out;
}

function runDomain(id, title, fn) {
  const checks = [];
  const t = (name, ok, detail = "") => {
    checks.push({ name, ok: Boolean(ok), detail: String(detail || "") });
    totalChecks += 1;
    if (!ok) totalFails += 1;
  };
  try {
    fn(t);
  } catch (error) {
    t("dominio completo", false, `excepción: ${error.message}`);
  }
  const failed = checks.filter((check) => !check.ok).length;
  domainResults.push({ id, title, failed, checks: checks.length });
  console.log(`\n[${failed === 0 ? "PASS" : "FAIL"}] Dominio ${id}: ${title} (${checks.length - failed}/${checks.length})`);
  for (const check of checks) {
    console.log(`   ${check.ok ? "✓" : "✗"} ${check.name}${check.detail ? ` — ${check.detail}` : ""}`);
  }
}

/* — Utilidades compartidas — */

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

let cachedHtml = null;
function htmlFiles() {
  if (cachedHtml) return cachedHtml;
  cachedHtml = walk(DIST, (file) => file.endsWith(".html") && !rel(file).startsWith("dist/assets/")).map((file) => ({
    file,
    rel: rel(file),
    path: "/" + rel(file).replace(/^dist\//, "").replace(/index\.html$/, ""),
    html: fs.readFileSync(file, "utf8"),
  }));
  return cachedHtml;
}

const catalog = readJson("src/data/catalog.json");
const credits = readJson("src/data/credits.json");
const fonts = readJson("src/data/font-sources.json");
const grants = readJson("data/license-grants.json");
const queue = readJson("tools/inbox/queue.json");
const latest = readJson("tools/inbox/latest.json");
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
const CATEGORY_IDS = ["fonts", "video", "audio", "color", "textures", "design", "extensions", "code", "stock", "tools"];

console.log("=== FLMX · QA SUITE (13 dominios ISO/IEC 25010 & 27001) ===");

/* 1. UX */
runDomain(1, "UX y presupuesto de peso", (t) => {
  const routes = [
    "index.html",
    "catalogo/index.html",
    "pedir/index.html",
    "fuentes/index.html",
    "gracias/index.html",
    "legal/index.html",
    "novedades/index.html",
    "como-funciona/index.html",
    "owner/index.html",
    "404.html",
    "recurso/design-threejs/index.html",
  ];
  const missing = routes.filter((route) => !fs.existsSync(path.join(DIST, route)));
  t("rutas críticas generadas", missing.length === 0, missing.length ? `faltan: ${missing.join(", ")}` : `${routes.length} rutas`);

  const catalogo = read("dist/catalogo/index.html");
  const controls = [
    ["id=\"theme-toggle\"", "tema"],
    ["id=\"catalog-search\"", "búsqueda"],
    ["data-filter-category", "chips de categoría"],
    ["id=\"kit-open\"", "abrir kit"],
    ["id=\"kit-dialog\"", "diálogo de kit"],
    ["id=\"mobile-nav\"", "menú móvil"],
    ["id=\"catalog-count\"", "contador"],
  ];
  const absent = controls.filter(([needle]) => !catalogo.includes(needle)).map(([, label]) => label);
  t("controles críticos presentes en el catálogo", absent.length === 0, absent.length ? `faltan: ${absent.join(", ")}` : `${controls.length} controles`);

  const indexSize = size("dist/index.html");
  const catalogSize = size("dist/catalogo/index.html");
  const cssFiles = walk(path.join(DIST, "_astro"), (file) => file.endsWith(".css"));
  const cssMax = Math.max(0, ...cssFiles.map((file) => fs.statSync(file).size));
  const siteJs = size("dist/site.js");
  const bootJs = size("dist/theme-boot.js");
  t("index.html ≤ 120 KB", indexSize <= 120 * 1024, kb(indexSize));
  t("catálogo ≤ 2.5 MB", catalogSize <= 2.5 * 1024 * 1024, kb(catalogSize));
  t("CSS construido ≤ 120 KB", cssMax <= 120 * 1024 && cssFiles.length > 0, `${cssFiles.length} hoja(s), máx. ${kb(cssMax)}`);
  t("site.js ≤ 40 KB", siteJs <= 40 * 1024, kb(siteJs));
  t("theme-boot.js ≤ 5 KB", bootJs <= 5 * 1024, kb(bootJs));
});

/* 2. Calidad de código */
runDomain(2, "Calidad de código", (t) => {
  const astroCheck = spawnSync(process.execPath, ["node_modules/astro/bin/astro.mjs", "check"], {
    cwd: ROOT,
    encoding: "utf8",
    timeout: 180000,
  });
  const checkOutput = `${astroCheck.stdout || ""}${astroCheck.stderr || ""}`;
  t(
    "astro check sin errores",
    astroCheck.status === 0 && /0 errors/.test(checkOutput),
    astroCheck.status === 0 ? "0 errors" : checkOutput.trim().split("\n").slice(-3).join(" | ").slice(0, 200),
  );

  const runtime = [
    ...walk(SRC, (file) => /\.(?:astro|ts)$/.test(file) && !file.endsWith(".json")),
    path.join(PUBLIC, "site.js"),
    path.join(PUBLIC, "theme-boot.js"),
  ];
  const dangerous = /\beval\s*\(|new\s+Function\b|\.innerHTML\b|document\.write\b/;
  const flagged = runtime.filter((file) => dangerous.test(fs.readFileSync(file, "utf8"))).map(rel);
  t("runtime sin eval, new Function, innerHTML ni document.write", flagged.length === 0, flagged.length ? flagged.join(", ") : `${runtime.length} archivos`);

  const scripts = [
    ...walk(path.join(ROOT, "scripts"), (file) => file.endsWith(".mjs")),
    path.join(ROOT, "tools", "validate.mjs"),
    path.join(ROOT, "tools", "catalog.mjs"),
    path.join(ROOT, "tools", "discover-daily.mjs"),
    path.join(ROOT, "tools", "check-links.mjs"),
    path.join(ROOT, "tools", "behemoth", "bin", "run-qa.mjs"),
    path.join(ROOT, "tools", "behemoth", "bin", "scan-malware.mjs"),
    path.join(PUBLIC, "site.js"),
    path.join(PUBLIC, "theme-boot.js"),
  ];
  const syntaxBad = [];
  for (const file of scripts) {
    const result = spawnSync(process.execPath, ["--check", file], { cwd: ROOT, encoding: "utf8" });
    if (result.status !== 0) syntaxBad.push(`${rel(file)}: ${(result.stderr || "").split("\n")[0]}`);
  }
  t("node --check en scripts y runtime", syntaxBad.length === 0, syntaxBad.length ? syntaxBad.join(" | ") : `${scripts.length} archivos`);

  const maps = walk(DIST, (file) => file.endsWith(".map"));
  t("sin source maps en dist", maps.length === 0, `${maps.length} mapas`);

  const jsonFiles = [
    "package.json",
    "tsconfig.json",
    "src/data/catalog.json",
    "src/data/credits.json",
    "src/data/font-sources.json",
    "data/license-grants.json",
    "tools/inbox/queue.json",
    "tools/inbox/latest.json",
    "public/site.webmanifest",
  ];
  const jsonBad = [];
  for (const file of jsonFiles) {
    try {
      JSON.parse(read(file));
    } catch (error) {
      jsonBad.push(`${file}: ${error.message}`);
    }
  }
  t("JSON del proyecto válidos", jsonBad.length === 0, jsonBad.length ? jsonBad.join(" | ") : `${jsonFiles.length} archivos`);
});

/* 3. Mantenimiento */
runDomain(3, "Mantenimiento y deuda técnica", (t) => {
  const expected = [
    "src/lib/catalog.ts",
    "src/lib/licenses.ts",
    "src/lib/paths.ts",
    "src/lib/site.ts",
    "src/components/AssetCard.astro",
    "src/components/AssetDialog.astro",
    "src/components/FallbackDialog.astro",
    "src/components/KitDialog.astro",
    "src/components/MediaPreview.astro",
    "src/components/SiteFooter.astro",
    "src/components/SiteHeader.astro",
    "docs/ARCHITECTURE.md",
    "docs/PUBLISHING.md",
    "docs/REQUESTS.md",
    "docs/DISCOVERY.md",
    "docs/THEME.md",
    "docs/ASSET-SPEC.md",
    "tools/behemoth/FLMX.md",
    "tools/behemoth/LICENSE",
    ".coderabbit.yaml",
    "SECURITY.md",
  ];
  const missing = expected.filter((file) => !exists(file));
  t("módulos, componentes, docs y vendor presentes", missing.length === 0, missing.length ? `faltan: ${missing.join(", ")}` : `${expected.length} archivos`);

  const legacy = ["public/assets/site.config.js", "public/assets/theme-boot.js", "public/assets/bitcrush.js", "public/assets/catalog.js", "public/assets/catalog.json"];
  const present = legacy.filter((file) => exists(file));
  t("sin archivos legacy ni catálogo duplicado en public/assets", present.length === 0, present.length ? present.join(", ") : "limpio");

  const leftovers = [];
  for (const file of [...walk(SRC), ...walk(PUBLIC, (item) => /\.(?:js|html)$/.test(item))]) {
    const text = fs.readFileSync(file, "utf8");
    if (/FILMIX_CONFIG|assets\/catalog\.(?:js|json)/.test(text)) leftovers.push(rel(file));
  }
  t("sin referencias a configuración o catálogo legacy", leftovers.length === 0, leftovers.length ? leftovers.join(", ") : "0 referencias");
});

/* 4. Sostenibilidad */
runDomain(4, "Sostenibilidad y peso", (t) => {
  const distFiles = walk(DIST);
  const distBytes = distFiles.reduce((sum, file) => sum + fs.statSync(file).size, 0);
  const largest = distFiles.reduce((max, file) => Math.max(max, fs.statSync(file).size), 0);
  t("dist ≤ 45 MB", distBytes <= 45 * 1024 * 1024, `${(distBytes / 1024 / 1024).toFixed(2)} MB en ${distFiles.length} archivos`);
  t("archivo mayor ≤ 20 MB", largest <= 20 * 1024 * 1024, kb(largest));
  const publicCatalog = size("dist/catalogo.json");
  t("catálogo público JSON ≤ 700 KB", publicCatalog <= 700 * 1024, kb(publicCatalog));

  const woff2 = walk(DIST, (file) => file.endsWith(".woff2")).map(rel);
  const allowedFonts = /(?:inter|jetbrains-mono)-latin(?:-ext)?\.woff2$/;
  t(
    "solo 4 woff2 de Inter y JetBrains Mono",
    woff2.length === 4 && woff2.every((file) => allowedFonts.test(file)),
    woff2.length ? `${woff2.length} fuentes` : "0 fuentes",
  );

  const htmlAll = htmlFiles().map((page) => page.html).join("\n");
  t("sin Google Fonts en dist", !/fonts\.(?:googleapis|gstatic)\.com/i.test(htmlAll), "0 referencias");

  const catalogo = htmlFiles().find((page) => page.rel === "dist/catalogo/index.html").html;
  const imgs = catalogo.match(/<img\b[^>]*>/g) || [];
  const lazy = imgs.filter((tag) => /loading="lazy"/.test(tag)).length;
  const eager = imgs.filter((tag) => /loading="eager"/.test(tag)).length;
  t("imágenes lazy suficientes en catálogo", imgs.length > 0 && lazy >= imgs.length - 8, `${lazy} lazy / ${imgs.length} totales (${eager} eager)`);
  const postersBad = imgs.filter((tag) => !/decoding="async"/.test(tag) || !/referrerpolicy="no-referrer"/.test(tag));
  t("pósters con decoding=async y referrerpolicy=no-referrer", postersBad.length === 0, postersBad.length ? `${postersBad.length} sin atributos` : `${imgs.length} imágenes`);

  const css = walk(path.join(DIST, "_astro"), (file) => file.endsWith(".css")).map((file) => fs.readFileSync(file, "utf8")).join("\n");
  t("CSS respeta prefers-reduced-motion", /prefers-reduced-motion\s*:\s*reduce/.test(css), "presente");
  t(".nojekyll y 404.html en dist", fs.existsSync(path.join(DIST, ".nojekyll")) && fs.existsSync(path.join(DIST, "404.html")), "presentes");

  const localFiles = catalog.assets.filter((asset) => asset.origin === "local").flatMap((asset) => asset.files);
  const localSizes = localFiles.map((file) => fs.statSync(path.join(PUBLIC, file.path)).size);
  const localTotal = localSizes.reduce((sum, bytes) => sum + bytes, 0);
  const localMax = Math.max(0, ...localSizes);
  t("recursos locales ≤ 5 MB en total y ≤ 1 MB por archivo", localTotal <= 5 * 1024 * 1024 && localMax <= 1024 * 1024, `${kb(localTotal)} total, máx. ${kb(localMax)}`);
});

/* 5. Escalabilidad */
runDomain(5, "Escalabilidad y datos", (t) => {
  t("catálogo con 1000 recursos", catalog.assets.length === 1000, `${catalog.assets.length} recursos`);
  const ids = catalog.categories.map((category) => category.id);
  t("10 categorías con ids exactos", ids.length === 10 && CATEGORY_IDS.every((id) => ids.includes(id)), ids.join(", "));

  const missingPages = catalog.assets.filter((asset) => !fs.existsSync(path.join(DIST, "recurso", asset.id, "index.html")));
  t("cada recurso tiene ficha estática en dist", missingPages.length === 0, missingPages.length ? `${missingPages.length} faltan (${missingPages[0].id})` : "1000/1000 fichas");

  const publicJson = JSON.parse(read("dist/catalogo.json"));
  const publicIds = new Set((publicJson.assets || []).map((asset) => asset.id));
  const missingJson = catalog.assets.filter((asset) => !publicIds.has(asset.id));
  t("dist/catalogo.json contiene los 1000 recursos", (publicJson.assets || []).length === 1000 && missingJson.length === 0, `${(publicJson.assets || []).length} entradas`);

  const cards = (htmlFiles().find((page) => page.rel === "dist/catalogo/index.html").html.match(/data-asset-card(?:\s|>)/g) || []).length;
  t("catálogo renderiza 1000 tarjetas", cards === 1000, `${cards} tarjetas`);

  const sitemap = read("dist/sitemap.xml");
  const locs = new Set([...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1]));
  const sample = catalog.assets.filter((asset) => !locs.has(`https://lott-campuzano.github.io/filmix/recurso/${asset.id}/`));
  t("sitemap incluye las 1000 fichas", sample.length === 0 && locs.size === 1008, `${locs.size} URLs, ${sample.length} fichas ausentes`);

  const queueIssues = [];
  if (!Array.isArray(queue.pending) || queue.pending.length !== 1000) queueIssues.push(`pending=${queue.pending?.length}`);
  for (const item of queue.pending || []) {
    if (!OPEN_LICENSES.has(item.license)) queueIssues.push(`${item.id}: licencia ${item.license}`);
    if (!isSafeHttpsUrl(item.url)) queueIssues.push(`${item.id}: url ${item.url}`);
  }
  t("cola con 1000 candidatos abiertos y URLs seguras", queueIssues.length === 0, queueIssues.length ? queueIssues.slice(0, 3).join(" | ") : "1000 candidatos");
  t(
    "latest.json coherente con catálogo y cola",
    latest.queue?.total === queue.pending.length && latest.catalog?.assets === catalog.assets.length && latest.catalog?.version === catalog.version,
    `cola ${latest.queue?.total} · catálogo ${latest.catalog?.assets} v${latest.catalog?.version}`,
  );
});

/* 6. Ciberseguridad */
runDomain(6, "Ciberseguridad", (t) => {
  const pages = htmlFiles();
  const cspMissing = [];
  const cspWeak = [];
  const requiredDirectives = [
    "default-src 'self'",
    "script-src 'self'",
    "object-src 'none'",
    "frame-src 'none'",
    "base-uri 'self'",
    "form-action 'self'",
    "font-src 'self'",
    "connect-src 'self'",
  ];
  for (const page of pages) {
    const match = page.html.match(/<meta[^>]+http-equiv="Content-Security-Policy"[^>]+content="([^"]+)"[^>]*>/i);
    if (!match) {
      cspMissing.push(page.rel);
      continue;
    }
    const csp = match[1];
    const scriptSrc = (csp.match(/script-src([^;]*)/) || [])[1] || "";
    if (requiredDirectives.some((directive) => !csp.includes(directive)) || /unsafe-inline|unsafe-eval|\*/.test(scriptSrc)) {
      cspWeak.push(page.rel);
    }
  }
  t("CSP estricta en todos los HTML", cspMissing.length === 0 && cspWeak.length === 0, cspMissing.length || cspWeak.length ? `${cspMissing.length + cspWeak.length} páginas con CSP ausente/débil` : `${pages.length} páginas`);

  let inlineScripts = 0;
  let inlineHandlers = 0;
  let jsUris = 0;
  let activeEmbeds = 0;
  for (const page of pages) {
    for (const match of page.html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi)) {
      if (!/\bsrc=/.test(match[1]) || match[2].trim() !== "") inlineScripts += 1;
    }
    inlineHandlers += (page.html.match(/<[a-z][^>]*\son[a-z]+\s*=/gi) || []).length;
    jsUris += (page.html.match(/(?:href|src)="(?:javascript|vbscript|data:text\/html):/gi) || []).length;
    activeEmbeds += (page.html.match(/<(?:iframe|object|embed)\b/gi) || []).length;
  }
  t("sin scripts inline ni manejadores inline", inlineScripts === 0 && inlineHandlers === 0, `${inlineScripts} scripts, ${inlineHandlers} handlers`);
  t("sin URIs javascript: ni iframe/object/embed", jsUris === 0 && activeEmbeds === 0, `${jsUris} URIs, ${activeEmbeds} embeds`);

  const lock = readJson("package-lock.json");
  const packages = Object.entries(lock.packages || {});
  const badIntegrity = packages.filter(([name, meta]) => name !== "" && !meta.integrity && !meta.link && !meta.inBundle);
  const installHooks = packages.filter(([name, meta]) => meta.hasInstallScript && !/(?:^|\/)fsevents$/.test(name));
  t("package-lock v3 con integrity en todos los paquetes", lock.lockfileVersion === 3 && badIntegrity.length === 0, `${packages.length} paquetes`);
  t("sin hooks de instalación en dependencias", installHooks.length === 0, installHooks.length ? installHooks.map(([name]) => name).join(", ") : "solo fsevents opcional");
  const pkg = readJson("package.json");
  const rootHooks = ["preinstall", "install", "postinstall", "prepare"].filter((name) => pkg.scripts?.[name]);
  t("package.json sin hooks de instalación propios", rootHooks.length === 0, rootHooks.length ? rootHooks.join(", ") : "ninguno");

  const deps = { ...(pkg.dependencies || {}), ...(pkg.devDependencies || {}) };
  const allowedDeps = new Set(["@tailwindcss/vite", "astro", "tailwindcss", "@astrojs/check", "@playwright/test", "@types/node", "typescript"]);
  t("solo dependencias esperadas de Astro/Tailwind/Playwright", Object.keys(deps).every((name) => allowedDeps.has(name)), Object.keys(deps).join(", "));
  const dbSdk = /(?:^|\/)(?:@supabase\/|@firebase\/|firebase|pg|mysql2?|mongodb|prisma|drizzle-orm|better-sqlite3)(?:\/|$)/;
  const dbHits = packages.filter(([name]) => dbSdk.test(name));
  t("sin SDK de Supabase, Firebase ni bases de datos", dbHits.length === 0, dbHits.length ? dbHits.map(([name]) => name).join(", ") : "0 paquetes");

  const secretPatterns = [
    /ghp_[A-Za-z0-9]{30,}/,
    /github_pat_[A-Za-z0-9_]{20,}/,
    /AKIA[0-9A-Z]{16}/,
    /-----BEGIN (?:RSA |EC |OPENSSH |DSA )?PRIVATE KEY-----/,
    /sk_live_[A-Za-z0-9]{16,}/,
    /AIza[0-9A-Za-z_-]{30,}/,
  ];
  const excluded = new Set(["node_modules", "dist", ".git", "tools/cache", ".astro", "test-results", "playwright-report", "blob-report"]);
  const textExt = /\.(?:mjs|cjs|js|ts|tsx|json|md|ya?ml|yml|txt|astro|css|html|xml|toml|env|example|gitignore|nojekyll)$/i;
  const secretHits = [];
  function scanSecrets(dir) {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      if (excluded.has(entry.name)) continue;
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) scanSecrets(full);
      else if (textExt.test(entry.name) && fs.statSync(full).size < 1.5 * 1024 * 1024) {
        const text = fs.readFileSync(full, "utf8");
        if (secretPatterns.some((pattern) => pattern.test(text))) secretHits.push(rel(full));
      }
    }
  }
  scanSecrets(ROOT);
  t("escaneo de secretos sin hallazgos", secretHits.length === 0, secretHits.length ? secretHits.join(", ") : "0 secretos");

  const gate = exists(".github/workflows/test-gate.yml") ? read(".github/workflows/test-gate.yml") : "";
  t("npm audit en el workflow de compuerta", /npm audit --audit-level=high/.test(gate), gate ? "presente" : "falta test-gate.yml");
});

/* 7. Phishing y enlaces */
runDomain(7, "Phishing y enlaces externos", (t) => {
  const urls = [
    ...collectUrlStrings(catalog, "catalog"),
    ...collectUrlStrings(credits, "credits"),
    ...collectUrlStrings(fonts, "fonts"),
    ...collectUrlStrings(grants, "grants"),
    ...collectUrlStrings(queue, "queue"),
  ];
  const bad = urls.filter(([, value]) => !isSafeHttpsUrl(value));
  t("URLs de datos públicos solo https seguras", bad.length === 0, bad.length ? `${bad.length} no seguras: ${bad[0]?.[1]}` : `${urls.length} URLs`);

  const pages = htmlFiles();
  const badRel = [];
  for (const page of pages) {
    for (const match of page.html.matchAll(/<a\b[^>]*href="https?:\/\/[^"]*"[^>]*>/gi)) {
      const tag = match[0];
      const relAttr = (tag.match(/\brel="([^"]*)"/) || [])[1] || "";
      if (!/\bnoopener\b/.test(relAttr) || !/\bnoreferrer\b/.test(relAttr)) badRel.push(page.rel);
    }
  }
  t("enlaces externos con rel noopener noreferrer", badRel.length === 0, badRel.length ? `${badRel.length} páginas afectadas` : "todos");

  const noReferrer = pages.filter((page) => !/<meta name="referrer" content="strict-origin-when-cross-origin"/.test(page.html));
  t("meta referrer en todos los HTML", noReferrer.length === 0, noReferrer.length ? `${noReferrer.length} páginas` : `${pages.length} páginas`);

  const siteJs = read("public/site.js");
  t(
    "repoConfigured sanea el repositorio antes de abrir issues",
    /function repoConfigured\(\)/.test(siteJs) && /\\w\.-/.test(siteJs) && /TU-USUARIO/.test(siteJs) && /function issueUrl\(/.test(siteJs),
    "regex + lista negra TU-USUARIO",
  );
  const index = pages.find((page) => page.rel === "dist/index.html").html;
  t("data-repo público válido", /data-repo="Lott-Campuzano\/filmix"/.test(index), "Lott-Campuzano/filmix");
});

/* 8. Ingeniería social */
runDomain(8, "Ingeniería social y rastreo", (t) => {
  const forbidden = /\bFilmix\b|\bTienda Abierta\b|\bOpenCreativa\b|\bFX\b/;
  const loose = /tienda abierta|opencreativa/i;
  const targets = [
    ...walk(SRC, (file) => /\.(?:astro|ts|css)$/.test(file)),
    ...walk(PUBLIC, (file) => /\.(?:js|css|md|html|json|txt|webmanifest)$/.test(file)),
    ...walk(path.join(ROOT, "docs"), (file) => file.endsWith(".md")),
    ...walk(path.join(ROOT, ".github"), (file) => /\.(?:md|ya?ml)$/.test(file) && !file.endsWith("test-gate.yml")),
    ...["README.md", "CONTRIBUTING.md", "CODE_OF_CONDUCT.md", "SECURITY.md"].map((file) => path.join(ROOT, file)),
  ];
  const bradHits = [];
  const trackerHits = [];
  const trackerRe = /\bgtag\s*\(|googletagmanager|google-analytics|analytics\.js|plausible\.io|\bposthog\b|\bmixpanel\b|document\.cookie|hotjar|clarity\.ms/i;
  for (const file of targets) {
    if (!fs.existsSync(file)) continue;
    const text = fs.readFileSync(file, "utf8");
    if (forbidden.test(text) || loose.test(text)) bradHits.push(rel(file));
    if (trackerRe.test(text)) trackerHits.push(rel(file));
  }
  const distTrackers = htmlFiles().filter((page) => trackerRe.test(page.html)).map((page) => page.rel);
  const runtimeTrackers = [path.join(PUBLIC, "site.js"), path.join(PUBLIC, "theme-boot.js")].filter((file) => trackerRe.test(fs.readFileSync(file, "utf8")));
  t("sin marca prohibida en interfaz, datos, docs ni plantillas", bradHits.length === 0, bradHits.length ? bradHits.slice(0, 4).join(", ") : `${targets.length} archivos`);
  t("sin trackers, cookies ni analítica", trackerHits.length === 0 && distTrackers.length === 0 && runtimeTrackers.length === 0, "0 hallazgos");

  const runtime = read("public/site.js") + "\n" + read("public/theme-boot.js");
  const literalKeys = [...runtime.matchAll(/localStorage\.(?:get|set)Item\(\s*"([^"]+)"/g)].map((match) => match[1]);
  const keysOk = literalKeys.every((key) => key === "flmx-theme" || key === "flmx-kit-v1");
  t(
    "solo claves flmx-theme y flmx-kit-v1 en localStorage",
    keysOk && runtime.includes('"flmx-theme"') && runtime.includes('"flmx-kit-v1"') && !/sessionStorage/.test(runtime),
    `claves: ${[...new Set(literalKeys)].join(", ") || "constantes"}`,
  );

  const discover = read("tools/discover-daily.mjs");
  const writes = [...discover.matchAll(/writeFile\(([^,]+),/g)].map((match) => match[1].trim());
  t(
    "discover-daily solo escribe cola y latest, nunca el catálogo",
    writes.length === 2 && writes.every((target) => /^(?:QUEUE_FILE|LATEST_FILE)$/.test(target)),
    writes.join(", "),
  );
  const queueStrings = collectStrings(queue);
  const queueBad = queueStrings.filter((value) => ACTIVE_TAG.test(value) || UNSAFE_TEXT.test(value));
  t("cola sin etiquetas activas ni caracteres de control/BiDi", queueBad.length === 0, `${queueStrings.length} cadenas`);

  const pedir = htmlFiles().find((page) => page.rel === "dist/pedir/index.html").html;
  t("formulario con honeypot website", /name="website"/.test(pedir) && /aria-hidden="true"/.test(pedir), "presente");
});

/* 9. Accesibilidad estática */
runDomain(9, "Accesibilidad estática", (t) => {
  const pages = htmlFiles();
  const langBad = pages.filter((page) => !/<html[^>]+lang="es"/.test(page.html)).map((page) => page.rel);
  t("lang=es en todos los HTML", langBad.length === 0, langBad.length ? `${langBad.length} páginas` : `${pages.length} páginas`);

  const h1Bad = pages.filter((page) => (page.html.match(/<h1\b/g) || []).length !== 1).map((page) => page.rel);
  t("exactamente un h1 por página", h1Bad.length === 0, h1Bad.length ? `${h1Bad.length} páginas` : `${pages.length} páginas`);

  const mainBad = pages.filter((page) => !/<main\b[^>]*id="contenido"/.test(page.html) || !/class="skip-link" href="#contenido"/.test(page.html)).map((page) => page.rel);
  t("main#contenido y skip-link en todas las páginas", mainBad.length === 0, mainBad.length ? `${mainBad.length} páginas` : `${pages.length} páginas`);

  const imgNoAlt = pages.filter((page) => (page.html.match(/<img\b[^>]*>/g) || []).some((tag) => !/\balt=/.test(tag))).map((page) => page.rel);
  t("toda imagen tiene atributo alt", imgNoAlt.length === 0, imgNoAlt.length ? `${imgNoAlt.length} páginas` : "todas");

  const unnamedButtons = [];
  for (const page of pages) {
    for (const match of page.html.matchAll(/<button\b([^>]*)>([\s\S]*?)<\/button>/gi)) {
      const attrs = match[1];
      const text = match[2].replace(/<[^>]*>/g, "").replace(/&[a-z#0-9]+;/gi, "").trim();
      const named = /aria-label="[^"]+"/.test(attrs) || /title="[^"]+"/.test(attrs) || text.length > 0;
      if (!named) unnamedButtons.push(page.rel);
    }
  }
  t("botones con nombre accesible", unnamedButtons.length === 0, unnamedButtons.length ? `${unnamedButtons.length} sin nombre` : "todos");

  const unlabeled = [];
  for (const page of pages) {
    if (!/<(?:input|select|textarea)\b/.test(page.html)) continue;
    for (const match of page.html.matchAll(/<(?:input|select|textarea)\b([^>]*)>/gi)) {
      const attrs = match[1];
      if (/type="hidden"/.test(attrs) || /aria-hidden="true"/.test(attrs) || /aria-label="[^"]+"/.test(attrs)) continue;
      const before = page.html.slice(Math.max(0, match.index - 800), match.index);
      const lastOpen = before.lastIndexOf("<label");
      const lastClose = before.lastIndexOf("</label>");
      if (lastOpen < 0 || lastOpen < lastClose) unlabeled.push(`${page.rel}: ${match[0].slice(0, 60)}`);
    }
  }
  t("campos de formulario con label asociado", unlabeled.length === 0, unlabeled.length ? unlabeled.slice(0, 2).join(" | ") : "todos");

  const dialogIssues = [];
  for (const page of pages) {
    for (const match of page.html.matchAll(/<dialog\b([^>]*)>/gi)) {
      const attrs = match[1];
      const labelId = (attrs.match(/aria-labelledby="([^"]+)"/) || [])[1];
      if (!labelId || !page.html.includes(`id="${labelId}"`)) dialogIssues.push(`${page.rel}: aria-labelledby`);
    }
    if (/<dialog\b/i.test(page.html)) {
      const block = page.html.slice(page.html.indexOf("<dialog"));
      const close = block.match(/<button\b([^>]*data-close-dialog[^>]*)>/i);
      if (!close) dialogIssues.push(`${page.rel}: botón cerrar`);
    }
  }
  t("diálogos etiquetados con botón de cierre", dialogIssues.length === 0, dialogIssues.length ? dialogIssues.slice(0, 3).join(" | ") : "correctos");

  const css = walk(path.join(DIST, "_astro"), (file) => file.endsWith(".css")).map((file) => fs.readFileSync(file, "utf8")).join("\n");
  t(":focus-visible y prefers-reduced-motion en CSS", /:focus-visible/.test(css) && /prefers-reduced-motion\s*:\s*reduce/.test(css), "presentes");
  const catalogo = pages.find((page) => page.rel === "dist/catalogo/index.html").html;
  t("contador del catálogo con aria-live", /id="catalog-count"[^>]*aria-live="polite"/.test(catalogo), "polite");
  t("elementos decorativos con aria-hidden", /aria-hidden="true"/.test(catalogo), "presente");
});

/* 10. Usabilidad */
runDomain(10, "Usabilidad e interacción", (t) => {
  const siteJs = read("public/site.js");
  const escapeHandlers = (siteJs.match(/event\.key !== "Escape"/g) || []).length;
  t("Escape cierra diálogos y menú móvil", escapeHandlers >= 2, `${escapeHandlers} manejadores`);
  t("cierre por botón [data-close-dialog] y clic fuera", /\[data-close-dialog\]/.test(siteJs) && /event\.target === dialog/.test(siteJs), "presentes");
  t("copiado con Clipboard API y fallback execCommand", /navigator\.clipboard/.test(siteJs) && /execCommand\("copy"\)/.test(siteJs), "presentes");
  t("validación nativa de formularios", /form\.checkValidity\(\)/.test(siteJs) && /form\.reportValidity\(\)/.test(siteJs), "presentes");
  t("fallback de API ante 503/404/5xx y error de red", /status === 503 \|\| result\.status === 404 \|\| result\.status >= 500/.test(siteJs) && /\.catch\(function \(\) \{\s*return dispatchRequest/.test(siteJs), "presentes");
  t("URL de filtros actualizada con history.replaceState", /window\.history\.replaceState/.test(siteJs), "presente");
  t("estados role=status en el HTML", htmlFiles().every((page) => /role="status"/.test(page.html)), "en todas las páginas");
  const four = htmlFiles().find((page) => page.rel === "dist/404.html").html;
  const internalLinks = [...four.matchAll(/(?:href|src)="(\/[^"]*)"/g)].map((match) => match[1]);
  const wrongBase = internalLinks.filter((value) => !value.startsWith("/filmix/"));
  t("404.html con enlaces internos bajo /filmix/", internalLinks.length > 0 && wrongBase.length === 0, `${internalLinks.length} enlaces`);
});

/* 11. Arquitectura */
runDomain(11, "Arquitectura estática", (t) => {
  const forbiddenPaths = ["api", "supabase", "vercel.json", "netlify.toml", "wrangler.toml", "firebase.json", "static.json", "public/api"];
  const present = forbiddenPaths.filter((item) => exists(item));
  t("sin backend, serverless ni BaaS en el repositorio", present.length === 0, present.length ? present.join(", ") : "estático puro");

  const pkg = readJson("package.json");
  const deps = { ...(pkg.dependencies || {}), ...(pkg.devDependencies || {}) };
  const allowed = new Set(["@tailwindcss/vite", "astro", "tailwindcss", "@astrojs/check", "@playwright/test", "@types/node", "typescript"]);
  const extra = Object.keys(deps).filter((name) => !allowed.has(name));
  t("dependencias limitadas a Astro, Tailwind y Playwright", extra.length === 0, extra.length ? extra.join(", ") : `${Object.keys(deps).length} dependencias`);

  const siteJs = read("public/site.js");
  const fetches = [...siteJs.matchAll(/\bfetch\(/g)].length;
  t(
    "site.js solo consulta catalogo.json y la API opcional",
    fetches === 2 && /fetch\(route\("catalogo\.json"\)\)/.test(siteJs) && /fetch\(CONFIG\.api/.test(siteJs),
    `${fetches} fetch`,
  );
  const sdk = walk(SRC).concat(walk(PUBLIC, (file) => /\.(?:js|html)$/.test(file)));
  const sdkHits = sdk.filter((file) => /@supabase\/|supabase-js|firebase\/app|firebase\.initializeApp/.test(fs.readFileSync(file, "utf8"))).map(rel);
  t("sin SDK de Supabase/Firebase en el cliente", sdkHits.length === 0, sdkHits.length ? sdkHits.join(", ") : "limpio");

  const robots = read("public/robots.txt");
  t("robots.txt bloquea /filmix/owner/ y apunta al sitemap", robots.includes("Disallow: /filmix/owner/") && robots.includes("Sitemap: https://lott-campuzano.github.io/filmix/sitemap.xml"), "correcto");

  const canonicalBad = [];
  for (const page of htmlFiles()) {
    const canonical = (page.html.match(/<link rel="canonical" href="([^"]+)"/) || [])[1];
    const og = (page.html.match(/<meta property="og:url" content="([^"]+)"/) || [])[1];
    if (!canonical || canonical !== og || !canonical.startsWith("https://lott-campuzano.github.io/filmix/") || canonical.includes("//", 8)) {
      canonicalBad.push(page.rel);
    }
  }
  t("canonical y og:url correctos en cada página", canonicalBad.length === 0, canonicalBad.length ? `${canonicalBad.length} páginas` : `${htmlFiles().length} páginas`);

  const wrongInternal = [];
  for (const page of htmlFiles()) {
    for (const match of page.html.matchAll(/(?:href|src)="(\/[^"]*)"/g)) {
      if (!match[1].startsWith("/filmix/")) wrongInternal.push(`${page.rel}: ${match[1]}`);
    }
  }
  t("enlaces y assets internos bajo /filmix/", wrongInternal.length === 0, wrongInternal.length ? wrongInternal.slice(0, 3).join(" | ") : "todos");

  const baseBad = htmlFiles().filter((page) => !/<body[^>]*data-base="\/filmix\/"/.test(page.html)).map((page) => page.rel);
  t("body con data-base=/filmix/", baseBad.length === 0, baseBad.length ? `${baseBad.length} páginas` : "todas");

  const owner = htmlFiles().find((page) => page.rel === "dist/owner/index.html").html;
  const sitemap = read("dist/sitemap.xml");
  t(
    "owner con noindex y fuera del sitemap",
    /<meta name="robots" content="noindex, nofollow"/.test(owner) && !sitemap.includes("/filmix/owner/"),
    "noindex, nofollow",
  );
});

/* 12. Resiliencia */
runDomain(12, "Resiliencia y operación", (t) => {
  const discover = read("tools/discover-daily.mjs");
  t(
    "discover-daily con timeout, reintentos, pausa y modos dry-run/quick",
    /AbortSignal\.timeout/.test(discover) && /retries/.test(discover) && /sleep\(/.test(discover) && /--dry-run/.test(discover) && /--quick/.test(discover),
    "presentes",
  );
  const links = read("tools/check-links.mjs");
  t(
    "check-links con timeout, concurrencia y https",
    /AbortSignal\.timeout/.test(links) && /(?:concurrency|CONCURRENCY|Promise\.all)/.test(links) && /https/.test(links),
    "presentes",
  );
  const siteJs = read("public/site.js");
  t(
    "site.js y theme-boot con try/catch y fallbacks",
    (siteJs.match(/try\s*\{/g) || []).length >= 5 && /\.catch\(/.test(siteJs) && /try\s*\{/.test(read("public/theme-boot.js")),
    "presentes",
  );
  const networkCall = /(?:=\s*fetch\(|await\s+fetch\(|return\s+fetch\(|fetch\(\s*["'`]https?:)/;
  const offlineTests = ["scripts/qa-suite.mjs", "scripts/unit-tests.mjs"].filter((file) => networkCall.test(read(file)));
  t("suite QA y pruebas unitarias sin red", offlineTests.length === 0, "sin fetch()");

  const validate = spawnSync(process.execPath, ["tools/validate.mjs", "--quiet"], { cwd: ROOT, encoding: "utf8" });
  t("tools/validate.mjs --quiet termina OK", validate.status === 0, validate.status === 0 ? "exit 0" : (validate.stderr || "").slice(0, 160));

  const workflows = fs.readdirSync(path.join(ROOT, ".github", "workflows")).filter((name) => /\.ya?ml$/.test(name));
  const workflowTexts = workflows.map((name) => [name, read(`.github/workflows/${name}`)]);
  const targetHits = workflowTexts.filter(([, text]) => /pull_request_target/.test(text)).map(([name]) => name);
  const noPerms = workflowTexts.filter(([, text]) => !/^permissions:/m.test(text)).map(([name]) => name);
  const noTimeout = workflowTexts.filter(([, text]) => !/timeout-minutes:/.test(text)).map(([name]) => name);
  const noConcurrency = workflowTexts.filter(([, text]) => !/^concurrency:/m.test(text)).map(([name]) => name);
  t("workflows sin pull_request_target", targetHits.length === 0, targetHits.join(", ") || `${workflows.length} workflows`);
  t("workflows con permisos mínimos, timeout y concurrencia", noPerms.length === 0 && noTimeout.length === 0 && noConcurrency.length === 0, `sin permisos: ${noPerms.join(",") || "—"} · sin timeout: ${noTimeout.join(",") || "—"} · sin concurrencia: ${noConcurrency.join(",") || "—"}`);
});

/* 13. Caída y restauración */
runDomain(13, "Caída, respaldo y restauración", (t) => {
  const publishing = read("docs/PUBLISHING.md");
  t(
    "guía de reversión y recuperación documentada",
    /Reversión y recuperación/.test(publishing) && /git revert/.test(publishing) && /Re-run all jobs/.test(publishing) && /catalog\.json/.test(publishing) && /queue\.json/.test(publishing),
    "docs/PUBLISHING.md",
  );
  const architecture = read("docs/ARCHITECTURE.md");
  t("fuente única versionada en git", /fuente única/i.test(architecture) && exists("src/data/catalog.json"), "src/data/catalog.json");

  const queueOk = Array.isArray(queue.pending) && queue.pending.length === 1000 && latest.queue?.total === 1000;
  const grantsOk = Array.isArray(grants.grants) && typeof grants.updated === "string";
  t("cola, latest y permisos íntegros", queueOk && grantsOk, `cola ${queue.pending?.length} · permisos ${grants.grants?.length}`);

  const deploy = read(".github/workflows/deploy-pages.yml");
  t(
    "deploy solo desde main, cron y manual",
    /branches:\s*\[\s*main\s*\]/.test(deploy) && /schedule:/.test(deploy) && /workflow_dispatch:/.test(deploy) && !/\btest\b/.test(deploy),
    "main + schedule + dispatch",
  );
  t("404.html y .nojekyll en dist", fs.existsSync(path.join(DIST, "404.html")) && fs.existsSync(path.join(DIST, ".nojekyll")), "presentes");

  const gitignore = read(".gitignore");
  const ignoreNeeded = ["playwright-report/", "test-results/", "blob-report/", ".playwright/"];
  const ignoreMissing = ignoreNeeded.filter((entry) => !gitignore.includes(entry));
  t(".gitignore cubre artefactos de QA", ignoreMissing.length === 0, ignoreMissing.length ? `faltan: ${ignoreMissing.join(", ")}` : "completo");

  const missingPublic = [];
  const missingDist = [];
  for (const asset of catalog.assets.filter((item) => item.origin === "local")) {
    for (const file of asset.files) {
      if (!fs.existsSync(path.join(PUBLIC, file.path))) missingPublic.push(file.path);
      if (!fs.existsSync(path.join(DIST, file.path))) missingDist.push(file.path);
    }
  }
  t("archivos locales presentes en public/ y dist/", missingPublic.length === 0 && missingDist.length === 0, `public: ${missingPublic.length} · dist: ${missingDist.length}`);

  const security = read("SECURITY.md");
  t(
    "SECURITY.md con canal de reporte privado y compuerta",
    /vulnerabilidad/i.test(security) && /(?:privad|Security Advisory|security\/advisories)/i.test(security) && /test-gate|compuerta/i.test(security),
    "documentado",
  );
});

/* Resumen */

console.log("\n=== RESUMEN QA ===");
for (const result of domainResults) {
  console.log(`${result.failed === 0 ? "PASS" : "FAIL"} · Dominio ${String(result.id).padStart(2, "0")} ${result.title} (${result.checks - result.failed}/${result.checks})`);
}
console.log(`\nComprobaciones: ${totalChecks - totalFails}/${totalChecks} aprobadas · ${domainResults.filter((r) => r.failed === 0).length}/13 dominios`);
if (totalFails > 0) {
  console.error(`\nRESULTADO: ${totalFails} comprobaciones fallaron. La rama test no debe promoverse.`);
  process.exit(1);
}
console.log("\nDICTAMEN QA: 13/13 dominios aprobados.");
