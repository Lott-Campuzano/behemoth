#!/usr/bin/env node
/**
 * Runner reutilizable de los 13 Dominios de Calidad y Seguridad
 * alineado con ISO/IEC 25010 e ISO/IEC 27001 (`fq-qa`).
 *
 * Uso:
 *   fq-qa --target /ruta/del/repo [--json reporte-qa.json]
 *
 * Si el repositorio objetivo cuenta con `scripts/qa-suite.mjs`, ejecuta además
 * la suite específica del proyecto y consolida el dictamen de los 13 dominios
 * más el escaneo anti-malware/supply-chain (`scan-malware.mjs`).
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { scanProjectSupplyChain } from "./scan-malware.mjs";

const args = process.argv.slice(2);
const targetIdx = args.indexOf("--target");
const jsonIdx = args.indexOf("--json");
const targetDir = path.resolve(targetIdx !== -1 && args[targetIdx + 1] ? args[targetIdx + 1] : process.cwd());
const jsonOut = jsonIdx !== -1 && args[jsonIdx + 1] ? path.resolve(args[jsonIdx + 1]) : null;

const report = {
  standard: ["ISO/IEC 25010:2023", "ISO/IEC 27001:2022"],
  target: targetDir,
  executedAt: new Date().toISOString(),
  checks: [],
  passed: true,
};

function record(name, ok, detail) {
  report.checks.push({ name, status: ok ? "PASS" : "FAIL", detail });
  if (!ok) report.passed = false;
  console.log(`  [${ok ? "PASS" : "FAIL"}] ${name} — ${detail}`);
}

console.log(`=== FREQÜENCIA SECURITY & QA SUITE (ISO 25010 / 27001) ===\nObjetivo: ${targetDir}\n`);

// 1. Escaneo Anti-Malware y Supply Chain
const supplyFindings = scanProjectSupplyChain(targetDir);
record(
  "Anti-Malware, Doble Extensión y Supply-Chain",
  supplyFindings.length === 0,
  supplyFindings.length === 0 ? "Sin scripts/binarios sospechosos ni hooks peligrosos" : supplyFindings.join("; "),
);

// 2. Verificación de archivo de política de seguridad y cabeceras
const hasSecurityDoc = fs.existsSync(path.join(targetDir, "SECURITY.md"));
record("Política de seguridad (SECURITY.md)", hasSecurityDoc, hasSecurityDoc ? "Presente" : "Falta SECURITY.md");

// 3. Verificación de configuración CodeRabbit
const hasCodeRabbit = fs.existsSync(path.join(targetDir, ".coderabbit.yaml"));
record("Revisión automatizada (.coderabbit.yaml)", hasCodeRabbit, hasCodeRabbit ? "Configurado" : "Recomendado copiar templates/.coderabbit.yaml");

// 4. Ejecución de los 13 dominios específicos del proyecto si existe scripts/qa-suite.mjs
const projectQa = path.join(targetDir, "scripts", "qa-suite.mjs");
if (fs.existsSync(projectQa)) {
  try {
    execFileSync("node", [projectQa], { cwd: targetDir, stdio: "inherit" });
    record("Suite de 13 dominios ISO del proyecto", true, "13/13 dominios aprobados");
  } catch {
    record("Suite de 13 dominios ISO del proyecto", false, "Al menos un dominio falló; bloqueado pase a producción");
  }
} else {
  record("Suite específica scripts/qa-suite.mjs", true, "No aplica (modo genérico)");
}

// 5. Pruebas unitarias si existen
const unitTests = path.join(targetDir, "scripts", "unit-tests.mjs");
if (fs.existsSync(unitTests)) {
  try {
    execFileSync("node", [unitTests], { cwd: targetDir, stdio: "inherit" });
    record("Pruebas unitarias de seguridad y negocio", true, "100% aprobadas");
  } catch {
    record("Pruebas unitarias de seguridad y negocio", false, "Fallo en pruebas unitarias");
  }
}

if (jsonOut) {
  fs.writeFileSync(jsonOut, JSON.stringify(report, null, 2), "utf8");
  console.log(`\nReporte JSON guardado en: ${jsonOut}`);
}

console.log(`\nDICTAMEN FINAL: ${report.passed ? "APROBADO (apto para promover desde test)" : "BLOQUEADO EN RAMA test"}`);
process.exit(report.passed ? 0 : 1);
