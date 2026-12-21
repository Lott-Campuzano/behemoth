#!/usr/bin/env node
/**
 * Runner reutilizable de los 13 Dominios de Calidad y Seguridad
 * alineado con ISO/IEC 25010 e ISO/IEC 27001 (`behemoth-qa` / `fq-qa`).
 *
 * Uso:
 *   behemoth-qa --target /ruta/del/repo [--json reporte-qa.json]
 *
 * Si el repositorio objetivo cuenta con `scripts/qa-suite.mjs` y/o
 * `scripts/unit-tests.mjs`, ejecuta además esas suites y consolida el dictamen
 * de los 13 dominios más el escaneo anti-malware/supply-chain (`scan-malware.mjs`).
 *
 * Cada suite hija se ejecuta con `spawnSync` capturando salida, código de salida
 * y duración: si falla, el reporte JSON conserva el motivo real (antes se perdía
 * por completo y solo quedaba un FAIL genérico).
 */
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { scanProjectSupplyChain } from "./scan-malware.mjs";

const args = process.argv.slice(2);
const targetIdx = args.indexOf("--target");
const jsonIdx = args.indexOf("--json");
const targetDir = path.resolve(targetIdx !== -1 && args[targetIdx + 1] ? args[targetIdx + 1] : process.cwd());
const jsonOut = jsonIdx !== -1 && args[jsonIdx + 1] ? path.resolve(args[jsonIdx + 1]) : null;
const OUTPUT_TAIL_LIMIT = 4000;

const report = {
  standard: ["ISO/IEC 25010:2023", "ISO/IEC 27001:2022"],
  target: targetDir,
  executedAt: new Date().toISOString(),
  checks: [],
  summary: { total: 0, passed: 0, failed: 0 },
  passed: true,
};

function record(name, ok, detail, extra = {}) {
  report.checks.push({ name, status: ok ? "PASS" : "FAIL", detail, ...extra });
  if (!ok) report.passed = false;
  console.log(`  [${ok ? "PASS" : "FAIL"}] ${name} — ${detail}`);
}

/**
 * Ejecuta un script Node del proyecto objetivo capturando stdout/stderr, código
 * de salida y duración. Reenvía la salida a consola y guarda el final en el JSON.
 */
function runNodeSuite(scriptPath) {
  const startedAt = performance.now();
  const result = spawnSync(process.execPath, [scriptPath], {
    cwd: targetDir,
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
    timeout: 15 * 60 * 1000,
  });
  const durationMs = Math.round(performance.now() - startedAt);
  const stdout = result.stdout ?? "";
  const stderr = result.stderr ?? "";
  if (stdout) process.stdout.write(stdout.endsWith("\n") ? stdout : `${stdout}\n`);
  if (stderr) process.stderr.write(stderr.endsWith("\n") ? stderr : `${stderr}\n`);
  const exitCode = result.status;
  const signal = result.signal ?? null;
  const error = result.error ? result.error.message : null;
  const combined = `${stdout}\n${stderr}`.trim();
  const outputTail =
    combined.length > OUTPUT_TAIL_LIMIT ? combined.slice(-OUTPUT_TAIL_LIMIT) : combined;
  return {
    ok: exitCode === 0 && !error,
    exitCode,
    signal,
    durationMs,
    error,
    outputTail,
  };
}

function failureDetail(prefix, run) {
  const reason = run.error
    ? `error de ejecución: ${run.error}`
    : run.signal
      ? `terminado por señal ${run.signal}`
      : `exit code ${run.exitCode}`;
  return `${prefix} (${reason}, ${run.durationMs} ms)`;
}

console.log(`=== BEHEMOTH — SEGURIDAD Y QA (ISO/IEC 25010 / ISO/IEC 27001) ===\nObjetivo: ${targetDir}\n`);

// 1. Escaneo Anti-Malware y Supply Chain
const supplyFindings = scanProjectSupplyChain(targetDir);
record(
  "Anti-Malware, Doble Extensión y Supply-Chain",
  supplyFindings.length === 0,
  supplyFindings.length === 0
    ? "Sin scripts/binarios sospechosos ni hooks peligrosos"
    : supplyFindings.join("; "),
  { findings: supplyFindings },
);

// 2. Verificación de archivo de política de seguridad y cabeceras
const hasSecurityDoc = fs.existsSync(path.join(targetDir, "SECURITY.md"));
record("Política de seguridad (SECURITY.md)", hasSecurityDoc, hasSecurityDoc ? "Presente" : "Falta SECURITY.md");

// 3. Verificación de configuración CodeRabbit
const hasCodeRabbit = fs.existsSync(path.join(targetDir, ".coderabbit.yaml"));
record(
  "Revisión automatizada (.coderabbit.yaml)",
  hasCodeRabbit,
  hasCodeRabbit ? "Configurado" : "Recomendado copiar templates/.coderabbit.yaml",
);

// 4. Ejecución de los 13 dominios específicos del proyecto si existe scripts/qa-suite.mjs
const projectQa = path.join(targetDir, "scripts", "qa-suite.mjs");
if (fs.existsSync(projectQa)) {
  const run = runNodeSuite(projectQa);
  record(
    "Suite de 13 dominios ISO del proyecto",
    run.ok,
    run.ok
      ? `13/13 dominios aprobados (${run.durationMs} ms)`
      : failureDetail("Al menos un dominio falló; bloqueado pase a producción", run),
    { exitCode: run.exitCode, signal: run.signal, durationMs: run.durationMs, outputTail: run.outputTail },
  );
} else {
  record("Suite específica scripts/qa-suite.mjs", true, "No aplica (modo genérico)");
}

// 5. Pruebas unitarias si existen
const unitTests = path.join(targetDir, "scripts", "unit-tests.mjs");
if (fs.existsSync(unitTests)) {
  const run = runNodeSuite(unitTests);
  record(
    "Pruebas unitarias de seguridad y negocio",
    run.ok,
    run.ok ? `100% aprobadas (${run.durationMs} ms)` : failureDetail("Fallo en pruebas unitarias", run),
    { exitCode: run.exitCode, signal: run.signal, durationMs: run.durationMs, outputTail: run.outputTail },
  );
}

report.summary.total = report.checks.length;
report.summary.passed = report.checks.filter((check) => check.status === "PASS").length;
report.summary.failed = report.summary.total - report.summary.passed;

if (jsonOut) {
  fs.mkdirSync(path.dirname(jsonOut), { recursive: true });
  fs.writeFileSync(jsonOut, JSON.stringify(report, null, 2), "utf8");
  console.log(`\nReporte JSON guardado en: ${jsonOut}`);
}

console.log(
  `\nResumen: ${report.summary.passed}/${report.summary.total} comprobaciones aprobadas.\nDICTAMEN FINAL: ${
    report.passed ? "APROBADO (apto para promover desde test)" : "BLOQUEADO EN RAMA test"
  }`,
);
process.exit(report.passed ? 0 : 1);
