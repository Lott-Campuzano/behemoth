/* Utilidades compartidas del catálogo de FLMX. */

import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
export const CATALOG_JSON = path.join(ROOT, "src", "data", "catalog.json");
export const GRANTS_JSON = path.join(ROOT, "data", "license-grants.json");
export const PUBLIC_DIR = path.join(ROOT, "public");
export const LICENSES_TS = path.join(ROOT, "src", "lib", "licenses.ts");

export const COSTS = new Set(["none", "optional", "paid", "unknown"]);
export const ACCOUNTS = new Set(["none", "optional", "required"]);
export const SCOPES = new Set(["personal", "commercial", "client", "education", "redistribution", "other"]);
export const MAX_FILE_BYTES = 20 * 1024 * 1024;

export async function readJson(file) {
  return JSON.parse(await readFile(file, "utf8"));
}

export async function writeJson(file, value) {
  await writeFile(file, JSON.stringify(value, null, 2) + "\n", "utf8");
}

/** Extrae los ids del registro `licenses` de src/lib/licenses.ts sin ejecutar TS. */
export async function readLicenseIds() {
  const source = await readFile(LICENSES_TS, "utf8");
  const ids = new Set();
  const re = /^\s{2}"([A-Za-z0-9.+_-]+)":\s*\{/gm;
  let match;
  while ((match = re.exec(source))) ids.add(match[1]);
  return ids;
}

export function isSafeRelative(file) {
  if (typeof file !== "string" || !file) return false;
  if (file.includes("\\") || file.includes("\0")) return false;
  if (file.startsWith("/") || /^[A-Za-z]:/.test(file)) return false;
  const normalized = path.posix.normalize(file);
  if (normalized.startsWith("../") || normalized === "..") return false;
  return normalized === file;
}

export function isHttpsUrl(value) {
  if (typeof value !== "string" || !/^https:\/\/[^\s]+$/.test(value)) return false;
  try {
    const url = new URL(value);
    return url.protocol === "https:";
  } catch {
    return false;
  }
}

export function slugify(value) {
  return String(value || "")
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 60);
}

export function today() {
  const now = new Date();
  const offset = now.getTimezoneOffset();
  return new Date(now.getTime() - offset * 60000).toISOString().slice(0, 10);
}

export function formatBytes(bytes) {
  if (bytes < 1024) return bytes + " B";
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + " KB";
  return (bytes / (1024 * 1024)).toFixed(2) + " MB";
}
