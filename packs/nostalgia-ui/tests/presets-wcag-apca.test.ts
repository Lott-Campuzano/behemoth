/**
 * Suite de pruebas unitarias de Nostalgia UI Core:
 * - 30 presets canónicos (reemplazos Nintendo Wii/GameCube/Xbox Original + desambiguaciones BeOS/webOS Palm)
 * - 60 paletas (30 x Claro/Oscuro) validadas contra WCAG 2.1 AA (>= 4.5:1) y APCA (|Lc| >= 60)
 * - Modo de seguridad Pigmento ante valores extremos
 * - Motor Fractal (24 tipos de cristal exactos + shader.frag + fallback.css)
 * - Motor Bokeh (7 modos exactos + low-power + prefers-reduced-motion)
 * - Selector Serifa (<= 3 fuentes por paleta, 3 kits de 3 fuentes + enlaces + 30 presets cruzados)
 * - Cero Helvetica y trazabilidad de forks/manifest.json
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { CANONICAL_PRESETS, resolvePresetId } from "../src/presets/catalog.ts";
import { TYPOGRAPHY_PRESETS } from "../src/presets/typography-presets.ts";
import {
  evaluateDualContrast,
  evaluateSurfaceSafety,
} from "../engines/pigmento/contrast-wcag-apca.ts";
import { buildDualScales } from "../engines/pigmento/scales.ts";
import { FRACTAL_GLASS_TYPES } from "../engines/fractal/glass-types.ts";
import { BOKEH_MODES } from "../engines/bokeh/modes.ts";
import { computeEffectiveBokehRadius, DEFAULT_BOKEH_CONFIG } from "../engines/bokeh/controller.ts";
import { assertValidFontPalette, generateSerifaKits } from "../selectors/serifa/kits.ts";
import { resolveCrossTypography } from "../selectors/serifa/cross-font.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");

let passed = 0;

function test(name: string, fn: () => void): void {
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

console.log("=== Nostalgia UI Core — Pruebas de 30 Presets, WCAG/APCA, Motores y Serifa ===\n");

test("1. Catálogo canónico tiene exactamente 30 presets con nombres finales exactos e inspiración preservada", () => {
  assert.equal(CANONICAL_PRESETS.length, 30, "Debe haber exactamente 30 presets canónicos");

  const expectedFinalNames = [
    "Portales",
    "Metepec",
    "Ixtapan",
    "Toluca",
    "Pedregal",
    "Matorrales",
    "Tenancingo",
    "Bosques",
    "Lerma",
    "Villa",
    "Manantiales",
    "Guerrero",
    "Malinalco",
    "Teneria",
    "Zitacuaro",
    "Cienega",
    "Trinidad",
    "Ixtapita",
    "Acapulco",
    "Tonatico",
    "Coatepec",
    "Madero",
    "Cerrito",
    "Quiroga",
    "Janitzio",
    "Reforma",
    "Tampico",
    "Altamira",
    "Chiapas",
    "Veracruz",
  ];

  CANONICAL_PRESETS.forEach((preset, idx) => {
    assert.equal(preset.order, idx + 1, `Orden incorrecto en ${preset.id}`);
    assert.equal(preset.label, expectedFinalNames[idx], `Nombre final #${idx + 1} no coincide`);
    assert.equal(preset.alias, expectedFinalNames[idx], `Alias #${idx + 1} debe coincidir con el nombre final`);
    assert.ok(preset.inspiration.length > 0, `Debe conservar referencia de inspiración en ${preset.id}`);
  });

  // Migración retrocompatible + resolución por nombre final
  assert.equal(resolvePresetId("material-you-expressive"), "nintendo-wii");
  assert.equal(resolvePresetId("liquid-glass"), "nintendo-gamecube");
  assert.equal(resolvePresetId("nothing"), "xbox-original");
  assert.equal(resolvePresetId("editorial"), "editorial-clasico");
  assert.equal(resolvePresetId("metepec"), "nintendo-wii");
  assert.equal(resolvePresetId("ixtapan"), "nintendo-gamecube");
  assert.equal(resolvePresetId("toluca"), "xbox-original");
  assert.equal(resolvePresetId("ixtapita"), "windows-95");
  assert.equal(resolvePresetId("manantiales"), "macos-x-aqua");
  assert.equal(resolvePresetId("acapulco"), "beos");
  assert.equal(resolvePresetId("madero"), "webos");
});

test("2. Todas las 60 paletas (30 presets x Claro/Oscuro) cumplen WCAG AA (>= 4.5:1) y APCA (|Lc| >= 60)", () => {
  for (const preset of CANONICAL_PRESETS) {
    for (const mode of ["light", "dark"] as const) {
      const pal = preset[mode];

      const paper = evaluateDualContrast(pal.paper, pal.surface);
      const paperDim = evaluateDualContrast(pal.paperDim, pal.surface);
      const muted = evaluateDualContrast(pal.muted, pal.surface);
      const signal = evaluateDualContrast(pal.signal, pal.surface);
      const onSignal = evaluateDualContrast(pal.onSignal, pal.signal);

      assert.ok(paper.passesWcagAA, `${preset.id}.${mode} paper WCAG ${paper.wcagRatio} < 4.5`);
      assert.ok(paper.passesApcaPrimary, `${preset.id}.${mode} paper APCA ${paper.apcaAbs} < 75`);
      assert.ok(paperDim.passesWcagAA, `${preset.id}.${mode} paperDim WCAG ${paperDim.wcagRatio} < 4.5`);
      assert.ok(paperDim.passesApcaBody, `${preset.id}.${mode} paperDim APCA ${paperDim.apcaAbs} < 60`);
      assert.ok(muted.passesWcagAA, `${preset.id}.${mode} muted WCAG ${muted.wcagRatio} < 4.5`);
      assert.ok(muted.passesApcaBody, `${preset.id}.${mode} muted APCA ${muted.apcaAbs} < 60`);
      assert.ok(signal.passesWcagAA, `${preset.id}.${mode} signal WCAG ${signal.wcagRatio} < 4.5`);
      assert.ok(signal.passesApcaBody, `${preset.id}.${mode} signal APCA ${signal.apcaAbs} < 60`);
      assert.ok(onSignal.passesWcagAA, `${preset.id}.${mode} onSignal WCAG ${onSignal.wcagRatio} < 4.5`);
    }
  }
});

test("3. Pigmento genera escalas perceptuales OKLCH (12 pasos claro/oscuro) y activa modo seguridad ante valores extremos", () => {
  const scales = buildDualScales("#5638b8");
  assert.equal(scales.light.length, 12);
  assert.equal(scales.dark.length, 12);

  const extreme = evaluateSurfaceSafety({
    textHex: "#666666",
    surfaceHex: "#ffffff",
    backdropHex: "#777777",
    accentHex: "#cccccc",
    opacity: 0.14,
    mode: "light",
  });
  assert.equal(extreme.safeModeActive, true);
  assert.equal(extreme.severity, "critical");
  assert.ok(extreme.warning && extreme.warning.includes("Pigmento"));
  assert.ok(extreme.recommendedOpacity >= 0.42);
});

test("4. Fractal define exactamente los 24 tipos de cristal, shader.frag y fallback.css", () => {
  assert.equal(FRACTAL_GLASS_TYPES.length, 24, "Fractal debe incluir exactamente 24 tipos de cristal");
  const uniqueIds = new Set(FRACTAL_GLASS_TYPES.map((g) => g.id));
  assert.equal(uniqueIds.size, 24, "IDs de cristales duplicados");

  const shader = fs.readFileSync(path.join(ROOT, "engines/fractal/shader.frag"), "utf8");
  assert.ok(shader.includes("uChromaEdge"), "Falta aberración cromática en bordes en shader.frag");
  assert.ok(shader.includes("uStrawWarp"), "Falta refracción efecto popote en shader.frag");

  const fallback = fs.readFileSync(path.join(ROOT, "engines/fractal/fallback.css"), "utf8");
  for (const glass of FRACTAL_GLASS_TYPES) {
    assert.ok(
      fallback.includes(`[data-fractal-glass="${glass.id}"]`),
      `Falta fallback CSS para el cristal "${glass.id}"`,
    );
  }
});

test("5. Bokeh define los 7 modos exactos, respeta bajo consumo y prefers-reduced-motion", () => {
  assert.equal(BOKEH_MODES.length, 7);
  const expected = ["movimiento", "radial", "miniatura", "gaussiano", "fondo", "selectivo", "de-lente"];
  assert.deepEqual(
    BOKEH_MODES.map((m) => m.id),
    expected,
  );

  const high = computeEffectiveBokehRadius(
    { ...DEFAULT_BOKEH_CONFIG, enabled: true, mode: "de-lente", radiusPx: 30, aperture: 1.4, lowPower: false },
    false,
  );
  const low = computeEffectiveBokehRadius(
    { ...DEFAULT_BOKEH_CONFIG, enabled: true, mode: "de-lente", radiusPx: 30, aperture: 1.4, lowPower: true },
    false,
  );
  assert.ok(low < high, "Modo bajo consumo debe reducir el radio de desenfoque");

  const reducedMotionBlur = computeEffectiveBokehRadius(
    { ...DEFAULT_BOKEH_CONFIG, enabled: true, mode: "movimiento", radiusPx: 20, aperture: 2.0, lowPower: false },
    true,
  );
  assert.equal(reducedMotionBlur, 0, "Bokeh movimiento debe desactivarse con prefers-reduced-motion");
});

test("6. Serifa garantiza <= 3 fuentes, 3 kits con enlaces, 30 presets de tipografía cruzada y cero Helvetica", () => {
  assert.equal(TYPOGRAPHY_PRESETS.length, 30);
  for (const tp of TYPOGRAPHY_PRESETS) {
    assert.equal(tp.fonts.length, 3);
    assertValidFontPalette(tp.fonts);
    assert.ok(!/helvetica/i.test(tp.displayStack + tp.sansStack + tp.monoStack));
  }

  const kits = generateSerifaKits("editorial");
  assert.equal(kits.length, 3, "Serifa debe devolver exactamente 3 kits");
  for (const kit of kits) {
    assert.equal(kit.fonts.length, 3, "Cada kit debe tener 3 fuentes");
    assert.ok(kit.searchLinks.length >= 4, "Cada kit debe incluir enlaces de búsqueda");
  }

  assert.throws(() => assertValidFontPalette(["Inter", "Roboto", "Fira Code", "Syne"]));
  assert.throws(() => assertValidFontPalette(["Helvetica", "Inter", "JetBrains Mono"]));

  // Tipografía cruzada independiente del tema
  const cross = resolveCrossTypography("framer", "windows-95");
  assert.equal(cross.fontPresetId, "framer");
  assert.ok(cross.displayStack.includes("Space Grotesk"));
});

test("7. forks/manifest.json traza todas las referencias exigidas y sin acoplamiento de versión a La Freqüencia", () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(ROOT, "forks/manifest.json"), "utf8"));
  const ids = new Set(manifest.entries.map((e: { id: string }) => e.id));
  for (const req of [
    "bootstrap",
    "tailwindcss",
    "angular-material",
    "leonardo",
    "material-theme-builder",
    "colorjourney",
    "radix-colors",
    "oklch",
    "realtime-colors",
    "catppuccin-palette",
    "fontjoy",
    "typescale",
    "typewolf",
    "component-gallery",
    "laws-of-ux",
  ]) {
    assert.ok(ids.has(req), `Falta referencia obligatoria en forks/manifest.json: ${req}`);
  }

  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
  assert.ok(!String(pkg.version).startsWith("3."), `package.json no debe heredar versión v3.x: ${pkg.version}`);
});

console.log(`\nResumen nostalgia-ui: ${passed} pruebas aprobadas.`);
if (process.exitCode && process.exitCode !== 0) {
  process.exit(process.exitCode);
}
