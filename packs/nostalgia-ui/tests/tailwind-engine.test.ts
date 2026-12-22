import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  compileClasses,
  compileProjectCss,
  compileUtility,
  DEFAULT_TAILWIND_THEME,
  expandApplyDirectives,
  extractCandidates,
  nostalgiaTailwindPostcss,
  processCssDirectives,
  readPreflightCss,
  renderRule,
  TAILWIND_CREDITS,
} from "../engines/tailwind/node.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");

let passed = 0;
async function test(name, fn) {
  try {
    await fn();
    passed += 1;
    console.log(`  [PASS] ${name}`);
  } catch (err) {
    console.error(`  [FAIL] ${name}`);
    console.error(err);
    process.exitCode = 1;
  }
}

console.log("=== Nostalgia Tailwind Engine — Suite de Validación (Réplica sin dependencia externa) ===\n");

await test("1. Créditos y atribución MIT obligatoria a Tailwind CSS en código, manifiesto, auditoría y READMEs", () => {
  assert.equal(TAILWIND_CREDITS.engine, "Nostalgia Tailwind Engine");
  assert.equal(TAILWIND_CREDITS.license, "MIT");
  assert.equal(TAILWIND_CREDITS.basedOn.name, "Tailwind CSS");
  assert.ok(TAILWIND_CREDITS.basedOn.author.includes("Tailwind Labs Inc."));
  assert.equal(TAILWIND_CREDITS.basedOn.repository, "https://github.com/tailwindlabs/tailwindcss");
  assert.equal(TAILWIND_CREDITS.basedOn.license, "MIT");

  const manifest = JSON.parse(fs.readFileSync(path.join(ROOT, "forks/manifest.json"), "utf8"));
  const twEntry = manifest.entries.find((e) => e.id === "tailwindcss");
  assert.ok(twEntry, "forks/manifest.json debe registrar tailwindcss");
  assert.equal(twEntry.license, "MIT");
  assert.ok(twEntry.integratedInto.includes("engines/tailwind/compiler.ts"));
  assert.ok(twEntry.integratedInto.includes("packages/nostalgia-css/src/tailwind/index.js"));

  const auditMd = fs.readFileSync(path.join(ROOT, "docs/forks-audit.md"), "utf8");
  assert.ok(auditMd.includes("Nostalgia Tailwind Engine") && auditMd.includes("Tailwind Labs Inc."));

  for (const rel of ["README.md", "packages/react-nostalgia/README.md", "packages/nostalgia-css/README.md"]) {
    const md = fs.readFileSync(path.join(ROOT, rel), "utf8");
    assert.ok(md.includes("Tailwind CSS"), `${rel} debe acreditar a Tailwind CSS`);
    assert.ok(md.includes("Tailwind Labs"), `${rel} debe mencionar a Tailwind Labs Inc.`);
    assert.ok(md.includes("MIT"), `${rel} debe declarar la licencia MIT`);
  }
});

