import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  animate,
  attachGestures,
  AWWWARDS_EASE,
  BOUNCY_SPRING,
  buildTransformString,
  createAnimationControls,
  cubicBezier,
  EASINGS,
  enableDrag,
  flipLayout,
  getMotionConfig,
  isReducedMotion,
  motion,
  motionTemplate,
  motionValue,
  normalizeStyleProps,
  presenceEnter,
  presenceExit,
  sequence,
  setMotionConfig,
  sharedLayoutTransition,
  solveSpring,
  SPRING_PRESETS,
  springToCssLinear,
  springValue,
  stagger,
  TACTILE_SPRING,
  transformValue,
  velocityValue,
} from "../src/motion/index.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");

let passed = 0;
const tasks = [];

function test(name, fn) {
  tasks.push({ name, fn });
}

function createFakeElement(initialRect = { left: 0, top: 0, width: 100, height: 40 }) {
  const listeners = new Map();
  const styles = new Map();
  const animations = [];
  let rect = { ...initialRect };
  let parentNode = null;
  let removed = false;

  const el = {
    dataset: {},
    disabled: false,
    classList: { add() {}, remove() {} },
    style: new Proxy(
      {
        setProperty: (k, v) => styles.set(k, String(v)),
        removeProperty: (k) => styles.delete(k),
        getPropertyValue: (k) => styles.get(k) ?? "",
      },
      {
        set(target, prop, value) {
          styles.set(String(prop), String(value));
          target[prop] = String(value);
          return true;
        },
        get(target, prop) {
          if (prop in target) return target[prop];
          return styles.get(String(prop)) ?? "";
        },
      },
    ),
    getAttribute: () => null,
    setAttribute() {},
    addEventListener(type, fn) {
      if (!listeners.has(type)) listeners.set(type, new Set());
      listeners.get(type).add(fn);
    },
    removeEventListener(type, fn) {
      listeners.get(type)?.delete(fn);
    },
    dispatch(type, event = {}) {
      for (const fn of listeners.get(type) ?? []) fn(event);
    },
    getBoundingClientRect: () => ({ ...rect }),
    setRect(next) {
      rect = { ...rect, ...next };
    },
    animate(frames, opts) {
      const record = { frames, opts, cancelled: false };
      animations.push(record);
      return {
        finished: Promise.resolve(),
        cancel() {
          record.cancelled = true;
        },
      };
    },
    get parentNode() {
      return parentNode;
    },
    set parentNode(p) {
      parentNode = p;
    },
    remove() {
      removed = true;
      parentNode = null;
    },
    _styles: styles,
    _animations: animations,
    _isRemoved: () => removed,
  };
  return el;
}

test("1. Oscilador armónico solveSpring converge a 1.0 y reproduce sobreimpulso físico", () => {
  for (const [name, preset] of Object.entries(SPRING_PRESETS)) {
    const solved = solveSpring(preset);
    assert.ok(solved.durationMs >= 120 && solved.durationMs <= 4000, `${name} duración razonable`);
    assert.equal(solved.at(0), 0);
    assert.equal(solved.at(1), 1);
  }
  const bouncy = solveSpring(BOUNCY_SPRING);
  const maxBouncy = Math.max(...bouncy.samples);
  assert.ok(maxBouncy > 1.15, `BOUNCY_SPRING debe tener overshoot > 1.15, obtenido ${maxBouncy}`);

  const tactile = solveSpring(TACTILE_SPRING);
  const maxTactile = Math.max(...tactile.samples);
  assert.ok(maxTactile > 1.02 && maxTactile < 1.1, `TACTILE_SPRING overshoot calibrado, obtenido ${maxTactile}`);
});

test("2. springToCssLinear compila resortes a sintaxis CSS linear(...) válida", () => {
  const out = springToCssLinear(TACTILE_SPRING, 24);
  assert.ok(out.easing.startsWith("linear(0.0000, "));
  assert.ok(out.easing.endsWith("1.0000)"));
  assert.ok(out.durationMs > 200);
});

