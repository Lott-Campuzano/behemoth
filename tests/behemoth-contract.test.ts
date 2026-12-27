/**
 * Behemoth — Pruebas de contrato offline (ejecutables con Node 22+ sin descarga externa):
 * verifica versionado independiente, utilidades heredadas, perfil genérico y ausencia de packs incrustados.
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");

let passed = 0;
function test(name: string, fn: () => void) {
  try {
    fn();
    passed += 1;
    console.log(`  [PASS] ${name}`);
  } catch (err) {
    console.error(`  [FAIL] ${name}`);
    console.error(err);
    process.exitCode = 1;
  }
}

console.log("=== Behemoth — Pruebas de Contrato y Configuración ===\n");

test("1. Behemoth no hereda la numeración de versiones de otros proyectos", () => {
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
  const cargo = fs.readFileSync(path.join(ROOT, "Cargo.toml"), "utf8");
  assert.ok(!String(pkg.version).startsWith("3."), `Versión acoplada detectada: ${pkg.version}`);
  assert.ok(pkg.bin["behemoth-qa"] && pkg.bin["behemoth-malware-scan"] && pkg.bin["fq-qa"]);
  assert.ok(cargo.includes(`version = "${pkg.version}"`), "Cargo.toml y package.json deben compartir versión");
});

test("2. El perfil incorporado genérico cubre todos los tipos de aplicación", () => {
  const profiles = fs.readFileSync(path.join(ROOT, "src/profiles.rs"), "utf8");
  for (const kind of ["front", "back", "fullstack", "static", "library", "unknown"]) {
    assert.ok(profiles.includes(`"${kind}"`), `Falta el tipo ${kind} en el perfil genérico`);
  }
  assert.ok(profiles.includes('pub const GENERIC_ID: &str = "generic"'));
  assert.ok(fs.readFileSync(path.join(ROOT, "src/profiles_cli.rs"), "utf8").includes("pub fn profile_cli"));
});

test("3. No quedan packs de proyectos incrustados en el binario", () => {
  assert.ok(!fs.existsSync(path.join(ROOT, "src/packs.rs")), "src/packs.rs debe estar eliminado");
  assert.ok(!fs.existsSync(path.join(ROOT, "packs")), "packs/ debe estar eliminado");
  const main = fs.readFileSync(path.join(ROOT, "src/main.rs"), "utf8");
  assert.ok(!main.includes("mod packs;"));
  assert.ok(main.includes("mod profiles;"));
  assert.ok(main.includes("--profile"), "La ayuda debe documentar --profile");
});

test("4. El catálogo -program documenta la gestión de perfiles", () => {
  const extra = fs.readFileSync(path.join(ROOT, "src/extra.rs"), "utf8");
  assert.ok(extra.includes("profile") && extra.includes("perfil"));
  const main = fs.readFileSync(path.join(ROOT, "src/main.rs"), "utf8");
  for (const sub of ["list", "show", "create", "edit", "delete", "reset"]) {
    assert.ok(main.includes(sub), `Falta documentar el subcomando ${sub}`);
  }
});

test("5. Utilidades heredadas y plantillas presentes", () => {
  for (const rel of [
    "bin/run-qa.mjs",
    "bin/scan-malware.mjs",
    "bin/run-media-benchmark.mjs",
    "checklists/ISO-25010-27001.md",
    "templates/.coderabbit.yaml",
    "templates/test-gate.yml",
  ]) {
    assert.ok(fs.existsSync(path.join(ROOT, rel)), `Falta archivo requerido ${rel}`);
  }
});

test("6. Los perfiles personalizados se guardan en el estado global eliminado por los desinstaladores", () => {
  const profiles = fs.readFileSync(path.join(ROOT, "src/profiles.rs"), "utf8");
  assert.ok(profiles.includes('behemoth_home().join("profiles.json")'));
  const util = fs.readFileSync(path.join(ROOT, "src/util.rs"), "utf8");
  assert.ok(util.includes("pub fn behemoth_home"));
});

test("7. El sitio de GitHub Pages es estático y solo usa HTML, CSS y JavaScript", () => {
  const docs = path.join(ROOT, "docs");
  for (const rel of ["docs/index.html", "docs/styles.css", "docs/app.js", "docs/favicon.svg", "docs/.nojekyll"]) {
    assert.ok(fs.existsSync(path.join(ROOT, rel)), `Falta el archivo del sitio ${rel}`);
  }

  const html = fs.readFileSync(path.join(docs, "index.html"), "utf8");
  assert.ok(/<html[^>]+lang="es"/.test(html), "El sitio debe declarar lang=\"es\"");
  assert.ok(/<meta[^>]+name="viewport"/.test(html), "El sitio debe incluir la meta viewport");
  assert.ok(/<title>[^<]+<\/title>/.test(html), "El sitio debe tener un título no vacío");
  assert.ok(!/<script[^>]+src="https?:/i.test(html), "El sitio no debe cargar scripts externos");
  assert.ok(!/<link[^>]+href="https?:[^"]+\.css"/i.test(html), "El sitio no debe cargar estilos externos");
  assert.ok(!/\son[a-z]+\s*=/i.test(html), "El sitio no debe usar manejadores de eventos inline");

  for (const match of html.matchAll(/(?:src|href)="([^"]+)"/g)) {
    const ref = match[1];
    if (ref.startsWith("#") || /^(https?:|mailto:|tel:)/.test(ref)) continue;
    const clean = ref.split(/[?#]/)[0];
    assert.ok(fs.existsSync(path.join(docs, clean)), `Referencia local rota en el sitio: ${ref}`);
  }

  const allowed = /\.(html|css|js|svg|png|otf|woff2|md)$/i;
  const files = fs.readdirSync(docs, { recursive: true }).map(String);
  for (const file of files) {
    const full = path.join(docs, file);
    if (!fs.statSync(full).isFile()) continue;
    assert.ok(allowed.test(file) || path.basename(file) === ".nojekyll", `Tipo de archivo no permitido en docs/: ${file}`);
  }
});

console.log(`\nResumen behemoth: ${passed} pruebas aprobadas.`);
if (process.exitCode && process.exitCode !== 0) process.exit(process.exitCode);
