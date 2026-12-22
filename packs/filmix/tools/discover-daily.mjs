#!/usr/bin/env node
/**
 * FLMX — descubrimiento diario de recursos abiertos.
 *
 * Busca candidatos en fuentes públicas (GitHub, npm y Open VSX), descarta lo que
 * ya está en el catálogo o en la cola, exige una licencia abierta reconocible y
 * deja como máximo 1000 candidatos pendientes en tools/inbox/.
 *
 * Este script NO publica en el catálogo: solo propone. El owner revisa cada
 * candidato, comprueba la licencia en la fuente original y, si encaja, escribe
 * la ficha y lo añade a src/data/catalog.json.
 *
 * Uso:
 *   node tools/discover-daily.mjs
 *   node tools/discover-daily.mjs --quick --out=tools/cache/inbox-test
 *   node tools/discover-daily.mjs --dry-run
 *
 * Variables:
 *   GITHUB_TOKEN   token para la API de GitHub (en Actions: secrets.GITHUB_TOKEN)
 *   FLMX_TARGET    candidatos pendientes objetivo (por defecto 1000, máx. 2000)
 *   FLMX_QUICK=1   ejecución reducida para pruebas
 */

import { readFile, writeFile, mkdir } from "node:fs/promises";
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const argv = process.argv.slice(2);
const argValue = (name) => {
  const hit = argv.find((arg) => arg.startsWith(`${name}=`));
  return hit ? hit.slice(name.length + 1) : "";
};
const QUICK = argv.includes("--quick") || process.env.FLMX_QUICK === "1";
const DRY = argv.includes("--dry-run");
const TARGET = Math.max(1, Math.min(2000, Number(argValue("--target") || process.env.FLMX_TARGET || 1000) || 1000));
const OUT_DIR = path.resolve(root, argValue("--out") || process.env.FLMX_INBOX_DIR || "tools/inbox");
const TOKEN = process.env.GITHUB_TOKEN || process.env.GH_TOKEN || "";
const USER_AGENT = "FLMX-discovery/1.0 (+https://github.com/Lott-Campuzano/filmix)";
const TODAY = new Date().toISOString().slice(0, 10);
const NOW = new Date().toISOString();

/* — Licencias abiertas admitidas (mismas que src/lib/licenses.ts) — */

const LICENSE_ALIASES = new Map([
  ["mit", "MIT"],
  ["mit-0", "MIT"],
  ["isc", "ISC"],
  ["0bsd", "0BSD"],
  ["bsd-2-clause", "BSD-2-Clause"],
  ["bsd-3-clause", "BSD-3-Clause"],
  ["apache-2.0", "Apache-2.0"],
  ["apache2", "Apache-2.0"],
  ["apache", "Apache-2.0"],
  ["bsl-1.0", "BSL-1.0"],
  ["boost", "BSL-1.0"],
  ["unlicense", "Unlicense"],
  ["cc0-1.0", "CC0-1.0"],
  ["cc0", "CC0-1.0"],
  ["public-domain", "PUBLIC-DOMAIN"],
  ["zlib", "Zlib"],
  ["zlib-acknowledgement", "Zlib"],
  ["ofl-1.1", "OFL-1.1"],
  ["ofl", "OFL-1.1"],
  ["cc-by-3.0", "CC-BY-3.0"],
  ["cc-by-4.0", "CC-BY-4.0"],
  ["cc-by-sa-4.0", "CC-BY-SA-4.0"],
  ["gpl-2.0", "GPL-2.0"],
  ["gpl-2.0-only", "GPL-2.0"],
  ["gpl-2.0-or-later", "GPL-2.0"],
  ["gpl-3.0", "GPL-3.0"],
  ["gpl-3.0-only", "GPL-3.0"],
  ["gpl-3.0-or-later", "GPL-3.0"],
  ["lgpl-2.1", "LGPL-2.1"],
  ["lgpl-2.1-only", "LGPL-2.1"],
  ["lgpl-2.1-or-later", "LGPL-2.1"],
  ["lgpl-3.0", "LGPL-3.0"],
  ["lgpl-3.0-only", "LGPL-3.0"],
  ["lgpl-3.0-or-later", "LGPL-3.0"],
  ["agpl-3.0", "AGPL-3.0"],
  ["agpl-3.0-only", "AGPL-3.0"],
  ["agpl-3.0-or-later", "AGPL-3.0"],
  ["mpl-2.0", "MPL-2.0"],
  ["epl-2.0", "EPL-2.0"],
  ["eupl-1.2", "EUPL-1.2"],
]);

/**
 * Devuelve el id de licencia del catálogo o null.
 * Las expresiones compuestas («MIT OR Apache-2.0») se descartan para que la
 * revisión del owner no dependa de una interpretación automática.
 */
function normalizeLicense(raw) {
  if (!raw || typeof raw !== "string") return null;
  const value = raw.trim().replace(/\s+/g, " ").toLowerCase();
  if (!value) return null;
  if (/\b(?:or|and|with)\b/.test(value)) return null;
  return LICENSE_ALIASES.get(value) || null;
}

/* — Utilidades — */

const clean = (value, max = 320) =>
  String(value || "")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, max);

