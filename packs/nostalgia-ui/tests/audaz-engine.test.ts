/**
 * Suite de pruebas del motor de animaciones Audaz (`engines/audaz/`):
 * - Atribución y créditos explícitos a Framer Motion / Motion (MIT) en código, READMEs y forks/manifest.json
 * - Cero importaciones de `framer-motion` en todo el repositorio `nostalgia-ui`
 * - Física de resortes (`solveSpring`, `springToCssLinear`), valores reactivos (`audazValue`/`motionValue`)
 * - Expansión de keyframes por propiedad (`{ scale: [1, 1.55], opacity: [0.85, 0] }`)
 * - Gestos, arrastre elástico, FLIP `layout`/`layoutId`, presencia y `prefers-reduced-motion`
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  animate,
  audaz,
  AUDAZ_CREDITS,
  audazValue,
  BOUNCY_SPRING,
  computeBokehMotionBlur,
  createBokehMotionBlur,
  enableDrag,
  expandKeyframes,
  flipLayout,
  motionTemplate,
  presenceEnter,
  presenceExit,
  setAudazConfig,
  sharedLayoutTransition,
  solveSpring,
  SPRING_PRESETS,
  springToCssLinear,
  stagger,
  TACTILE_SPRING,
  transformValue,
  velocityValue,
} from "../engines/audaz/index.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");

let passed = 0;
const tasks: Array<{ name: string; fn: () => void | Promise<void> }> = [];

function test(name: string, fn: () => void | Promise<void>) {
  tasks.push({ name, fn });
}

function walkSourceFiles(dir: string, out: string[] = []): string[] {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === ".git" || entry.name === "node_modules") continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walkSourceFiles(full, out);
    else if (/\.(ts|tsx|js|mjs)$/.test(entry.name)) out.push(full);
  }
  return out;
}

function createMockElement(initialRect = { left: 0, top: 0, width: 100, height: 40 }) {
  const styles = new Map<string, string>();
  const animations: Array<{ frames: unknown; opts: unknown }> = [];
  let rect = { ...initialRect };
  let removed = false;

  return {
    dataset: {} as Record<string, string>,
    disabled: false,
    classList: { add() {}, remove() {} },
    style: new Proxy(
      {
        setProperty: (k: string, v: string) => styles.set(k, String(v)),
        removeProperty: (k: string) => styles.delete(k),
      } as Record<string, unknown>,
      {
        set(target, prop, value) {
          styles.set(String(prop), String(value));
          target[String(prop)] = String(value);
          return true;
        },
        get(target, prop) {
          if (prop in target) return target[String(prop)];
          return styles.get(String(prop)) ?? "";
        },
      },
    ),
    getAttribute: () => null,
    addEventListener() {},
    removeEventListener() {},
    getBoundingClientRect: () => ({ ...rect } as DOMRect),
    setRect(next: Partial<typeof rect>) {
      rect = { ...rect, ...next };
    },
    animate(frames: unknown, opts: unknown) {
      animations.push({ frames, opts });
      return { finished: Promise.resolve(), cancel() {} };
    },
    remove() {
      removed = true;
    },
    _styles: styles,
    _animations: animations,
    _isRemoved: () => removed,
  };
}

test("1. AUDAZ_CREDITS, READMEs y forks/manifest.json declaran explícitamente que Audaz se basa en Framer Motion (MIT)", () => {
  assert.equal(AUDAZ_CREDITS.engine, "Audaz");
  assert.equal(AUDAZ_CREDITS.license, "MIT");
  assert.match(AUDAZ_CREDITS.basedOn.name, /Framer Motion/i);
  assert.equal(AUDAZ_CREDITS.basedOn.license, "MIT");
  assert.ok(AUDAZ_CREDITS.basedOn.repository.includes("motiondivision/motion"));

  for (const rel of ["README.md", "packages/react-nostalgia/README.md", "packages/nostalgia-css/README.md"]) {
    const md = fs.readFileSync(path.join(ROOT, rel), "utf8");
    assert.ok(/Audaz/i.test(md), `${rel} debe documentar Audaz`);
    assert.ok(/Framer Motion/i.test(md), `${rel} debe dar créditos explícitos a Framer Motion`);
    assert.ok(/motiondivision\/motion|motion\.dev/i.test(md), `${rel} debe enlazar el proyecto base`);
  }

  const manifest = JSON.parse(fs.readFileSync(path.join(ROOT, "forks/manifest.json"), "utf8"));
  const fmEntry = manifest.entries.find((e: { id: string }) => e.id === "framer-motion");
  assert.ok(fmEntry, "forks/manifest.json debe registrar framer-motion como base de Audaz");
  assert.equal(fmEntry.license, "MIT");
});

test("2. Cero dependencias ni importaciones de `framer-motion` en todo nostalgia-ui", () => {
  const files = walkSourceFiles(ROOT).filter((f) => !f.endsWith(".test.ts") && !f.endsWith(".test.mjs"));
  for (const file of files) {
    const src = fs.readFileSync(file, "utf8");
    assert.ok(!/from\s+["']framer-motion["']/.test(src), `Import prohibido de framer-motion en ${file}`);
  }

  for (const pkgRel of ["package.json", "packages/react-nostalgia/package.json", "packages/nostalgia-css/package.json"]) {
    const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, pkgRel), "utf8"));
    const allDeps = { ...pkg.dependencies, ...pkg.peerDependencies, ...pkg.devDependencies };
    assert.equal(allDeps["framer-motion"], undefined, `${pkgRel} no debe depender de framer-motion`);
    assert.ok(!String(pkg.version).startsWith("3."), `${pkgRel} mantiene aislamiento de versión`);
  }
});

test("3. Física de resortes Audaz y compilador CSS linear(...) convergen y respetan sobreimpulso", () => {
  for (const preset of Object.values(SPRING_PRESETS)) {
    const solved = solveSpring(preset);
    assert.equal(solved.at(0), 0);
    assert.equal(solved.at(1), 1);
  }
  const bouncy = solveSpring(BOUNCY_SPRING);
  assert.ok(Math.max(...bouncy.samples) > 1.15);

  const linear = springToCssLinear(TACTILE_SPRING, 24);
  assert.ok(linear.easing.startsWith("linear(0.0000, ") && linear.easing.endsWith("1.0000)"));
});

test("4. expandKeyframes soporta arreglos por propiedad estilo Framer Motion y unidades px/deg", async () => {
  const frames = expandKeyframes({ scale: [1, 1.55], opacity: [0.85, 0], width: [0, 120] });
  assert.equal(frames.length, 2);
  assert.equal(frames[0].transform, "scale(1)");
  assert.equal(frames[0].opacity, 0.85);
  assert.equal(frames[0].width, "0px");
  assert.equal(frames[1].transform, "scale(1.55)");
  assert.equal(frames[1].opacity, 0);
  assert.equal(frames[1].width, "120px");

  setAudazConfig({ reducedMotion: "never" });
  const el = createMockElement();
  await animate(el as unknown as HTMLElement, { scale: [1, 1.55], opacity: [0.85, 0] }, { duration: 1.5, ease: "easeOut" }).finished;
  assert.equal(el._animations.length, 1);
  setAudazConfig({ reducedMotion: "user" });
});

test("5. Valores reactivos (audazValue, transformValue, velocityValue, motionTemplate), stagger, FLIP y presencia", async () => {
  const x = audazValue(0);
  const ratio = transformValue(x, [0, 100], [0, 1]);
  const vel = velocityValue(x);
  const tpl = motionTemplate`translate3d(${x}px, 0, 0)`;

  x.set(50);
  assert.equal(ratio.get(), 0.5);
  assert.ok(vel.get() > 0);
  assert.equal(tpl.get(), "translate3d(50px, 0, 0)");

  const s = stagger(0.05, { from: "center" });
  assert.equal(Number(s(1, 3).toFixed(2)), 0);

  setAudazConfig({ reducedMotion: "never" });
  const el = createMockElement({ left: 0, top: 0, width: 60, height: 30 });
  const flip = flipLayout(
    [el as unknown as HTMLElement],
    () => el.setRect({ left: 80, width: 120 }),
    TACTILE_SPRING,
  );
  assert.equal(flip.deltas[0].dx, -80);
  assert.equal(flip.deltas[0].sx, 0.5);
  await flip.finished;

  const targetEl = createMockElement({ left: 100, top: 20, width: 80, height: 30 });
  await sharedLayoutTransition({ left: 0, top: 0, width: 40, height: 30 }, targetEl as unknown as HTMLElement).finished;
  assert.equal(targetEl._animations.length, 1);

  const host = { appendChild() {} };
  const toast = createMockElement();
  await presenceEnter(host, toast as unknown as HTMLElement).finished;
  assert.equal(toast.dataset.audazPresence, "entered");
  await presenceExit(toast as unknown as HTMLElement).finished;
  assert.equal(toast.dataset.audazPresence, "exited");
  assert.equal(toast._isRemoved(), true);

  const handle = audaz(el as unknown as HTMLElement, { whileHover: { scale: 1.03 } });
  handle.destroy();
  setAudazConfig({ reducedMotion: "user" });
});

test("6. engines/audaz/audaz.css declara tokens --audaz-spring-*, @starting-style, scroll-driven, Motion Blur y reduced-motion", () => {
  const css = fs.readFileSync(path.join(ROOT, "engines/audaz/audaz.css"), "utf8");
  assert.ok(css.includes("--audaz-spring-tactile: linear("));
  assert.ok(css.includes("@starting-style"));
  assert.ok(css.includes("@supports (animation-timeline: view())"));
  assert.ok(css.includes("prefers-reduced-motion: reduce"));
  assert.ok(css.includes("data-audaz-motion-blur"));
  assert.ok(!/helvetica/i.test(css));
});

test("7. Audaz × Bokeh Motion Blur calcula estela direccional anisotrópica, respeta tope lowPower de Bokeh y reduced-motion", () => {
  const horiz = computeBokehMotionBlur(1600, 0, { intensity: 1, maxBlurPx: 10 }, false);
  assert.equal(horiz.active, true);
  assert.ok(horiz.blurX > 4 && horiz.blurY === 0, `Horizontal esperado blurX>4 blurY=0, obtenido ${JSON.stringify(horiz)}`);
  assert.equal(horiz.angleDeg, 0);

  const vert = computeBokehMotionBlur(0, 1600, { intensity: 1, maxBlurPx: 10 }, false);
  assert.equal(vert.active, true);
  assert.ok(vert.blurY > 4 && vert.blurX === 0, "Vertical esperado blurY>4 blurX=0");
  assert.equal(vert.angleDeg, 90);

  const slow = computeBokehMotionBlur(40, 20, { thresholdPxPerSec: 120 }, false);
  assert.equal(slow.active, false);
  assert.equal(slow.magnitude, 0);

  const lowPow = computeBokehMotionBlur(3000, 0, { intensity: 1, maxBlurPx: 16, lowPower: true }, false);
  assert.ok(lowPow.bokehCapPx <= 6 && lowPow.blurX <= 6, "Debe respetar lowPowerRadiusCap=6px de Bokeh movimiento");

  const reduced = computeBokehMotionBlur(3000, 1500, { intensity: 1, maxBlurPx: 12 }, true);
  assert.equal(reduced.active, false);
  assert.equal(reduced.bokehCapPx, 0);
  assert.equal(reduced.magnitude, 0);

  // Aplicación DOM (fallback CSS en Node sin document) y limpieza al reposo
  const el = createMockElement();
  const ctrl = createBokehMotionBlur(el as unknown as HTMLElement, { intensity: 1, maxBlurPx: 10, renderMode: "css" });
  ctrl.setVelocity(1800, 0, false);
  assert.equal(el.dataset.audazMotionBlur, "active");
  assert.ok(String(el._styles.get("filter")).startsWith("blur("));
  ctrl.setVelocity(0, 0, false);
  assert.equal(el.dataset.audazMotionBlur, undefined);
  assert.equal(el._styles.get("filter"), "");
  ctrl.destroy();

  // Drag expone métricas de Motion Blur
  const dragEl = createMockElement();
  const drag = enableDrag(dragEl as unknown as HTMLElement, { axis: "x", snapToOrigin: true });
  assert.equal(drag.getMotionBlurMetrics().active, false);
  drag.destroy();
});

console.log("=== Audaz Engine — Pruebas del Motor de Animaciones (Reemplazo de Framer Motion) ===\n");
for (const t of tasks) {
  try {
    await t.fn();
    passed += 1;
    console.log(`  [PASS] ${t.name}`);
  } catch (err) {
    console.error(`  [FAIL] ${t.name}`);
    console.error(err);
    process.exitCode = 1;
  }
}
console.log(`\nResumen engines/audaz: ${passed}/${tasks.length} pruebas aprobadas.`);
if (process.exitCode && process.exitCode !== 0) process.exit(process.exitCode);
