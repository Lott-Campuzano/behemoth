import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  apcaContrast,
  BOKEH_MODES,
  createNostalgiaRuntime,
  FRACTAL_GLASS_TYPES,
  PRESET_CATALOG,
  SERIFA_KITS,
  wcagContrast,
} from "../src/runtime/engines.js";
import { initNostalgiaTailwind, TAILWIND_CREDITS } from "../src/tailwind/index.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");

let passed = 0;
function test(name, fn) {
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

console.log("=== Nostalgia CSS — Pruebas Vanilla (Sin React) ===\n");

test("1. Runtime vanilla expone 30 presets, 24 cristales Fractal, 7 modos Bokeh y 3 kits Serifa", () => {
  assert.equal(PRESET_CATALOG.length, 30);
  assert.equal(FRACTAL_GLASS_TYPES.length, 24);
  assert.equal(BOKEH_MODES.length, 7);
  assert.equal(SERIFA_KITS.length, 3);
});

test("2. Todas las 13 hojas CSS de componentes existen y usan capas + controles globales", () => {
  const expected = [
    "navbar.css", "player-bar.css", "surface-card.css", "drawer.css", "modal.css",
    "media.css", "avatar.css", "embed.css", "button.css", "input.css", "slider.css", "badge.css", "list.css",
  ];
  for (const file of expected) {
    const full = path.join(ROOT, "src/components", file);
    assert.ok(fs.existsSync(full), `Falta componente CSS ${file}`);
    const content = fs.readFileSync(full, "utf8");
    assert.ok(content.includes("@layer components"), `${file} debe declarar @layer components`);
  }
  const layers = fs.readFileSync(path.join(ROOT, "src/styles/layers.css"), "utf8");
  assert.ok(!/helvetica/i.test(layers), "Cero Helvetica en layers.css");
  assert.ok(layers.includes("--ui-opacity") && layers.includes("--ui-radius") && layers.includes("--ui-radius-media"));
});

test("3. Runtime actualiza data-font-preset independiente de data-theme y evalúa WCAG/APCA", () => {
  const styles = new Map();
  const fakeRoot = {
    dataset: {},
    style: { setProperty: (k, v) => styles.set(k, v) },
  };
  const rt = createNostalgiaRuntime(fakeRoot);
  rt.update({ theme: "windows-95", fontPreset: "framer", opacity: 0.72, radiusPx: 18, mediaRadiusPx: 14 });
  assert.equal(fakeRoot.dataset.theme, "windows-95");
  assert.equal(fakeRoot.dataset.fontPreset, "framer");
  assert.equal(styles.get("--ui-opacity"), "0.72");
  assert.equal(styles.get("--ui-radius"), "18px");
  assert.equal(styles.get("--ui-radius-media"), "14px");

  rt.resetFontPreset();
  assert.equal(fakeRoot.dataset.theme, "windows-95");
  assert.equal(fakeRoot.dataset.fontPreset, "theme-default");

  assert.ok(wcagContrast("#151514", "#ffffff") >= 15);
  assert.ok(Math.abs(apcaContrast("#151514", "#ffffff")) >= 90);
});

test("4. Cero React/Framer Motion en package.json y sin versión acoplada a La Freqüencia", () => {
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
  assert.equal(pkg.dependencies, undefined);
  assert.equal(pkg.peerDependencies, undefined);
  assert.ok(!String(pkg.version).startsWith("3."));
});

test("5. Runtime JIT de Nostalgia Tailwind Engine funciona en JS puro sin React ni Helvetica", () => {
  assert.equal(TAILWIND_CREDITS.basedOn.name, "Tailwind CSS");
  assert.equal(TAILWIND_CREDITS.basedOn.license, "MIT");

  const preflight = fs.readFileSync(path.join(ROOT, "src/tailwind/preflight.css"), "utf8");
  assert.ok(!/helvetica/i.test(preflight), "Cero Helvetica en preflight.css");

  const styleNode = { textContent: "", setAttribute: () => {}, isConnected: true };
  const fakeDoc = {
    head: { appendChild: () => {} },
    getElementById: () => null,
    createElement: () => styleNode,
    querySelectorAll: () => [
      { getAttribute: () => "flex items-center gap-3 rounded-ui bg-signal/15 sm:px-6" },
    ],
  };

  const rt = initNostalgiaTailwind(fakeDoc, {}, { observe: false });
  assert.ok(styleNode.textContent.includes(".flex { display: flex; }"));
  assert.ok(styleNode.textContent.includes("rgb(var(--signal-rgb) / 0.15)"));
  assert.ok(styleNode.textContent.includes("var(--ui-radius, 12px)"));
  assert.ok(styleNode.textContent.includes("@media (min-width: 640px)"));
  assert.ok(rt.getStats().compiledRules >= 5);
  rt.destroy();
});

console.log(`\nResumen nostalgia-css: ${passed} pruebas aprobadas.`);
if (process.exitCode && process.exitCode !== 0) process.exit(process.exitCode);