const httpsClean = (value, max = 240) =>
  clean(value, max).replace(/^http:\/\//i, "https://");

const slug = (value) =>
  String(value || "")
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 80) || "candidato";

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function parseGitHubRepo(raw) {
  if (!raw) return "";
  let value = String(raw).trim().replace(/^git\+/, "").replace(/^git:\/\//, "https://");
  const short = value.match(/^(?:github:)?([\w.-]+)\/([\w.-]+?)(?:\.git)?(?:#.*)?$/i);
  if (short && !/^https?:/i.test(value)) return `${short[1]}/${short[2]}`.toLowerCase();
  try {
    const url = new URL(value);
    const host = url.hostname.toLowerCase().replace(/^www\./, "");
    if (host !== "github.com" && host !== "www.github.com") return "";
    const parts = url.pathname.split("/").filter(Boolean);
    if (parts.length < 2) return "";
    return `${parts[0]}/${parts[1].replace(/\.git$/i, "")}`.toLowerCase();
  } catch {
    return "";
  }
}

function cleanRepoUrl(raw) {
  const parsed = parseGitHubRepo(raw);
  if (parsed) return `https://github.com/${parsed}`;
  if (!raw) return "";
  try {
    const value = String(raw).trim().replace(/^git\+/, "").replace(/^git:\/\//, "https://");
    const url = new URL(value);
    if (!/^https?:$/.test(url.protocol)) return "";
    url.hash = "";
    return url.toString().replace(/\/+$/, "");
  } catch {
    return "";
  }
}

function npmNameFromUrl(raw) {
  try {
    const url = new URL(String(raw || ""));
    const host = url.hostname.toLowerCase().replace(/^www\./, "");
    if (host !== "npmjs.com" && host !== "registry.npmjs.org") return "";
    const match = url.pathname.match(/\/package\/(.+?)\/?$/);
    return match ? decodeURIComponent(match[1]).toLowerCase() : "";
  } catch {
    return "";
  }
}

function openVsxKeyFromUrl(raw) {
  try {
    const url = new URL(String(raw || ""));
    if (url.hostname.toLowerCase().replace(/^www\./, "") !== "open-vsx.org") return "";
    const match = url.pathname.match(/\/extension\/([^/]+)\/([^/]+)/);
    return match ? `${match[1]}.${match[2]}`.toLowerCase() : "";
  } catch {
    return "";
  }
}

/* — Clasificación orientativa por palabras clave — */

const CATEGORY_RULES = [
  {
    id: "fonts",
    words: ["font", "fonts", "typeface", "typefaces", "webfont", "webfonts", "typography", "variable-font", "variable-fonts", "glyph", "glyphs", "lettering", "font-editor", "font-family", "opentype", "woff2"],
  },
  {
    id: "audio",
    words: ["audio", "music", "synth", "synthesizer", "synthesizers", "dsp", "midi", "sound", "sounds", "daw", "podcast", "equalizer", "sampler", "waveform", "tracker", "sfx", "vst", "plugin-audio", "web-audio", "webaudio", "soundfont", "sequencer", "chiptune", "mp3", "ogg", "flac"],
  },
  {
    id: "video",
    words: ["video", "videos", "ffmpeg", "subtitle", "subtitles", "caption", "captions", "codec", "video-player", "screen-recorder", "gif-editor", "gif-maker", "gif-recorder", "mux", "transcode", "video-editing", "video-editor", "timeline", "non-linear", "footage", "gif-capture"],
  },
  {
    id: "color",
    words: ["color", "colors", "colour", "colours", "palette", "palettes", "gradient", "gradients", "oklch", "colormap", "colormaps", "lut", "luts", "color-picker", "color-scheme", "color-science", "colorimetry", "contrast", "hsl", "hsv"],
  },
  {
    id: "textures",
    words: ["texture", "textures", "pbr", "hdri", "hdris", "material", "materials", "procedural", "noise", "tileable", "terrain", "shader", "shaders", "voxel", "mesh", "meshes", "3d-model", "gltf", "normal-map"],
  },
  {
    id: "stock",
    words: ["stock-photo", "stock-photos", "public-domain", "cc0", "free-photos", "free-images", "stock", "openclipart", "clipart", "open-access"],
  },
  {
    id: "extensions",
    words: ["vscode-extension", "vscode", "open-vsx", "jetbrains-plugin", "obsidian-plugin", "ide-extension", "language-server", "vscode-theme", "theme-extension", "extension", "extensions"],
  },
  {
    id: "tools",
    words: ["tool", "tools", "editor", "cad", "desktop-app", "devtools", "build-tool", "note-taking", "notes", "whiteboard", "file-manager", "paint", "pixel-art", "video-editor", "audio-editor", "vector-graphics", "photo-editor", "font-editor", "diagram", "diagram-editor", "color-picker", "3d-modeling"],
  },
  {
    id: "design",
    words: ["design", "design-tools", "icons", "icon", "svg", "illustration", "illustrations", "vector", "drawing", "figma", "ui", "ux", "3d", "threejs", "webgl", "canvas", "graphics", "photo", "photography", "painting", "pixel-art", "mockup", "wireframe", "color-picker"],
  },
  {
    id: "code",
    words: ["library", "libraries", "framework", "sdk", "data-visualization", "chart", "charts", "animation", "animations", "web-components", "creative-coding"],
  },
];

/** Términos que delatan proyectos de agentes/LLM u operación de infraestructura. */
const AI_HYPE_PATTERN = /\b(ai[- ]agents?|agent skills?|claude skills?|agentic|agent-native|llm|llms|mcp(?:[- ]server)?|prompt[- ]engineering|chatgpt|claude[- ]code|codex|vibe[- ]coding|agent harness|rag pipeline|vector database|machine learning|deep learning|neural networks?|fine-tuning)\b/i;
const AI_HYPE_TOPICS = new Set(["ai-agents", "ai-agent", "agent-skills", "claude-skills", "agentic-ai", "llm", "llms", "mcp", "mcp-server", "prompt-engineering", "chatgpt", "claude-code", "codex", "openai", "langchain", "rag", "vector-database", "vibe-coding"]);
const OFFTOPIC_PATTERN = /\b(observability|telemetry|kubernetes|server monitoring|uptime monitoring|time series database|container orchestration|security scanner|vulnerability scanner|xss sanitizer)\b/i;
const OFFTOPIC_TOPICS = new Set(["observability", "monitoring", "telemetry", "kubernetes", "k8s", "devops", "security-tools", "xss", "sanitizer"]);

function isOfftopic(title, description, tags) {
  const list = tags || [];
  if (list.some((tag) => AI_HYPE_TOPICS.has(String(tag).toLowerCase()) || OFFTOPIC_TOPICS.has(String(tag).toLowerCase()))) return true;
  const text = `${title} ${description}`;
  return AI_HYPE_PATTERN.test(text) || OFFTOPIC_PATTERN.test(text);
}
const isAiHype = isOfftopic;

/** Devuelve la categoría sugerida y la puntuación de coincidencia sin la pista. */
function classify(hint, title, description, tags, fallback) {
  const haystack = `${title} ${title} ${description} ${tags.join(" ")}`.toLowerCase();
  const titleLower = String(title || "").toLowerCase();
  const tagSet = new Set(tags.map((tag) => String(tag).toLowerCase()));
  const scores = new Map();
  for (const rule of CATEGORY_RULES) {
    let score = 0;
    for (const word of rule.words) {
      const pattern = new RegExp(`(^|[^a-z0-9])${word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}([^a-z0-9]|$)`, "i");
      if (tagSet.has(word)) score += 4;
      else if (pattern.test(titleLower)) score += 2.2;
      else if (pattern.test(haystack)) score += 1;
    }
    if (score > 0) scores.set(rule.id, { raw: score, total: score + (hint === rule.id ? 2.5 : 0) });
  }
  const ranked = [...scores.entries()].sort((a, b) => b[1].total - a[1].total || b[1].raw - a[1].raw);
  if (!ranked.length) return { category: fallback, raw: 0 };
  return { category: ranked[0][0], raw: ranked[0][1].raw };
}

/* — HTTP — */

const stats = { requests: 0, errors: [] };
const noteError = (scope, message) => {
  if (stats.errors.length < 24) stats.errors.push(`${scope}: ${message}`);
  console.warn(`[aviso] ${scope}: ${message}`);
};

async function getJson(url, { headers = {}, timeout = 20000, retries = 2 } = {}) {
  let lastError = null;
  for (let attempt = 0; attempt <= retries; attempt += 1) {
    try {
      stats.requests += 1;
      const response = await fetch(url, {
        headers: { "User-Agent": USER_AGENT, Accept: "application/json", ...headers },
        signal: AbortSignal.timeout(timeout),
      });
      if (response.status === 429 || response.status === 403) {
        const reset = Number(response.headers.get("x-ratelimit-reset") || 0) * 1000;
        const retryAfter = Number(response.headers.get("retry-after") || 0) * 1000;
        const remaining = response.headers.get("x-ratelimit-remaining");
        const wait = remaining === "0" && reset ? Math.max(0, reset - Date.now()) : retryAfter || 4500 * (attempt + 1);
        const err = new Error(`HTTP ${response.status}${remaining === "0" ? " (límite agotado)" : ""}`);
        err.rateLimited = true;
        err.retryAfter = wait;
        throw err;
      }
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      return await response.json();
    } catch (error) {
      lastError = error;
      if (error.rateLimited) {
        if (attempt < retries && error.retryAfter > 0 && error.retryAfter < 25000) {
          await sleep(error.retryAfter + 1000);
          continue;
        }
        break;
      }
      if (attempt < retries) await sleep(900 * (attempt + 1));
    }
  }
  throw lastError || new Error("sin respuesta");
}

/* — Catálogo actual: nada de lo que ya está entra en la cola — */

const catalog = JSON.parse(await readFile(path.join(root, "src/data/catalog.json"), "utf8"));
const knownRepos = new Set();
const knownNpm = new Set();
const knownExt = new Set();
const titleKeys = new Set();
const repoName = (raw) => {
  const repo = parseGitHubRepo(raw);
  if (!repo) return "";
  return slug(repo.split("/")[1] || "");
};

function registerKnownUrl(raw) {
  const repo = parseGitHubRepo(raw);
  if (repo) knownRepos.add(repo);
  const npm = npmNameFromUrl(raw);
  if (npm) knownNpm.add(npm);
  const ext = openVsxKeyFromUrl(raw);
  if (ext) knownExt.add(ext);
}

for (const asset of catalog.assets || []) {
  if (asset.title) titleKeys.add(slug(asset.title));
  registerKnownUrl(asset.source?.url);
  registerKnownUrl(asset.repo);
  for (const link of asset.links || []) registerKnownUrl(link.url);
  for (const item of asset.files || []) registerKnownUrl(item.url || item.path);
}
// Un repositorio cuyo nombre coincide con el título de una ficha ya existente
// (por ejemplo, three.js) se considera ya presente aunque la ficha no enlace GitHub.
const knownRepoName = (raw) => {
  const key = repoName(raw);
  return Boolean(key && titleKeys.has(key));
};

const catalogCount = (catalog.assets || []).length;

/* — Cola existente — */

const QUEUE_FILE = path.join(OUT_DIR, "queue.json");
const LATEST_FILE = path.join(OUT_DIR, "latest.json");

let queue = { version: 1, updated: TODAY, target: TARGET, pending: [] };
if (existsSync(QUEUE_FILE)) {
  try {
    const parsed = JSON.parse(await readFile(QUEUE_FILE, "utf8"));
    if (parsed && Array.isArray(parsed.pending)) queue = { version: 1, updated: TODAY, target: TARGET, pending: parsed.pending };
  } catch (error) {
    noteError("queue.json", `no se pudo leer (${error.message}); se empieza de cero`);
  }
}

const existingIds = new Set();
for (const item of queue.pending) {
  existingIds.add(item.id);
  if (item.repo) registerKnownUrl(item.repo);
  if (item.url && item.source === "npm") {
    const name = npmNameFromUrl(item.url);
    if (name) knownNpm.add(name);
  }
  if (item.url && item.source === "openvsx") {
    const ext = openVsxKeyFromUrl(item.url);
    if (ext) knownExt.add(ext);
  }
}

const fresh = new Map();

function acceptCandidate(candidate) {
  if (!candidate || !candidate.id || !candidate.license || !candidate.url || !candidate.title) return false;
  if (existingIds.has(candidate.id) || fresh.has(candidate.id)) return false;
  fresh.set(candidate.id, candidate);
  return true;
}

/* — GitHub — */

const GITHUB_QUERIES = [
  { q: "topic:webgl stars:>=40 pushed:>=2025-01-01", hint: "code" },
  { q: "topic:creative-coding stars:>=30 pushed:>=2025-01-01", hint: "code" },
  { q: "topic:data-visualization stars:>=60 pushed:>=2025-01-01", hint: "code" },
  { q: "topic:svg stars:>=50 pushed:>=2025-01-01", hint: "design" },
  { q: "topic:icons stars:>=50 pushed:>=2025-01-01", hint: "design" },
  { q: "topic:design-tools stars:>=30 pushed:>=2025-01-01", hint: "design" },
  { q: "topic:3d stars:>=80 pushed:>=2025-01-01", hint: "design" },
  { q: "topic:cad stars:>=40 pushed:>=2025-01-01", hint: "tools" },
  { q: "topic:font stars:>=30 pushed:>=2025-01-01", hint: "fonts" },
  { q: "topic:typography stars:>=40 pushed:>=2025-01-01", hint: "fonts" },
  { q: "topic:variable-fonts stars:>=15 pushed:>=2025-01-01", hint: "fonts" },
  { q: "topic:audio stars:>=30 pushed:>=2025-01-01", hint: "audio" },
  { q: "topic:synthesizer stars:>=25 pushed:>=2025-01-01", hint: "audio" },
  { q: "topic:web-audio stars:>=15 pushed:>=2025-01-01", hint: "audio" },
  { q: "topic:music-programming stars:>=25 pushed:>=2025-01-01", hint: "audio" },
  { q: "topic:video-editing stars:>=25 pushed:>=2025-01-01", hint: "video" },
  { q: "topic:ffmpeg stars:>=40 pushed:>=2025-01-01", hint: "video" },
  { q: "topic:subtitles stars:>=20 pushed:>=2025-01-01", hint: "video" },
  { q: "topic:color-palette stars:>=20 pushed:>=2025-01-01", hint: "color" },
  { q: "topic:textures stars:>=25 pushed:>=2025-01-01", hint: "textures" },
  { q: "topic:pbr stars:>=25 pushed:>=2025-01-01", hint: "textures" },
  { q: "topic:procedural-generation stars:>=40 pushed:>=2025-01-01", hint: "textures" },
  { q: "topic:stock-photos stars:>=20 pushed:>=2025-01-01", hint: "stock" },
  { q: "topic:pixel-art stars:>=40 pushed:>=2025-01-01", hint: "design" },
  { q: "topic:illustration stars:>=30 pushed:>=2025-01-01", hint: "design" },
  { q: "topic:vscode-extension stars:>=40 pushed:>=2025-01-01", hint: "extensions" },
  { q: "topic:markdown-editor stars:>=50 pushed:>=2025-01-01", hint: "tools" },
  { q: "topic:image-editor stars:>=25 pushed:>=2025-01-01", hint: "design" },
  { q: "topic:diagram stars:>=25 pushed:>=2025-01-01", hint: "design" },
  { q: "topic:photo-editing stars:>=25 pushed:>=2025-01-01", hint: "design" },
];

function githubScore(item) {
  const stars = Number(item.stargazers_count) || 0;
  let score = (Math.log10(stars + 1) / 5) * 66;
  const pushed = Date.parse(item.pushed_at || "");
  if (pushed) {
    const days = (Date.now() - pushed) / 86400000;
    if (days <= 180) score += 14;
    else if (days <= 365) score += 8;
    else if (days <= 730) score += 3;
  }
  if (item.homepage) score += 5;
  if ((item.topics || []).length >= 3) score += 4;
  if (item.has_wiki) score += 1;
  return Math.round(Math.min(100, score) * 10) / 10;
}

async function discoverGitHub() {
  if (!TOKEN) {
    noteError("github", "sin GITHUB_TOKEN; se omite GitHub (en Actions se usa secrets.GITHUB_TOKEN)");
    return { queries: 0, items: 0, accepted: 0 };
  }
  const list = QUICK ? GITHUB_QUERIES.slice(0, 3) : GITHUB_QUERIES;
  const perPage = QUICK ? 20 : 100;
  let queries = 0;
  let items = 0;
  let accepted = 0;

  for (const { q, hint } of list) {
    const url = `https://api.github.com/search/repositories?q=${encodeURIComponent(q)}&sort=stars&order=desc&per_page=${perPage}`;
    let payload;
    try {
      payload = await getJson(url, {
        headers: {
          Authorization: `Bearer ${TOKEN}`,
          Accept: "application/vnd.github+json",
          "X-GitHub-Api-Version": "2022-11-28",
        },
        timeout: 25000,
      });
    } catch (error) {
      noteError("github", `${q} → ${error.message}`);
      if (error.rateLimited) break;
      continue;
    } finally {
      queries += 1;
      if (!QUICK) await sleep(list.length > 10 ? 2100 : 1500);
    }

    const results = Array.isArray(payload?.items) ? payload.items : [];
    items += results.length;
    for (const item of results) {
      if (!item || item.private || item.fork || item.archived || item.disabled) continue;
      const description = clean(item.description, 300);
      if (description.length < 18) continue;
      const license = normalizeLicense(item.license?.spdx_id);
      if (!license) continue;
      const stars = Number(item.stargazers_count) || 0;
      if (stars < 15) continue;
      const repo = parseGitHubRepo(item.full_name);
      if (!repo || knownRepos.has(repo)) continue;
      if (knownRepoName(repo)) continue;

      const topics = (Array.isArray(item.topics) ? item.topics : []).map((t) => clean(t, 40)).filter(Boolean).slice(0, 8);
      const title = clean(item.name, 120);
      if (isAiHype(`${title} ${description}`, description, topics)) continue;
      const guess = classify(hint, title, description, topics, "code");
      if (guess.raw < 3) continue;
      const category = guess.category;
      const candidate = {
        id: `gh-${slug(item.full_name)}`,
        source: "github",
        title,
        url: `https://github.com/${item.full_name}`,
        repo: `https://github.com/${item.full_name}`,
        homepage: httpsClean(item.homepage, 240),
        author: clean(item.owner?.login || item.full_name.split("/")[0], 80),
        license,
        category,
        summary: description,
        topics,
        metrics: { stars, forks: Number(item.forks_count) || 0 },
        pushedAt: String(item.pushed_at || "").slice(0, 10),
        score: githubScore(item),
        firstSeen: TODAY,
      };
      if (acceptCandidate(candidate)) {
        accepted += 1;
        knownRepos.add(repo);
      }
    }
  }
  return { queries, items, accepted };
}

/* — npm — */

const NPM_QUERIES = [
  "keywords:color-palette",
  "keywords:color-picker",
  "keywords:palette",
  "keywords:svg",
  "keywords:canvas",
  "keywords:webgl",
  "keywords:threejs",
  "keywords:audio",
  "keywords:web-audio",
  "keywords:music",
  "keywords:synthesizer",
  "keywords:video-editing",
  "keywords:ffmpeg",
  "keywords:font",
  "keywords:typography",
  "keywords:font-family",
  "keywords:texture",
  "keywords:3d",
  "keywords:animation",
  "keywords:icons",
  "keywords:chart",
  "keywords:dataviz",
  "keywords:creative-coding",
];

function npmScore(pkg, downloads) {
  const detail = pkg.score?.detail || {};
  const pop = Number(detail.popularity) || 0;
  const quality = Number(detail.quality) || 0;
  const maintenance = Number(detail.maintenance) || 0;
  const weekly = Number(downloads?.weekly) || 0;
  const score = pop * 42 + quality * 12 + maintenance * 16 + Math.min(30, (Math.log10(weekly + 1) / 7) * 30);
  return Math.round(Math.min(100, score) * 10) / 10;
}

async function discoverNpm() {
  const list = QUICK ? NPM_QUERIES.slice(1, 3) : NPM_QUERIES;
  const size = QUICK ? 30 : 100;
  let queries = 0;
  let items = 0;
  let accepted = 0;

  for (const text of list) {
    const url = `https://registry.npmjs.org/-/v1/search?text=${encodeURIComponent(text)}&size=${size}&popularity=1.0`;
    let payload;
    try {
      payload = await getJson(url, { timeout: 25000 });
    } catch (error) {
      noteError("npm", `${text} → ${error.message}`);
      continue;
    } finally {
      queries += 1;
      if (!QUICK) await sleep(800);
    }

    const results = Array.isArray(payload?.objects) ? payload.objects : [];
    items += results.length;
    for (const result of results) {
      const pkg = result?.package;
      if (!pkg || !pkg.name) continue;
      if (result.flags && result.flags.insecure) continue;
      const name = String(pkg.name).toLowerCase();
      if (knownNpm.has(name)) continue;
      // Los paquetes modulares de una familia ya presente (d3-*, etc.) no se proponen.
      const family = name.replace(/^@[^/]+\//, "").split("-")[0];
      if (family.length >= 2 && name.includes("-") && titleKeys.has(slug(family))) continue;
      // Los paquetes de @fontsource replican familias que ya viven en el catálogo.
      const fontMatch = name.match(/^@fontsource(?:-variable)?\/(.+)$/);
      if (fontMatch) {
        const familyName = fontMatch[1].replace(/-(latin|latin-ext|cyrillic|greek|vietnamese|arabic|hebrew|devanagari|thai|korean|japanese|chinese.*|symbols.*)$/i, "");
        if (titleKeys.has(slug(familyName))) continue;
      }
      const license = normalizeLicense(pkg.license);
      if (!license) continue;
      const description = clean(pkg.description, 300);
      if (description.length < 18) continue;
      const weekly = Number(result.downloads?.weekly) || 0;
      const detail = result.score?.detail || {};
      if (weekly < 80 && (Number(detail.popularity) || 0) < 0.02) continue;

      const keywords = (Array.isArray(pkg.keywords) ? pkg.keywords : []).map((k) => clean(k, 32)).filter(Boolean).slice(0, 10);
      const title = clean(pkg.name, 120);
      if (isAiHype(title, description, keywords)) continue;
      const guess = classify("code", `${title} ${description}`, description, keywords, "code");
      if (guess.raw < 3) continue;
      const category = guess.category;

      let repo = "";
      const links = pkg.links || {};
      for (const raw of [links.repository, links.homepage, links.bugs]) {
        if (!raw) continue;
        const parsed = parseGitHubRepo(raw);
        if (parsed) {
          repo = `https://github.com/${parsed}`;
          break;
        }
      }
      const repoSlug = parseGitHubRepo(repo);
      if (repoSlug && (knownRepos.has(repoSlug) || knownRepoName(repoSlug))) continue;
      if (repo && !repoSlug) {
        // Repositorio fuera de GitHub: solo si el enlace parece estable.
        if (!/^https:\/\//i.test(repo)) repo = "";
      }

      const usedKeywords = keywords.slice(0, 8);
      const candidate = {
        id: `npm-${slug(pkg.name)}`,
        source: "npm",
        title,
        url: `https://www.npmjs.com/package/${pkg.name}`,
        repo,
        homepage: httpsClean(links.homepage, 240),
        author: clean(pkg.publisher?.username || pkg.maintainers?.[0]?.username || "comunidad npm", 80),
        license,
        category,
        summary: description,
        topics: usedKeywords,
        metrics: { weekly, version: clean(pkg.version, 40) },
        pushedAt: String(pkg.date || "").slice(0, 10),
        score: npmScore(result, result.downloads),
        firstSeen: TODAY,
      };
      if (acceptCandidate(candidate)) {
        accepted += 1;
        knownNpm.add(name);
        if (repoSlug) knownRepos.add(repoSlug);
      }
    }
  }
  return { queries, items, accepted };
}

/* — Open VSX — */

const OPENVSX_QUERIES = [
  "theme",
  "icons",
  "color",
  "preview",
  "diagram",
  "mermaid",
  "markdown",
  "sql",
  "python",
  "rust",
  "golang",
  "docker",
  "test",
  "formatter",
  "translate",
  "snippet",
  "todo",
  "regex",
  "json",
  "tailwind",
];

function openVsxScore(downloads, timestamp) {
  const dl = Number(downloads) || 0;
  let score = (Math.log10(dl + 1) / 7) * 84;
  const stamp = Date.parse(timestamp || "");
  if (stamp) {
    const days = (Date.now() - stamp) / 86400000;
    if (days <= 365) score += 10;
    else if (days <= 730) score += 5;
  }
  return Math.round(Math.min(100, score) * 10) / 10;
}

async function discoverOpenVsx() {
  const list = QUICK ? OPENVSX_QUERIES.slice(0, 2) : OPENVSX_QUERIES;
  const size = 60;
  const detailBudget = QUICK ? 8 : 220;
  const seen = new Map();

  let queries = 0;
  for (const query of list) {
    const url = `https://open-vsx.org/api/-/search?query=${encodeURIComponent(query)}&size=${size}&sortBy=downloadCount`;
    try {
      const payload = await getJson(url, { timeout: 20000 });
      queries += 1;
      for (const ext of payload?.extensions || []) {
        if (!ext || !ext.namespace || !ext.name) continue;
        const key = `${ext.namespace}.${ext.name}`.toLowerCase();
        if (seen.has(key) || knownExt.has(key)) continue;
        seen.set(key, ext);
      }
    } catch (error) {
      queries += 1;
      noteError("openvsx", `${query} → ${error.message}`);
    }
  }

  const ordered = [...seen.values()].sort((a, b) => (Number(b.downloadCount) || 0) - (Number(a.downloadCount) || 0));
  const budget = ordered.slice(0, detailBudget);
  let accepted = 0;
  let items = budget.length;
  let cursor = 0;

  async function worker() {
    while (cursor < budget.length) {
      const ext = budget[cursor];
      cursor += 1;
      let detail;
      try {
        detail = await getJson(`https://open-vsx.org/api/${encodeURIComponent(ext.namespace)}/${encodeURIComponent(ext.name)}`, {
          timeout: 15000,
          retries: 1,
        });
      } catch {
        continue;
      }
      if (!detail || detail.deprecated) continue;
      const license = normalizeLicense(detail.license);
      if (!license) continue;
      const description = clean(detail.description, 300);
      if (description.length < 18) continue;
      const repo = cleanRepoUrl(detail.repository);
      const repoSlug = parseGitHubRepo(repo);
      if (repoSlug && (knownRepos.has(repoSlug) || knownRepoName(repoSlug))) continue;
      const displayName = clean(detail.displayName || ext.name, 120);
      const tags = (Array.isArray(detail.tags) ? detail.tags : [])
        .filter((tag) => !String(tag).startsWith("__"))
        .map((tag) => clean(tag, 32))
        .filter(Boolean)
        .slice(0, 8);
      const categories = (Array.isArray(detail.categories) ? detail.categories : []).map((c) => clean(c, 40));
      if (isAiHype(`${displayName} ${detail.name}`, `${description} ${tags.join(" ")}`, tags)) continue;
      const category = "extensions";
      const downloads = Number(detail.downloadCount ?? ext.downloadCount) || 0;
      const candidate = {
        id: `ovsx-${slug(`${ext.namespace}-${ext.name}`)}`,
        source: "openvsx",
        title: displayName,
        url: `https://open-vsx.org/extension/${ext.namespace}/${ext.name}`,
        repo,
        homepage: httpsClean(detail.homepage, 240),
        author: clean(detail.namespace || ext.namespace, 80),
        license,
        category,
        summary: description,
        topics: tags.slice(0, 6),
        metrics: { downloads, version: clean(detail.version || ext.version, 40) },
        pushedAt: String(detail.timestamp || ext.timestamp || "").slice(0, 10),
        score: openVsxScore(downloads, detail.timestamp || ext.timestamp),
        firstSeen: TODAY,
      };
      if (acceptCandidate(candidate)) {
        accepted += 1;
        knownExt.add(`${ext.namespace}.${ext.name}`.toLowerCase());
        if (repoSlug) knownRepos.add(repoSlug);
      }
    }
  }

  await Promise.all(Array.from({ length: QUICK ? 2 : 4 }, () => worker()));
  return { queries, items, accepted };
}

/* — Ejecución — */

console.log(`FLMX descubrimiento · ${NOW}${QUICK ? " · modo rápido" : ""} · objetivo ${TARGET}`);
const started = Date.now();

const github = await discoverGitHub();
console.log(`github: ${github.queries} consultas, ${github.items} repos vistos, ${github.accepted} candidatos nuevos`);
const npm = await discoverNpm();
console.log(`npm: ${npm.queries} consultas, ${npm.items} paquetes vistos, ${npm.accepted} candidatos nuevos`);
const openvsx = await discoverOpenVsx();
console.log(`openvsx: ${openvsx.queries} consultas, ${openvsx.items} detalles revisados, ${openvsx.accepted} candidatos nuevos`);

const freshList = [...fresh.values()];

/* — Depuración de la cola: fuera lo que ya entró en el catálogo — */

const existingCatalog = (item) => {
  if (item.source === "github") return knownReposCatalog(item.url);
  if (item.source === "npm") return knownNpmCatalog(item.url);
  if (item.source === "openvsx") return knownExtCatalog(item.url);
  return false;
};
// Los conjuntos conocidos ya incluyen la cola además del catálogo, así que se
// reconstruyen tres conjuntos solo con el catálogo para depurar.
const catalogRepos = new Set();
const catalogNpm = new Set();
const catalogExt = new Set();
function registerCatalogUrl(raw) {
  const repo = parseGitHubRepo(raw);
  if (repo) catalogRepos.add(repo);
  const npmName = npmNameFromUrl(raw);
  if (npmName) catalogNpm.add(npmName);
  const ext = openVsxKeyFromUrl(raw);
  if (ext) catalogExt.add(ext);
}
for (const asset of catalog.assets || []) {
  registerCatalogUrl(asset.source?.url);
  registerCatalogUrl(asset.repo);
  for (const link of asset.links || []) registerCatalogUrl(link.url);
  for (const item of asset.files || []) registerCatalogUrl(item.url || item.path);
}
function knownReposCatalog(url) {
  const repo = parseGitHubRepo(url);
  return Boolean(repo && catalogRepos.has(repo));
}
function knownNpmCatalog(url) {
  const name = npmNameFromUrl(url);
  return Boolean(name && catalogNpm.has(name));
}
function knownExtCatalog(url) {
  const key = openVsxKeyFromUrl(url);
  return Boolean(key && catalogExt.has(key));
}

const keptExisting = [];
const existingMap = new Map();
let pruned = 0;
for (const item of queue.pending) {
  if (!item || !item.id || !item.license || !item.url) {
    pruned += 1;
    continue;
  }
  if (existingCatalog(item)) {
    pruned += 1;
    continue;
  }
  if (existingMap.has(item.id)) {
    pruned += 1;
    continue;
  }
  if (item.repo) {
    const repo = parseGitHubRepo(item.repo);
    if (repo && catalogRepos.has(repo)) {
      pruned += 1;
      continue;
    }
  }
  existingMap.set(item.id, item);
  keptExisting.push(item);
}

const merged = [...keptExisting];
const mergedIds = new Set(merged.map((item) => item.id));
let added = 0;
for (const item of freshList) {
  if (mergedIds.has(item.id)) continue;
  // Un candidato nuevo que ya esté en el catálogo no debe colarse.
  if (existingCatalog(item)) continue;
  if (item.repo) {
    const repo = parseGitHubRepo(item.repo);
    if (repo && catalogRepos.has(repo)) continue;
  }
  merged.push(item);
  mergedIds.add(item.id);
  added += 1;
}

merged.sort((a, b) => {
  const diff = (Number(b.score) || 0) - (Number(a.score) || 0);
  if (diff !== 0) return diff;
  const dateDiff = String(b.pushedAt || "").localeCompare(String(a.pushedAt || ""));
  if (dateDiff !== 0) return dateDiff;
  return String(a.id).localeCompare(String(b.id));
});

const pending = [];
{
  // Reparto por fuente para que la cola no la copen los paquetes de npm.
  const picked = new Set();
  const quota = {
    github: Math.ceil(TARGET * 0.5),
    npm: Math.ceil(TARGET * 0.4),
    openvsx: Math.max(1, Math.ceil(TARGET * 0.1)),
  };
  const used = { github: 0, npm: 0, openvsx: 0 };
  for (const item of merged) {
    if (pending.length >= TARGET) break;
    const source = item.source;
    if ((used[source] || 0) >= (quota[source] || 0)) continue;
    pending.push(item);
    picked.add(item.id);
    used[source] = (used[source] || 0) + 1;
  }
  for (const item of merged) {
    if (pending.length >= TARGET) break;
    if (picked.has(item.id)) continue;
    pending.push(item);
    picked.add(item.id);
  }
}
const dropped = Math.max(0, merged.length - pending.length);
const pendingIds = new Set(pending.map((item) => item.id));
const addedInQueue = [...freshList].filter((item) => pendingIds.has(item.id)).length;

const countBy = (list, keyFn) => {
  const out = {};
  for (const item of list) {
    const key = keyFn(item) || "desconocido";
    out[key] = (out[key] || 0) + 1;
  }
  return Object.fromEntries(Object.entries(out).sort((a, b) => b[1] - a[1]));
};

const latest = {
  version: 1,
  generatedAt: NOW,
  runId: TODAY,
  target: TARGET,
  durationMs: Date.now() - started,
  catalog: { assets: catalogCount, version: catalog.version || "" },
  queue: {
    total: pending.length,
    bySource: countBy(pending, (item) => item.source),
    byCategory: countBy(pending, (item) => item.category),
    byLicense: countBy(pending, (item) => item.license),
    newest: pending.slice(0, 24).map((item) => item.id),
  },
  run: {
    discovered: freshList.length,
    added,
    kept: keptExisting.length,
    addedInQueue,
    dropped,
    pruned,
    bySource: {
      github: github.accepted,
      npm: npm.accepted,
      openvsx: openvsx.accepted,
    },
    queries: { github: github.queries, npm: npm.queries, openvsx: openvsx.queries },
    requests: stats.requests,
    errors: stats.errors,
  },
};

if (DRY) {
  console.log("dry-run:", JSON.stringify(latest.run, null, 2));
  console.log("cola resultante:", latest.queue.total, latest.queue.bySource, latest.queue.byCategory);
} else {
  await mkdir(OUT_DIR, { recursive: true });
  const queuePayload = { version: 1, updated: TODAY, target: TARGET, note: "Candidatos pendientes de revisión del owner. Este archivo no publica nada en el catálogo.", pending };
  await writeFile(QUEUE_FILE, `${JSON.stringify(queuePayload, null, 1)}\n`, "utf8");
  await writeFile(LATEST_FILE, `${JSON.stringify(latest, null, 2)}\n`, "utf8");
  console.log(`cola: ${pending.length} pendientes (${added} nuevos, ${dropped} descartados por límite, ${pruned} depurados)`);
  console.log("por fuente:", latest.queue.bySource);
  console.log("por categoría:", latest.queue.byCategory);
}