await test("2. Cero dependencias o imports externos de `tailwindcss` en nostalgia-ui", () => {
  const pkgPaths = [
    path.join(ROOT, "package.json"),
    path.join(ROOT, "packages/react-nostalgia/package.json"),
    path.join(ROOT, "packages/nostalgia-css/package.json"),
  ];
  for (const p of pkgPaths) {
    const pkg = JSON.parse(fs.readFileSync(p, "utf8"));
    for (const sec of ["dependencies", "devDependencies", "peerDependencies"]) {
      assert.equal(pkg[sec]?.tailwindcss, undefined, `${p} no debe depender de tailwindcss en ${sec}`);
    }
    assert.ok(!String(pkg.version).startsWith("3."), `${p} no debe heredar versión de La Freqüencia`);
  }

  const presetSrc = fs.readFileSync(path.join(ROOT, "tailwind.preset.ts"), "utf8");
  assert.ok(!/from\s+["']tailwindcss["']/.test(presetSrc), "tailwind.preset.ts no debe importar tailwindcss");
});

await test("3. Preflight cumple estándar Tailwind y cero Helvetica", () => {
  const preflight = readPreflightCss();
  assert.ok(preflight.includes("box-sizing: border-box"));
  assert.ok(preflight.includes("--font-sans"));
  assert.ok(preflight.includes("--font-mono"));
  assert.ok(!/helvetica/i.test(preflight), "Cero Helvetica en preflight.css");
});

await test("4. Escalas completas + tokens semánticos Nostalgia RGB + valores arbitrarios y opacidad", () => {
  assert.ok("slate" in DEFAULT_TAILWIND_THEME.colors);
  assert.ok("emerald" in DEFAULT_TAILWIND_THEME.colors);
  assert.equal(DEFAULT_TAILWIND_THEME.colors.signal, "rgb(var(--signal-rgb) / <alpha-value>)");
  assert.equal(DEFAULT_TAILWIND_THEME.borderRadius.ui, "var(--ui-radius, 12px)");

  const samples = [
    ["bg-surface/95", "background-color", "rgb(var(--surface-rgb) / 0.95)"],
    ["bg-black/50", "background-color", "rgb(0 0 0 / 0.5)"],
    ["text-[clamp(1.75rem,3.6vw,2.85rem)]", "font-size", "clamp(1.75rem,3.6vw,2.85rem)"],
    ["text-[var(--error)]", "color", "var(--error)"],
    ["min-h-[44px]", "min-height", "44px"],
    ["aspect-[3/4]", "aspect-ratio", "3/4"],
    ["-z-10", "z-index", "-10"],
    ["-bottom-[11px]", "bottom", "-11px"],
    ["rounded-ui-media", "border-radius", "var(--ui-radius-media, 10px)"],
    ["from-signal", "--tw-gradient-from", "rgb(var(--signal-rgb) / 1)"],
    ["translate-x-4", "--tw-translate-x", "1rem"],
    ["hover:scale-105", "--tw-scale-x", "1.05"],
  ];

  for (const [token, prop, expected] of samples) {
    const rule = compileUtility(token);
    assert.ok(rule, `Debe compilar ${token}`);
    assert.equal(rule.declarations[prop], expected, `Valor inesperado para ${token} -> ${prop}`);
  }
});

await test("5. Variantes responsivas ordenadas, dark:, group-hover:, focus-visible: y @keyframes automáticos", () => {
  const css = compileClasses([
    "lg:grid-cols-3",
    "sm:grid-cols-2",
    "grid-cols-1",
    "dark:bg-surface-2",
    "group-hover:text-signal",
    "focus-visible:outline-none",
    "animate-pulse-live",
  ]);

  const idxBase = css.indexOf(".grid-cols-1");
  const idxSm = css.indexOf("@media (min-width: 640px)");
  const idxLg = css.indexOf("@media (min-width: 1024px)");
  assert.ok(idxBase !== -1 && idxSm !== -1 && idxLg !== -1);
  assert.ok(idxBase < idxSm && idxSm < idxLg, "Orden responsivo ascendente obligatorio");
  assert.ok(css.includes("@keyframes pulseLive"));
  assert.ok(css.includes('[data-mode="dark"] .dark\\:bg-surface-2'));
  assert.ok(css.includes(".group:hover .group-hover\\:text-signal"));
});

await test("6. Expansión de `@apply` (incluidos selectores separados por coma, comentarios y variantes) + hoisting de `@layer`", () => {
  const sampleCss = `
@tailwind base;
@tailwind components;
@tailwind utilities;

@layer components {
  /* Boton principal, táctil */
  .fq-tactile-btn,
  .btn {
    @apply inline-flex min-h-9 items-center px-3.5 text-sm disabled:cursor-not-allowed disabled:opacity-45;
  }
  .shell {
    @apply mx-auto max-w-4xl px-4 sm:px-6;
  }
}
`;
  const expanded = expandApplyDirectives(sampleCss);
  assert.ok(!expanded.includes("@apply"), "No debe quedar ningún @apply sin expandir");
  assert.ok(expanded.includes(".fq-tactile-btn:disabled, .btn:disabled"), "Cada selector de la lista debe recibir :disabled");
  assert.ok(expanded.includes("@media (min-width: 640px) { .shell { padding-left: 1.5rem; padding-right: 1.5rem; } }"));

  const full = processCssDirectives(sampleCss, ["flex", "bg-signal/15"], {}, readPreflightCss());
  assert.ok(!full.includes("@tailwind"), "No deben quedar directivas @tailwind sin expandir");
  assert.ok(full.includes("box-sizing: border-box"), "Debe incluir Preflight en @tailwind base");
  assert.ok(full.includes(".fq-tactile-btn,\n  .btn") || full.includes(".fq-tactile-btn,"));
  assert.ok(full.includes(".bg-signal\\/15"));
  // Verificar que los bloques @layer components/utilities se hicieron hoist antes de las utilidades
  assert.ok(full.indexOf(".shell") < full.indexOf(".bg-signal\\/15"), "components debe ir antes que utilities");
});

await test("7. Plugin PostCSS 8 (`nostalgiaTailwindPostcss`) expande `@apply` y `@tailwind` sobre el AST", () => {
  const plugin = nostalgiaTailwindPostcss({
    content: [],
    extraCandidates: ["flex", "bg-signal/20", "sm:px-6"],
  });
  assert.equal(plugin.postcssPlugin, "nostalgia-tailwind");
  assert.equal(nostalgiaTailwindPostcss.postcss, true);

  const insertedDecls = [];
  const insertedAfterParent = [];
  const replacedDirectives = [];

  const mockParentRule = {
    type: "rule",
    selector: ".btn-test",
    after: (nodes) => insertedAfterParent.push(...nodes),
  };

  const applyAtRule = {
    name: "apply",
    params: "inline-flex px-4 disabled:opacity-50",
    parent: mockParentRule,
    before: (node) => insertedDecls.push(node),
    remove: () => {},
  };

  const tailwindDirectives = ["base", "components", "utilities"].map((param) => ({
    name: "tailwind",
    params: param,
    before: (nodes) => replacedDirectives.push({ param, count: nodes.length }),
    remove: () => {},
  }));

  const mockRoot = {
    walkAtRules: (filter, cb) => {
      if (filter === "apply") cb(applyAtRule);
      else if (filter instanceof RegExp) tailwindDirectives.forEach(cb);
    },
  };

  const mockHelpers = {
    postcss: {
      decl: (d) => d,
      parse: (css) => ({ nodes: [{ raw: css }] }),
    },
    result: { messages: [] },
  };

  plugin.Once(mockRoot, mockHelpers);
  assert.ok(insertedDecls.some((d) => d.prop === "display" && d.value === "inline-flex"));
  assert.ok(insertedAfterParent.some((n) => n.raw.includes(".btn-test:disabled")));
  assert.ok(replacedDirectives.some((r) => r.param === "base" && r.count > 0));
  assert.ok(replacedDirectives.some((r) => r.param === "utilities" && r.count > 0));
});

await test("8. Compilación de proyecto completo (`compileProjectCss`) y cobertura sobre la-frequencia si está disponible", () => {
  const res = compileProjectCss({
    inputCss: "@nostalgia base;\n@nostalgia utilities;\n",
    content: ["./packages/nostalgia-css/docs/index.html"],
    cwd: ROOT,
  });
  assert.ok(res.filesScanned >= 1);
  assert.ok(res.css.includes(".grid-cols-1"));
  assert.ok(res.css.includes(".rounded-ui"));
  assert.ok(res.css.includes(".bg-signal\\/10"));

  // Si el repo hermano `frequencia` está montado, validar que compile globals.css sin @apply ni @tailwind residual
  const freqRoot = path.resolve(ROOT, "../frequencia");
  const freqGlobals = path.join(freqRoot, "src/app/globals.css");
  if (fs.existsSync(freqGlobals)) {
    const compiledFreq = compileProjectCss({
      inputCss: fs.readFileSync(freqGlobals, "utf8"),
      content: ["./src/**/*.{ts,tsx}"],
      cwd: freqRoot,
    });
    assert.ok(compiledFreq.filesScanned >= 20);
    assert.ok(!compiledFreq.css.includes("@tailwind "), "globals.css compilado no debe retener @tailwind");
    assert.ok(!compiledFreq.css.includes("@apply "), "globals.css compilado no debe retener @apply");
    assert.ok(compiledFreq.css.includes(".fq-tactile-btn:disabled, .btn:disabled"));
    assert.ok(compiledFreq.css.includes(".bg-surface\\/95"));
    assert.ok(compiledFreq.css.includes("box-sizing: border-box"));
  }
});

console.log(`\nResumen Nostalgia Tailwind Engine: ${passed} pruebas aprobadas.`);
if (process.exitCode && process.exitCode !== 0) process.exit(process.exitCode);