test("3. Curvas cubicBezier y EASINGS respetan extremos y monotonía editorial", () => {
  const ease = cubicBezier(...AWWWARDS_EASE);
  assert.equal(ease(0), 0);
  assert.equal(ease(1), 1);
  assert.ok(ease(0.25) > 0.25 && ease(0.5) > ease(0.25) && ease(0.75) > ease(0.5));
  assert.equal(EASINGS.linear(0.42), 0.42);
});

test("4. Valores reactivos: motionValue, springValue, transformValue, velocityValue y motionTemplate", () => {
  const x = motionValue(0);
  const seen = [];
  const unsub = x.on("change", (v) => seen.push(v));
  const opacity = transformValue(x, [0, 100], [0, 1], { clamp: true });
  const mapped = transformValue(x, (v) => v * 2);
  const vel = velocityValue(x);
  const tpl = motionTemplate`translateX(${x}px)`;
  const sp = springValue(x, TACTILE_SPRING);

  x.set(50);
  assert.equal(x.get(), 50);
  assert.equal(opacity.get(), 0.5);
  assert.equal(mapped.get(), 100);
  assert.equal(tpl.get(), "translateX(50px)");
  assert.equal(sp.get(), 50); // En Node sin rAF salta limpiamente al objetivo
  assert.ok(vel.get() > 0);

  x.set(200);
  assert.equal(opacity.get(), 1); // clamp=true

  assert.deepEqual(seen, [50, 200]);
  unsub();
  opacity.destroy();
  mapped.destroy();
  vel.destroy();
  tpl.destroy();
  sp.destroy();
  x.destroy();
});

test("5. stagger() soporta first/last/center y normalizeStyleProps() genera transforms con unidades", () => {
  const sFirst = stagger(0.05, { startDelay: 0.1, from: "first" });
  assert.equal(Number(sFirst(0, 4).toFixed(2)), 0.1);
  assert.equal(Number(sFirst(3, 4).toFixed(2)), 0.25);

  const sLast = stagger(0.1, { from: "last" });
  assert.equal(Number(sLast(3, 4).toFixed(2)), 0);
  assert.equal(Number(sLast(0, 4).toFixed(2)), 0.3);

  const sCenter = stagger(0.1, { from: "center" });
  assert.equal(Number(sCenter(1, 3).toFixed(2)), 0);
  assert.equal(Number(sCenter(0, 3).toFixed(2)), 0.1);

  const css = normalizeStyleProps({ x: 12, y: -8, scale: 1.05, rotate: 4, opacity: 0.9 });
  assert.equal(css.opacity, 0.9);
  assert.equal(css.transform, "translate3d(12px, -8px, 0px) scale(1.05) rotate(4deg)");
  assert.equal(buildTransformString({ skewX: 5 }), "skewX(5deg)");
});

test("6. animate() numérico/DOM, sequence(), MotionConfig reducedMotion y createAnimationControls", async () => {
  setMotionConfig({ reducedMotion: "always" });
  assert.equal(isReducedMotion(), true);
  assert.equal(getMotionConfig().reducedMotion, "always");

  const values = [];
  let completed = false;
  const numCtrl = animate(0, 100, {
    onUpdate: (v) => values.push(v),
    onComplete: () => {
      completed = true;
    },
  });
  await numCtrl.finished;
  assert.deepEqual(values, [100]);
  assert.equal(completed, true);

  // Secuencia y controles en modo normal
  setMotionConfig({ reducedMotion: "never" });
  const el = createFakeElement();
  await sequence([
    [el, { opacity: 1, y: 0 }, TACTILE_SPRING],
    [el, { scale: 1.05 }, { duration: 0.2 }],
  ]);
  assert.equal(el._animations.length, 2);
  assert.ok(el._animations[0].opts.easing.startsWith("linear("));

  const controls = createAnimationControls();
  controls.mount(el);
  controls.set({ opacity: 0.5 });
  assert.equal(el._styles.get("opacity"), "0.5");
  await controls.start({ opacity: 1 }, TACTILE_SPRING);
  assert.equal(el._styles.get("opacity"), "1");
  setMotionConfig({ reducedMotion: "user" });
});

