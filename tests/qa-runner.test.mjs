/**
 * Regresiones del runner QA (`bin/run-qa.mjs`) y del benchmark multimedia:
 *  - Cuando `scripts/qa-suite.mjs` o `scripts/unit-tests.mjs` fallan, el reporte
 *    conserva código de salida, duración y cola de salida (antes se descartaban).
 *  - El encabezado ya no arrastra el nombre antiguo "FREQÜÊNCIA".
 *  - `measureStartupMs` cierra su servidor local aunque `fetch` falle.
 */
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { measureStartupMs } from "../bin/run-media-benchmark.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const RUN_QA = path.resolve(__dirname, "..", "bin", "run-qa.mjs");

function makeFixture(files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "behemoth-qa-"));
  for (const [rel, content] of Object.entries(files)) {
    const full = path.join(dir, rel);
    fs.mkdirSync(path.dirname(full), { recursive: true });
    fs.writeFileSync(full, content);
  }
  return dir;
}

function runQa(targetDir, jsonPath) {
  const result = spawnSync(process.execPath, [RUN_QA, "--target", targetDir, "--json", jsonPath], {
    encoding: "utf8",
  });
  const report = fs.existsSync(jsonPath) ? JSON.parse(fs.readFileSync(jsonPath, "utf8")) : null;
  return { result, report };
}

test("run-qa: captura fallo real de qa-suite y unit-tests en el JSON", () => {
  const dir = makeFixture({
    "SECURITY.md": "# Seguridad\n",
    ".coderabbit.yaml": "language: es-ES\n",
    "scripts/qa-suite.mjs": "console.error('QA-FIXTURE-MARKER dominio roto'); process.exit(3);\n",
    "scripts/unit-tests.mjs": "console.log('UNIT-FIXTURE-MARKER todo bien'); process.exit(0);\n",
  });
  const jsonPath = path.join(os.tmpdir(), `behemoth-qa-report-${process.pid}-${Date.now()}.json`);
  try {
    const { result, report } = runQa(dir, jsonPath);
    assert.equal(result.status, 1, "El dictamen debe bloquear con exit code 1");
    assert.match(result.stdout, /BEHEMOTH — SEGURIDAD Y QA/);
    assert.doesNotMatch(result.stdout, /FREQÜ[ÊE]NCIA/i, "No debe quedar el encabezado antiguo");
    assert.match(result.stderr, /QA-FIXTURE-MARKER/);
    assert.match(result.stdout, /UNIT-FIXTURE-MARKER/);

    assert.ok(report, "Debe escribirse el JSON");
    assert.equal(report.passed, false);
    assert.deepEqual(report.summary, { total: 5, passed: 4, failed: 1 });

    const qaCheck = report.checks.find((check) => check.name.includes("13 dominios"));
    assert.equal(qaCheck.status, "FAIL");
    assert.equal(qaCheck.exitCode, 3);
    assert.equal(typeof qaCheck.durationMs, "number");
    assert.ok(qaCheck.durationMs >= 0);
    assert.match(qaCheck.outputTail, /QA-FIXTURE-MARKER/);
    assert.match(qaCheck.detail, /exit code 3/);

    const unitCheck = report.checks.find((check) => check.name.includes("Pruebas unitarias"));
    assert.equal(unitCheck.status, "PASS");
    assert.equal(unitCheck.exitCode, 0);
    assert.match(unitCheck.outputTail, /UNIT-FIXTURE-MARKER/);
    assert.equal(typeof unitCheck.durationMs, "number");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
    fs.rmSync(jsonPath, { force: true });
  }
});

test("run-qa: fixture completo en verde aprueba y escribe resumen", () => {
  const dir = makeFixture({
    "SECURITY.md": "# Seguridad\n",
    ".coderabbit.yaml": "language: es-ES\n",
    "scripts/qa-suite.mjs": "console.log('qa ok');\n",
    "scripts/unit-tests.mjs": "console.log('unit ok');\n",
  });
  const jsonPath = path.join(os.tmpdir(), `behemoth-qa-ok-${process.pid}-${Date.now()}.json`);
  try {
    const { result, report } = runQa(dir, jsonPath);
    assert.equal(result.status, 0, result.stderr);
    assert.equal(report.passed, true);
    assert.deepEqual(report.summary, { total: 5, passed: 5, failed: 0 });
    assert.ok(report.checks.every((check) => check.status === "PASS"));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
    fs.rmSync(jsonPath, { force: true });
  }
});

test("run-qa: sin scripts del proyecto funciona en modo genérico", () => {
  const dir = makeFixture({ "SECURITY.md": "# Seguridad\n", ".coderabbit.yaml": "language: es-ES\n" });
  const jsonPath = path.join(os.tmpdir(), `behemoth-qa-generic-${process.pid}-${Date.now()}.json`);
  try {
    const { result, report } = runQa(dir, jsonPath);
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(report.summary, { total: 4, passed: 4, failed: 0 });
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
    fs.rmSync(jsonPath, { force: true });
  }
});

function isClosed(port) {
  return new Promise((resolve) => {
    const socket = net.connect({ port, host: "127.0.0.1" });
    const finish = (closed) => {
      socket.destroy();
      resolve(closed);
    };
    socket.setTimeout(1000, () => finish(false));
    socket.once("connect", () => finish(false));
    socket.once("error", () => finish(true));
  });
}

test("measureStartupMs: sirve por Range y cierra el servidor aunque fetch falle", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "behemoth-bench-"));
  try {
    fs.writeFileSync(path.join(dir, "sample.bin"), Buffer.alloc(64 * 1024, 7));
    const okMs = await measureStartupMs(dir, "sample.bin", "bytes=0-1023");
    assert.equal(typeof okMs, "number");
    assert.ok(okMs >= 1);

    let seenUrl = null;
    await assert.rejects(
      measureStartupMs(dir, "sample.bin", "bytes=0-1023", {
        fetchImpl: async (url) => {
          seenUrl = url;
          throw new Error("fallo simulado de red");
        },
      }),
      /fallo simulado de red/,
    );
    assert.ok(seenUrl, "Debe intentar la petición antes de fallar");
    const port = Number(new URL(seenUrl).port);
    assert.ok(await isClosed(port), "El servidor local debe quedar cerrado tras el fallo");

    await assert.rejects(
      measureStartupMs(dir, "no-existe.bin"),
      /HTTP 404/,
    );
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
