#!/usr/bin/env node
/* Valida el catálogo de FLMX: esquema, licencias, archivos locales,
   medios y registro de permisos.

   Uso: node tools/validate.mjs [--quiet] */

import { readdir, stat } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  ACCOUNTS,
  CATALOG_JSON,
  COSTS,
  GRANTS_JSON,
  MAX_FILE_BYTES,
  PUBLIC_DIR,
  ROOT,
  SCOPES,
  isHttpsUrl,
  isSafeRelative,
  readJson,
  readLicenseIds,
} from "./catalog.mjs";

const DATE_RE = /^\d{4}-\d{2}-\d{2}$/;
const ID_RE = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
const GRANT_ID_RE = /^LIC-\d{4}-\d{4}$/;
const HEX_RE = /^#[0-9a-fA-F]{3,8}$/;

function isValidDate(value) {
  if (typeof value !== "string" || !DATE_RE.test(value)) return false;
  const date = new Date(value + "T12:00:00Z");
  return !Number.isNaN(date.getTime()) && date.toISOString().slice(0, 10) === value;
}

function isString(value) {
  return typeof value === "string" && value.trim().length > 0;
}

function isStringArray(value) {
  return Array.isArray(value) && value.length > 0 && value.every(isString);
}

export async function validateProject(options = {}) {
  const root = options.root || ROOT;
  const quiet = Boolean(options.quiet);
  const errors = [];
  const warnings = [];
  const stats = { assets: 0, categories: 0, local: 0, external: 0, files: 0, bytes: 0, grants: 0 };

  let data;
  try {
    data = await readJson(path.join(root, "src", "data", "catalog.json"));
  } catch (error) {
    return { errors: [`No se pudo leer src/data/catalog.json: ${error.message}`], warnings, stats, data: null };
  }

  if (!data || typeof data !== "object" || Array.isArray(data)) {
    return { errors: ["src/data/catalog.json debe ser un objeto."], warnings, stats, data: null };
  }

  if (!isString(data.version)) errors.push("catalog.version debe ser un string no vacío.");
  if (!isValidDate(data.updated)) errors.push("catalog.updated debe ser una fecha YYYY-MM-DD válida.");
  if (!Array.isArray(data.categories)) errors.push("catalog.categories debe ser un array.");
  if (!Array.isArray(data.assets)) errors.push("catalog.assets debe ser un array.");
  if (errors.length) return { errors, warnings, stats, data };

  const licenseIds = await readLicenseIds();
  if (!licenseIds.size) errors.push("No se pudieron leer las licencias de src/lib/licenses.ts.");

  const categoryMap = new Map();
  for (const [index, category] of data.categories.entries()) {
    const label = `categories[${index}]`;
    if (!category || typeof category !== "object") {
      errors.push(`${label} debe ser un objeto.`);
      continue;
    }
    if (!ID_RE.test(category.id || "")) errors.push(`${label}.id no es un slug válido: ${category.id}`);
    if (categoryMap.has(category.id)) errors.push(`${label}.id duplicado: ${category.id}`);
    categoryMap.set(category.id, category);

    for (const key of ["name", "prefix", "glyph", "tagline"]) {
      if (!isString(category[key])) errors.push(`${label}.${key} debe ser un string no vacío.`);
    }
    if (category.prefix && !ID_RE.test(category.prefix)) errors.push(`${label}.prefix debe ser un slug.`);
    if (category.dir !== undefined) {
      if (!isSafeRelative(category.dir)) errors.push(`${label}.dir no es una ruta relativa segura.`);
      else if (!category.dir.startsWith("assets/")) errors.push(`${label}.dir debe vivir dentro de assets/.`);
    }
  }
  stats.categories = categoryMap.size;

  const assetIds = new Set();
  const filePaths = new Set();
  const usedCategories = new Set();

  for (const [index, asset] of data.assets.entries()) {
    const label = `assets[${index}] (${asset?.id || "sin id"})`;
    if (!asset || typeof asset !== "object") {
      errors.push(`${label} debe ser un objeto.`);
      continue;
    }

    if (!ID_RE.test(asset.id || "")) errors.push(`${label}.id debe ser un slug en minúsculas.`);
    else if (assetIds.has(asset.id)) errors.push(`${label}.id duplicado: ${asset.id}`);
    else assetIds.add(asset.id);

    const category = categoryMap.get(asset.category);
    if (!category) errors.push(`${label}.category no existe: ${asset.category}`);
    else usedCategories.add(asset.category);

    for (const key of ["title", "summary", "description", "author"]) {
      if (!isString(asset[key])) errors.push(`${label}.${key} debe ser un string no vacío.`);
    }

    if (!isStringArray(asset.tags)) errors.push(`${label}.tags debe ser un array no vacío de strings.`);
    if (!isStringArray(asset.formats)) errors.push(`${label}.formats debe ser un array no vacío de strings.`);
    if (!licenseIds.has(asset.license)) errors.push(`${label}.license no está en src/lib/licenses.ts: ${asset.license}`);
    if (asset.licenseNote !== undefined && !isString(asset.licenseNote)) {
      errors.push(`${label}.licenseNote debe ser un string no vacío.`);
    }

    if (!isValidDate(asset.updated)) errors.push(`${label}.updated debe ser una fecha YYYY-MM-DD válida.`);
    if (asset.verified !== undefined && !isValidDate(asset.verified)) {
      errors.push(`${label}.verified debe ser una fecha YYYY-MM-DD válida.`);
    }
    if (asset.version !== undefined && !isString(String(asset.version))) {
      errors.push(`${label}.version debe ser un string no vacío.`);
    }

    if (asset.origin !== "local" && asset.origin !== "external") {
      errors.push(`${label}.origin debe ser "local" o "external".`);
    }
    const isLocal = asset.origin === "local";

    const source = asset.source;
    if (!source || typeof source !== "object" || Array.isArray(source)) {
      errors.push(`${label}.source es obligatorio (crédito y atribución).`);
    } else {
      for (const key of ["site", "url", "editor", "thanks"]) {
        if (!isString(source[key])) errors.push(`${label}.source.${key} debe ser un string no vacío.`);
      }
      if (!isHttpsUrl(source.url)) errors.push(`${label}.source.url debe ser una URL https válida.`);
    }

    if (asset.origin === "external") {
      if (Array.isArray(asset.files) && asset.files.length > 0) {
        errors.push(`${label}.files debe estar vacío en recursos externos; enlaza a source.url.`);
      }
    } else if (isLocal) {
      if (!Array.isArray(asset.files) || asset.files.length === 0) {
        errors.push(`${label}.files debe ser un array no vacío en recursos locales.`);
      } else {
        let folder = null;
        for (const [fileIndex, file] of asset.files.entries()) {
          const fileLabel = `${label}.files[${fileIndex}]`;
          if (!file || typeof file !== "object") {
            errors.push(`${fileLabel} debe ser un objeto.`);
            continue;
          }
          if (!isString(file.label)) errors.push(`${fileLabel}.label debe ser un string no vacío.`);
          if (!isSafeRelative(file.path)) {
            errors.push(`${fileLabel}.path no es una ruta relativa segura: ${file.path}`);
            continue;
          }
          if (!file.path.startsWith("assets/")) {
            errors.push(`${fileLabel}.path debe empezar por assets/: ${file.path}`);
            continue;
          }
          if (category?.dir && !file.path.startsWith(category.dir + "/")) {
            errors.push(`${fileLabel}.path debe estar dentro de ${category.dir}/: ${file.path}`);
            continue;
          }
          if (filePaths.has(file.path)) errors.push(`${fileLabel}.path está repetido: ${file.path}`);
          filePaths.add(file.path);

          const absolute = path.join(root, "public", file.path);
          try {
            const info = await stat(absolute);
            if (!info.isFile()) errors.push(`${fileLabel}.path no es un archivo: ${file.path}`);
            else {
              stats.files += 1;
              stats.bytes += info.size;
              if (info.size > MAX_FILE_BYTES) {
                errors.push(`${fileLabel}.path supera 20 MB (${info.size} bytes): ${file.path}`);
              }
            }
          } catch {
            errors.push(`${fileLabel}.path no existe en public/: ${file.path}`);
          }

          if (category?.dir) {
            const relative = file.path.slice(category.dir.length + 1);
            folder = relative.split("/")[0];
          }
        }

        if (category?.dir && folder) {
          try {
            const entries = await readdir(path.join(root, "public", category.dir, folder));
            if (!entries.some((entry) => /^readme\.md$/i.test(entry))) {
              warnings.push(`${label}: no hay README.md en public/${category.dir}/${folder}/.`);
            }
          } catch {
            warnings.push(`${label}: no se pudo revisar la carpeta public/${category.dir}/${folder}/.`);
          }
        }
      }
    }

    if (asset.preview !== undefined) {
      if (!asset.preview || typeof asset.preview !== "object" || Array.isArray(asset.preview)) {
        errors.push(`${label}.preview debe ser un objeto.`);
      } else {
        if (!isString(asset.preview.kind)) errors.push(`${label}.preview.kind debe ser un string no vacío.`);
        if (asset.preview.palette !== undefined) {
          if (!Array.isArray(asset.preview.palette) || asset.preview.palette.some((color) => !HEX_RE.test(color))) {
            errors.push(`${label}.preview.palette debe ser un array de colores hex.`);
          }
        }
      }
    }

    for (const key of ["platforms", "compatibility"]) {
      if (asset[key] !== undefined && !isStringArray(asset[key])) {
        errors.push(`${label}.${key} debe ser un array no vacío de strings.`);
      }
    }
    if (asset.cost !== undefined && !COSTS.has(asset.cost)) {
      errors.push(`${label}.cost no permitido: ${asset.cost}`);
    }
    if (asset.account !== undefined && !ACCOUNTS.has(asset.account)) {
      errors.push(`${label}.account no permitido: ${asset.account}`);
    }
    if (asset.costNote !== undefined && !isString(asset.costNote)) errors.push(`${label}.costNote está vacío.`);
    if (asset.accountNote !== undefined && !isString(asset.accountNote)) errors.push(`${label}.accountNote está vacío.`);
    if (asset.repo !== undefined && !isHttpsUrl(asset.repo)) errors.push(`${label}.repo debe ser https.`);
    if (asset.legacy !== undefined && typeof asset.legacy !== "boolean") {
      errors.push(`${label}.legacy debe ser booleano.`);
    }

    if (asset.links !== undefined) {
      if (!Array.isArray(asset.links)) errors.push(`${label}.links debe ser un array.`);
      else {
        for (const [linkIndex, link] of asset.links.entries()) {
          if (!isString(link?.label)) errors.push(`${label}.links[${linkIndex}].label está vacío.`);
          if (!isHttpsUrl(link?.url)) errors.push(`${label}.links[${linkIndex}].url debe ser https.`);
        }
      }
    }

    if (asset.media !== undefined) {
      const poster = asset.media?.poster;
      if (poster !== undefined && !isHttpsUrl(poster) && !/^\/assets\//.test(poster)) {
        errors.push(`${label}.media.poster debe ser https o una ruta /assets/.`);
      }
      const sample = asset.media?.sample;
      if (sample !== undefined) {
        if (typeof sample === "string") {
          if (!isHttpsUrl(sample) && !/^\/assets\//.test(sample)) {
            errors.push(`${label}.media.sample debe ser https o una ruta /assets/.`);
          }
        } else if (sample && typeof sample === "object") {
          if (sample.type !== "video" && sample.type !== "audio") {
            errors.push(`${label}.media.sample.type debe ser "video" o "audio".`);
          }
          if (!isHttpsUrl(sample.url) && !/^\/assets\//.test(sample.url || "")) {
            errors.push(`${label}.media.sample.url debe ser https o una ruta /assets/.`);
          }
        } else {
          errors.push(`${label}.media.sample debe ser un string o un objeto {type,url}.`);
        }
      }
    }

    if (isLocal) stats.local += 1;
    else stats.external += 1;
    stats.assets += 1;
  }

  for (const id of categoryMap.keys()) {
    if (!usedCategories.has(id)) warnings.push(`La categoría ${id} no tiene recursos.`);
  }

  if (filePaths.size === 0) warnings.push("El catálogo no declara archivos locales.");

  /* Registro público de permisos */
  try {
    const grantsData = await readJson(path.join(root, "data", "license-grants.json"));
    if (!grantsData || !Array.isArray(grantsData.grants)) {
      errors.push("data/license-grants.json debe tener un array grants.");
    } else {
      if (grantsData.updated !== undefined && !isValidDate(grantsData.updated)) {
        errors.push("data/license-grants.json updated debe ser una fecha válida.");
      }
      const grantIds = new Set();
      for (const [index, grant] of grantsData.grants.entries()) {
        const label = `grants[${index}]`;
        if (!grant || typeof grant !== "object") {
          errors.push(`${label} debe ser un objeto.`);
          continue;
        }
        if (!GRANT_ID_RE.test(grant.id || "")) errors.push(`${label}.id debe tener formato LIC-AAAA-0000.`);
        else if (grantIds.has(grant.id)) errors.push(`${label}.id duplicado: ${grant.id}`);
        else grantIds.add(grant.id);
        if (!assetIds.has(grant.assetId)) errors.push(`${label}.assetId no existe: ${grant.assetId}`);
        if (!isString(grant.holder)) errors.push(`${label}.holder está vacío.`);
        if (!SCOPES.has(grant.scope)) errors.push(`${label}.scope no permitido: ${grant.scope}`);
        if (!isValidDate(grant.issued)) errors.push(`${label}.issued debe ser una fecha válida.`);
        if (grant.public !== undefined && typeof grant.public !== "boolean") {
          errors.push(`${label}.public debe ser booleano.`);
        }
      }
      stats.grants = grantsData.grants.length;
    }
  } catch (error) {
    errors.push(`No se pudo leer data/license-grants.json: ${error.message}`);
  }

  if (!quiet) {
    console.log("");
    console.log("FLMX · validación del catálogo");
    console.log("──────────────────────────────");
    console.log(`recursos     ${stats.assets}`);
    console.log(`categorías   ${stats.categories}`);
    console.log(`externos     ${stats.external}`);
    console.log(`locales      ${stats.local}`);
    console.log(`archivos     ${stats.files}`);
    console.log(`peso local   ${(stats.bytes / 1024 / 1024).toFixed(2)} MB`);
    console.log(`permisos     ${stats.grants}`);
    if (warnings.length) {
      console.log("\nAvisos:");
      warnings.forEach((warning) => console.log(`  ! ${warning}`));
    }
    if (errors.length) {
      console.log("\nErrores:");
      errors.forEach((error) => console.log(`  ✗ ${error}`));
      console.log("\nValidación fallida.");
    } else {
      console.log("\nOK · catálogo válido.");
    }
  }

  return { errors, warnings, stats, data };
}

const invokedDirectly = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);

if (invokedDirectly) {
  const result = await validateProject({ quiet: process.argv.includes("--quiet") });
  process.exit(result.errors.length ? 1 : 0);
}
