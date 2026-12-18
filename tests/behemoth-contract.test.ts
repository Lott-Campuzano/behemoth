/**
 * Behemoth — Pruebas de contrato offline (ejecutables con Node 22+ sin descarga externa):
 * verifica estructura de Playwright, cobertura de controles globales, contraste WCAG/APCA
 * y aislamiento estricto de versionado.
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

test("1. playwright.config.ts cubre multi-pantalla (1440px, 768px, 375px)", () => {
  const cfg = fs.readFileSync(path.join(ROOT, "playwright.config.ts"), "utf8");
  assert.ok(cfg.includes("desktop-1440") && cfg.includes("tablet-768") && cfg.includes("mobile-375"));
  assert.ok(cfg.includes("BASE_URL"));
});

test("2. customizer-globals.spec.ts verifica --ui-opacity, --ui-radius, --ui-radius-media, 30 presets y data-font-preset", () => {
  const spec = fs.readFileSync(path.join(ROOT, "tests/customizer-globals.spec.ts"), "utf8");
  for (const token of [
    "--ui-opacity",
    "--ui-radius",
    "--ui-radius-media",
    "data-font-preset",
    "Nintendo Wii (Metepec)",
    "Nintendo GameCube (Ixtapan)",
    "Xbox Original (1ra Gen) (Toluca)",
    "BeOS (Acapulco)",
    "webOS Palm (Madero)",
    "data-fractal-glass",
    "data-bokeh-mode",
  ]) {
    assert.ok(spec.includes(token), `Falta aserción para ${token} en customizer-globals.spec.ts`);
  }
});

test("3. a11y-contrast.spec.ts valida WCAG AA, APCA, Pigmento y cero overflow horizontal", () => {
  const spec = fs.readFileSync(path.join(ROOT, "tests/a11y-contrast.spec.ts"), "utf8");
  assert.ok(spec.includes("wcagRatio") && spec.includes("apcaAbs"));
  assert.ok(spec.includes("scrollWidth") && spec.includes("innerWidth"));
  assert.ok(spec.includes("Escape"));
});

test("4. Behemoth no hereda la numeración de versiones de La Freqüencia", () => {
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
  assert.ok(!String(pkg.version).startsWith("3."), `Versión acoplada detectada: ${pkg.version}`);
  assert.ok(pkg.bin["behemoth-qa"] && pkg.bin["behemoth-malware-scan"] && pkg.bin["fq-qa"]);
});

test("5. Fusión completa del programa ISO 25010/27001, Anti-Malware, Benchmark y plantillas CI", () => {
  for (const rel of [
    "bin/run-qa.mjs",
    "bin/scan-malware.mjs",
    "bin/run-media-benchmark.mjs",
    "checklists/ISO-25010-27001.md",
    "templates/.coderabbit.yaml",
    "templates/test-gate.yml",
  ]) {
    assert.ok(fs.existsSync(path.join(ROOT, rel)), `Falta archivo fusionado ${rel}`);
  }
});

console.log(`\nResumen behemoth: ${passed} pruebas aprobadas.`);
if (process.exitCode && process.exitCode !== 0) process.exit(process.exitCode);
