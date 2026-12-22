#!/usr/bin/env node
/**
 * Suite básica de pruebas de seguridad y solidez HTTP para La Frequencia.
 *
 * Uso:
 *   BASE_URL=http://127.0.0.1:3000 node scripts/security-check.mjs
 *
 * Verifica sin dependencias externas:
 * 1. Cabeceras de seguridad (nosniff, X-Frame-Options, Referrer-Policy, Permissions-Policy)
 * 2. Que /api/admin/* rechace peticiones sin sesión (401)
 * 3. Protección CSRF (sameOrigin) frente a orígenes externos (403)
 * 4. Validación Zod en formularios públicos (/api/messages y /api/submissions)
 * 5. Honeypot silencioso (responde 200 sin error al detectar bots)
 * 6. Salud de /api/health sin filtrar secretos ni stack traces
 */

const BASE = (process.env.BASE_URL || "http://127.0.0.1:3000").replace(/\/$/, "");

let passed = 0;
let failed = 0;

async function check(name, fn) {
  try {
    await fn();
    console.log(`  [OK]   ${name}`);
    passed += 1;
  } catch (err) {
    console.error(`  [FAIL] ${name} -> ${err instanceof Error ? err.message : String(err)}`);
    failed += 1;
  }
}

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

async function run() {
  console.log(`\nPruebas de seguridad contra ${BASE}\n`);

  await check("Cabeceras de seguridad presentes en /", async () => {
    const res = await fetch(`${BASE}/`);
    assert(res.status === 200, `status esperado 200, recibido ${res.status}`);
    assert(res.headers.get("x-content-type-options") === "nosniff", "falta X-Content-Type-Options: nosniff");
    assert(res.headers.get("x-frame-options") === "DENY", "falta X-Frame-Options: DENY");
    assert(Boolean(res.headers.get("referrer-policy")), "falta Referrer-Policy");
    assert(Boolean(res.headers.get("permissions-policy")), "falta Permissions-Policy");
    assert(!res.headers.get("x-powered-by"), "x-powered-by no debe exponerse");
  });

  await check("/api/health responde 200 sin filtrar credenciales", async () => {
    const res = await fetch(`${BASE}/api/health`);
    const text = await res.text();
    assert(res.status === 200, `status ${res.status}`);
    assert(!/service_role|eyJ|sk-|re_/i.test(text), "posible secreto en /api/health");
    const json = JSON.parse(text);
    assert(json.ok === true, "health.ok no es true");
  });

  await check("/api/admin/data bloquea peticiones sin autenticación (401)", async () => {
    const res = await fetch(`${BASE}/api/admin/data`);
    assert(res.status === 401, `esperado 401, recibido ${res.status}`);
  });

  await check("/api/admin/upload-image bloquea peticiones sin autenticación (401)", async () => {
    const res = await fetch(`${BASE}/api/admin/upload-image`, { method: "POST" });
    assert(res.status === 401 || res.status === 403, `esperado 401/403, recibido ${res.status}`);
  });

  await check("CSRF: /api/messages rechaza Origin externo (403)", async () => {
    const res = await fetch(`${BASE}/api/messages`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        origin: "https://atacante.example",
        "sec-fetch-site": "cross-site",
      },
      body: JSON.stringify({ name: "bot", message: "hola prueba csrf" }),
    });
    assert(res.status === 403, `esperado 403, recibido ${res.status}`);
  });

  await check("Zod: /api/messages rechaza mensaje demasiado corto (400)", async () => {
    const res = await fetch(`${BASE}/api/messages`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ name: "Test", message: "hi" }),
    });
    assert(res.status === 400, `esperado 400, recibido ${res.status}`);
  });

  await check("Zod: /api/submissions exige correo válido y consentimiento (400)", async () => {
    const res = await fetch(`${BASE}/api/submissions`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        kind: "artist",
        name: "Banda Prueba",
        email: "no-es-correo",
        message: "Mensaje suficientemente largo para pasar longitud.",
        consent: false,
      }),
    });
    assert(res.status === 400, `esperado 400, recibido ${res.status}`);
  });

  await check("Honeypot: /api/messages ignora bots silenciosamente (200)", async () => {
    const res = await fetch(`${BASE}/api/messages`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        name: "SpamBot",
        message: "Compra seguidores gratis ahora mismo",
        website: "https://spam.example",
      }),
    });
    assert(res.status === 200, `esperado 200 silencioso, recibido ${res.status}`);
  });

  await check("/api/queue no filtra prompts internos ni elevenlabs_voice_id", async () => {
    const res = await fetch(`${BASE}/api/queue`);
    const text = await res.text();
    assert(res.status === 200, `status ${res.status}`);
    assert(!text.includes("personality_prompt"), "personality_prompt filtrado en /api/queue");
    assert(!text.includes("elevenlabs_voice_id"), "elevenlabs_voice_id filtrado en /api/queue");
  });

  console.log(`\nResultado: ${passed} OK, ${failed} fallos.\n`);
  if (failed > 0) process.exit(1);
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
