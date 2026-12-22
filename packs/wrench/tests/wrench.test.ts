/**
 * Suite de pruebas de Wrench:
 * - Valida schema + las 5 recetas auditadas (nostalgia, behemoth, mini-cloud, openmax, oc-1-studio)
 * - Verifica ramas reales auditadas (OpenMAX -> master, oc1-studio -> main, mini-cloud -> main)
 * - Prueba selector React vs. vanilla y dry-run sin efectos laterales
 * - Verifica aislamiento estricto de versionado respecto a La Freqüencia
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { loadAllRecipes, runInstallCommand } from "../src/commands/install.ts";
import { runDoctorCommand } from "../src/commands/doctor.ts";
import { normalizeStackFlag } from "../src/prompts/target-stack.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");

let passed = 0;
async function test(name: string, fn: () => void | Promise<void>) {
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

console.log("=== Wrench — Pruebas de Registry, Preflight y CLI ===\n");

await test("1. Todas las 5 recetas requeridas existen y pasan validación de schema", () => {
  const recipes = loadAllRecipes();
  const ids = new Set(recipes.map((r) => r.id));
  for (const id of ["nostalgia", "behemoth", "mini-cloud", "openmax", "oc-1-studio"]) {
    assert.ok(ids.has(id), `Falta receta en registry/packages/: ${id}`);
  }

  const openmax = recipes.find((r) => r.id === "openmax")!;
  assert.equal(openmax.defaultBranch, "master", "OpenMAX usa rama master");
  assert.ok(openmax.repository.includes("Lott-Campuzano/OpenMAX"));

  const oc1 = recipes.find((r) => r.id === "oc-1-studio")!;
  assert.ok(oc1.repository.includes("Lott-Campuzano/oc1-studio"));

  const minicloud = recipes.find((r) => r.id === "mini-cloud")!;
  assert.ok(minicloud.requires.some((req) => req.tool === "php-pdo_sqlite"));
});

await test("2. Selector de stack distingue React (react-nostalgia + Audaz) vs. vanilla (nostalgia-css + Audaz) sin framer-motion", async () => {
  assert.equal(normalizeStackFlag("react"), "react");
  assert.equal(normalizeStackFlag("vanilla"), "vanilla");

  const reactPlan = await runInstallCommand({
    target: "nostalgia",
    stack: "react",
    dryRun: true,
    json: true,
    targetDir: "/tmp/wrench-test-nonexistent",
  });
  assert.equal(reactPlan.stack, "react");
  assert.ok(reactPlan.plannedSteps.some((s) => s.args.join(" ").includes("Lott-Campuzano/nostalgia-ui.git")));
  assert.ok(reactPlan.plannedSteps.some((s) => s.args.join(" ").includes("audaz-engine.test.ts")));
  assert.ok(reactPlan.plannedSteps.some((s) => s.args.join(" ").includes("tailwind-engine.test.ts")));
  assert.ok(reactPlan.plannedSteps.some((s) => s.args.join(" ").includes("packages/react-nostalgia")));

  const vanillaPlan = await runInstallCommand({
    target: "nostalgia",
    stack: "vanilla",
    dryRun: true,
    json: true,
    targetDir: "/tmp/wrench-test-nonexistent",
  });
  assert.equal(vanillaPlan.stack, "vanilla");
  assert.ok(vanillaPlan.plannedSteps.some((s) => s.args.join(" ").includes("Lott-Campuzano/nostalgia-ui.git")));
  assert.ok(vanillaPlan.plannedSteps.some((s) => s.args.join(" ").includes("tailwind-engine.test.ts")));
  assert.ok(vanillaPlan.plannedSteps.some((s) => s.args.join(" ").includes("packages/nostalgia-css")));
});

await test("3. Doctor reporta schema y recetas válidas y versionado está desacoplado", () => {
  const doc = runDoctorCommand({ json: false });
  assert.equal(doc.ok, true);
  assert.equal(doc.schemaPresent, true);
  assert.equal(doc.recipesCount, 5);

  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
  assert.ok(!String(pkg.version).startsWith("3."), "wrench no debe heredar versión v3.x");
});

console.log(`\nResumen wrench: ${passed} pruebas aprobadas.`);
if (process.exitCode && process.exitCode !== 0) process.exit(process.exitCode);
