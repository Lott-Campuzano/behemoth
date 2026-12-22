/**
 * Pruebas estructurales y de contrato para react-nostalgia:
 * - Motor Audaz reemplaza por completo a framer-motion (cero dependencia en package.json e imports)
 * - Créditos explícitos a Framer Motion (MIT) en README
 * - Existencia de los 5 hooks (useFractal, useBokeh, usePigmento, useSerifa, useAudaz) y adaptador React de Audaz
 * - Existencia de los 13 componentes, soporte de estados, --ui-opacity / --ui-radius / --ui-radius-media
 * - Aislamiento de versionado respecto a La Freqüencia
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { resolveComponentState } from "../src/types.ts";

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

console.log("=== React Nostalgia — Pruebas de Contratos, Audaz, Hooks y Componentes ===\n");

test("1. README documenta Audaz como reemplazo de Framer Motion con créditos explícitos (MIT)", () => {
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8");
  assert.ok(/Audaz/i.test(readme), "README debe documentar el motor Audaz");
  assert.ok(/Framer Motion/i.test(readme), "README debe dar créditos explícitos a Framer Motion");
  assert.ok(readme.includes("nostalgia-css"), "Debe referenciar nostalgia-css para proyectos sin React");
});

test("2. Los 5 hooks (useFractal, useBokeh, usePigmento, useSerifa, useAudaz) y el adaptador Audaz React existen sin framer-motion", () => {
  for (const hook of ["useFractal.ts", "useBokeh.ts", "usePigmento.ts", "useSerifa.ts", "useAudaz.ts"]) {
    const file = path.join(ROOT, "src/hooks", hook);
    assert.ok(fs.existsSync(file), `Falta hook: ${hook}`);
  }

  const audazAdapter = fs.readFileSync(path.join(ROOT, "src/audaz/index.tsx"), "utf8");
  for (const symbol of [
    "export const audaz",
    "export const motion",
    "export function AudazPresence",
    "export const AnimatePresence",
    "export function AudazConfig",
    "export function AudazGroup",
    "export function useReducedMotion",
    "export function useMotionValue",
    "export function useSpring",
    "export function useTransform",
    "export function useInView",
    "export function useScroll",
    "export function useAnimationControls",
    "export function useAnimate",
    "export function useMotionBlur",
    "computeBokehMotionBlur",
    "AUDAZ_CREDITS",
  ]) {
    assert.ok(audazAdapter.includes(symbol), `Falta símbolo Audaz en React adapter: ${symbol}`);
  }
  assert.ok(!/from\s+["']framer-motion["']/.test(audazAdapter), "Audaz adapter no debe importar framer-motion");
});

test("3. Los 13 componentes existen, usan Audaz (cero framer-motion) y propagan controles globales", () => {
  const components = [
    "Navbar.tsx",
    "PlayerBar.tsx",
    "SurfaceCard.tsx",
    "Drawer.tsx",
    "Modal.tsx",
    "Media.tsx",
    "Avatar.tsx",
    "Embed.tsx",
    "Button.tsx",
    "Input.tsx",
    "Slider.tsx",
    "Badge.tsx",
    "List.tsx",
  ];
  for (const comp of components) {
    const full = path.join(ROOT, "src/components", comp);
    assert.ok(fs.existsSync(full), `Falta componente ${comp}`);
    const src = fs.readFileSync(full, "utf8");
    assert.ok(src.includes("data-state="), `${comp} debe exponer data-state`);
    assert.ok(!/from\s+["']framer-motion["']/.test(src), `${comp} no debe importar framer-motion`);
  }

  for (const mediaComp of ["Media.tsx", "Avatar.tsx", "Embed.tsx", "PlayerBar.tsx"]) {
    const src = fs.readFileSync(path.join(ROOT, "src/components", mediaComp), "utf8");
    assert.ok(src.includes("--ui-radius-media"), `${mediaComp} debe respetar --ui-radius-media`);
  }

  for (const glassComp of ["Navbar.tsx", "Drawer.tsx", "Modal.tsx", "SurfaceCard.tsx", "PlayerBar.tsx"]) {
    const src = fs.readFileSync(path.join(ROOT, "src/components", glassComp), "utf8");
    assert.ok(src.includes("--ui-opacity"), `${glassComp} debe respetar --ui-opacity`);
  }
});

test("4. resolveComponentState cubre la jerarquía de estados, sin framer-motion y versionado desacoplado", () => {
  assert.equal(resolveComponentState({}), "default");
  assert.equal(resolveComponentState({ disabled: true, loading: true }), "disabled");
  assert.equal(resolveComponentState({ loading: true }), "loading");
  assert.equal(resolveComponentState({ error: "Error" }), "error");
  assert.equal(resolveComponentState({ empty: true }), "empty");
  assert.equal(resolveComponentState({ state: "focus-visible" }), "focus-visible");

  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
  assert.equal(pkg.peerDependencies?.["framer-motion"], undefined, "framer-motion debe eliminarse de peerDependencies");
  assert.ok(!String(pkg.version).startsWith("3."), "react-nostalgia no debe heredar versión v3.x");
});

console.log(`\nResumen react-nostalgia: ${passed} pruebas aprobadas.`);
if (process.exitCode && process.exitCode !== 0) {
  process.exit(process.exitCode);
}
