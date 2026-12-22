#!/usr/bin/env node
/**
 * Simulador ligero de tráfico concurrente de oyentes (sin dependencias externas).
 *
 * Uso:
 *   BASE_URL=http://127.0.0.1:3000 USERS=20 ROUNDS=5 node scripts/load-test.mjs
 *
 * Para pruebas de carga avanzadas en staging/producción, usa Grafana k6 (open source)
 * con el archivo scripts/k6-traffic.js.
 */

const BASE = (process.env.BASE_URL || "http://127.0.0.1:3000").replace(/\/$/, "");
const USERS = Math.max(1, Number(process.env.USERS || 15));
const ROUNDS = Math.max(1, Number(process.env.ROUNDS || 4));

const ENDPOINTS = [
  { path: "/", method: "GET" },
  { path: "/artistas", method: "GET" },
  { path: "/api/queue", method: "GET" },
  { path: "/api/now-playing", method: "GET" },
  { path: "/api/health", method: "GET" },
];

const latencies = [];
let okCount = 0;
let errCount = 0;

async function hit(endpoint, userId) {
  const start = performance.now();
  try {
    const res = await fetch(`${BASE}${endpoint.path}`, {
      method: endpoint.method,
      headers: { "x-forwarded-for": `198.51.100.${(userId % 200) + 1}` },
    });
    await res.arrayBuffer();
    const elapsed = performance.now() - start;
    latencies.push(elapsed);
    if (res.ok) okCount += 1;
    else errCount += 1;
  } catch {
    errCount += 1;
  }
}

function percentile(sorted, p) {
  if (!sorted.length) return 0;
  const idx = Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length));
  return sorted[idx];
}

async function run() {
  console.log(`\nSimulando ${USERS} oyentes concurrentes x ${ROUNDS} rondas contra ${BASE}...\n`);
  const t0 = performance.now();

  await Promise.all(
    Array.from({ length: USERS }, async (_, u) => {
      for (let r = 0; r < ROUNDS; r += 1) {
        const target = ENDPOINTS[(u + r) % ENDPOINTS.length];
        await hit(target, u);
      }
    }),
  );

  const totalSec = (performance.now() - t0) / 1000;
  latencies.sort((a, b) => a - b);

  const total = okCount + errCount;
  console.log(`  Peticiones totales : ${total}`);
  console.log(`  Exitosas (2xx)     : ${okCount}`);
  console.log(`  Errores            : ${errCount}`);
  console.log(`  Rendimiento        : ${(total / Math.max(totalSec, 0.001)).toFixed(1)} req/s`);
  console.log(`  Latencia p50       : ${percentile(latencies, 50).toFixed(1)} ms`);
  console.log(`  Latencia p95       : ${percentile(latencies, 95).toFixed(1)} ms`);
  console.log(`  Latencia p99       : ${percentile(latencies, 99).toFixed(1)} ms\n`);

  if (errCount > 0) process.exit(1);
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