test("7. attachGestures(), motion() y enableDrag() respetan variants, hover/tap, disabled y constraints", () => {
  setMotionConfig({ reducedMotion: "never" });
  const btn = createFakeElement();
  const handle = motion(btn, {
    variants: {
      rest: { scale: 1, y: 0 },
      hover: { scale: 1.03, y: -2 },
      tap: { scale: 0.95, y: 1 },
    },
    initial: "rest",
    animate: "rest",
    whileHover: "hover",
    whileTap: "tap",
    transition: TACTILE_SPRING,
  });

  const beforeHover = btn._animations.length;
  btn.dispatch("pointerenter");
  assert.ok(btn._animations.length > beforeHover);
  const lastHoverFrames = btn._animations[btn._animations.length - 1].frames;
  assert.ok(lastHoverFrames[1].transform.includes("scale(1.03)"));

  btn.dispatch("pointerdown");
  const lastTapFrames = btn._animations[btn._animations.length - 1].frames;
  assert.ok(lastTapFrames[1].transform.includes("scale(0.95)"));

  btn.disabled = true;
  const countWhenDisabled = btn._animations.length;
  btn.dispatch("pointerdown");
  assert.equal(btn._animations.length, countWhenDisabled);
  handle.destroy();

  // Drag con restricciones elásticas y retorno al origen
  const chip = createFakeElement();
  const drag = enableDrag(chip, {
    axis: "x",
    constraints: { left: -50, right: 50 },
    elastic: 0.5,
    snapToOrigin: true,
  });
  chip.dispatch("pointerdown", { button: 0, pointerId: 1, clientX: 0, clientY: 0 });
  chip.dispatch("pointermove", { pointerId: 1, clientX: 70, clientY: 30 });
  assert.equal(drag.x.get(), 60); // 50 + (70-50)*0.5
  assert.equal(drag.y.get(), 0); // axis="x"
  chip.dispatch("pointerup", { pointerId: 1 });
  assert.equal(drag.x.get(), 0); // snapToOrigin=true
  drag.destroy();

  const gest = attachGestures(null);
  gest.destroy();
  setMotionConfig({ reducedMotion: "user" });
});

test("8. FLIP Layout (flipLayout y sharedLayoutTransition) calcula deltas e invierte transformaciones", async () => {
  setMotionConfig({ reducedMotion: "never" });
  const pill = createFakeElement({ left: 10, top: 20, width: 80, height: 32 });
  const result = flipLayout(
    [pill],
    () => {
      pill.setRect({ left: 130, top: 20, width: 100, height: 32 });
    },
    TACTILE_SPRING,
  );
  assert.equal(result.deltas.length, 1);
  assert.equal(result.deltas[0].dx, -120);
  assert.equal(result.deltas[0].sx, 0.8);
  assert.equal(result.deltas[0].moved, true);
  assert.equal(pill._animations.length, 1);
  assert.ok(pill._animations[0].frames[0].transform.includes("translate3d(-120.00px, 0.00px, 0)"));
  await result.finished;

  const fromEl = createFakeElement({ left: 0, top: 0, width: 50, height: 50 });
  const toEl = createFakeElement({ left: 100, top: 40, width: 100, height: 50 });
  const shared = sharedLayoutTransition(fromEl, toEl, TACTILE_SPRING);
  assert.equal(toEl._animations.length, 1);
  await shared.finished;
  setMotionConfig({ reducedMotion: "user" });
});

test("9. AnimatePresence vanilla (presenceEnter / presenceExit) gestiona ciclo de vida y desmontaje", async () => {
  setMotionConfig({ reducedMotion: "never" });
  const children = [];
  const parent = {
    appendChild(child) {
      child.parentNode = parent;
      children.push(child);
    },
  };
  const toast = createFakeElement();
  const enter = presenceEnter(parent, toast, {
    initial: { opacity: 0, y: 12 },
    animate: { opacity: 1, y: 0 },
  });
  assert.equal(children.length, 1);
  await enter.finished;
  assert.equal(toast.dataset.motionPresence, "entered");

  const exit = presenceExit(toast, { exit: { opacity: 0, y: -8 }, remove: true });
  await exit.finished;
  assert.equal(toast.dataset.motionPresence, "exited");
  assert.equal(toast._isRemoved(), true);
  setMotionConfig({ reducedMotion: "user" });
});

test("10. audaz.css, motion.css y src/audaz/*.js cumplen cero React/framer-motion, créditos, Motion Blur Bokeh, @starting-style, linear() y a11y", async () => {
  const {
    AUDAZ_CREDITS,
    audaz: audazFactory,
    computeBokehMotionBlur,
    initAudaz,
  } = await import("../src/audaz/index.js");
  assert.equal(AUDAZ_CREDITS.engine, "Audaz");
  assert.match(AUDAZ_CREDITS.basedOn.name, /Framer Motion/i);
  assert.equal(typeof audazFactory, "function");
  assert.equal(typeof initAudaz, "function");

  // Motion Blur direccional impulsado por Bokeh (modo movimiento)
  const mbX = computeBokehMotionBlur(1600, 0, { intensity: 1, maxBlurPx: 10 }, false);
  assert.ok(mbX.active && mbX.blurX > 4 && mbX.blurY === 0, "Estela puramente horizontal");
  const mbY = computeBokehMotionBlur(0, -1600, { intensity: 1, maxBlurPx: 10 }, false);
  assert.ok(mbY.active && mbY.blurY > 4 && mbY.blurX === 0, "Estela puramente vertical");
  const mbLow = computeBokehMotionBlur(2400, 0, { intensity: 1, maxBlurPx: 14, lowPower: true }, false);
  assert.ok(mbLow.bokehCapPx <= 6 && mbLow.blurX <= 6, "Respeta tope bajo consumo de Bokeh (6px)");
  const mbRed = computeBokehMotionBlur(2400, 0, { intensity: 1, maxBlurPx: 10 }, true);
  assert.equal(mbRed.active, false);
  assert.equal(mbRed.magnitude, 0);

  const cssPath = path.join(ROOT, "src/audaz/audaz.css");
  const css = fs.readFileSync(cssPath, "utf8");
  assert.ok(css.includes("@layer motion"), "audaz.css debe usar @layer motion");
  assert.ok(css.includes("--audaz-spring-tactile: linear("), "audaz.css debe precompilar resortes linear()");
  assert.ok(css.includes("--motion-spring-tactile:"), "audaz.css debe exponer alias --motion-spring-*");
  assert.ok(css.includes("@starting-style"), "audaz.css debe incluir @starting-style");
  assert.ok(css.includes("@supports (animation-timeline: view())"), "audaz.css debe soportar scroll-driven animations");
  assert.ok(css.includes("prefers-reduced-motion: reduce"), "audaz.css debe respetar prefers-reduced-motion");
  assert.ok(css.includes("data-audaz-motion-blur"), "audaz.css debe incluir hooks de Motion Blur");
  assert.ok(!/helvetica/i.test(css), "Cero tipografía prohibida en audaz.css");

  const motionAliasCss = fs.readFileSync(path.join(ROOT, "src/motion/motion.css"), "utf8");
  assert.ok(motionAliasCss.includes("../audaz/audaz.css"), "motion.css debe delegar a audaz.css");

  const jsFiles = ["spring.js", "motion-blur.js", "animate.js", "gestures.js", "choreography.js", "index.js"];
  for (const file of jsFiles) {
    const content = fs.readFileSync(path.join(ROOT, "src/audaz", file), "utf8");
    assert.ok(!/from\s+["']react["']/.test(content), `${file} no debe importar React`);
    assert.ok(!/from\s+["']framer-motion["']/.test(content), `${file} no debe importar framer-motion`);
  }
});

console.log("=== Nostalgia CSS Motion — Pruebas del Motor Vanilla (CSS + JS) ===\n");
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
console.log(`\nResumen nostalgia-css/motion: ${passed}/${tasks.length} pruebas aprobadas.`);
if (process.exitCode && process.exitCode !== 0) process.exit(process.exitCode);
