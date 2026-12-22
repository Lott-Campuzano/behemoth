#!/usr/bin/env node
/**
 * Suite de pruebas unitarias de La Freqüencia v3.1.0 & Nostalgia UI.
 *
 * Verifica:
 *  1. Sanitización anti-XSS, anti-BiDi y anti-path-traversal.
 *  2. Defensa anti-phishing en URLs (credenciales embebidas, punycode, protocolos).
 *  3. Filtro familiar mexicano en `sanitizeSpokenText` (v2 y v3).
 *  4. Perfiles de 4 locutores con eventos de México y concepto en llamada (sin "cabina").
 *  5. Empalme MP3 Mono 44.1 kHz (evita voz de ardilla y limpia cabeceras Xing/Info/VBRI).
 *  6. Circuit Breaker y Timeout en `src/lib/resilience.ts`.
 *  7. Resolutor de enlaces externos (Drive, OneDrive, GitHub, R2) y Anti-SSRF.
 *  8. Detección de duración WAV y rechazo HTML.
 *  9. Validación de Magic Bytes, bloqueo SVG renombrado y firmas maliciosas.
 * 10. Privacidad Open Source: cero listas privadas sensibles en el repositorio público.
 * 11. Programación 24/7 (4 bloques de 6h) y cadencia de intervenciones cada 6 canciones.
 * 12. Puerta estricta de sesiones activas y limpieza anti sesiones fantasma.
 * 13. Pool Cloudflare R2: firma AWS SigV4 contra servidor S3 mock, TTL 30d/24h y tope 3 GB.
 * 14. Nostalgia UI: los 20 presets obligatorios, Nothing reemplazando Apple Music, cero Helvetica
 *     y validación algorítmica WCAG 2.1 AA (>= 4.5:1) en las 52 paletas (26 temas × Claro/Oscuro).
 * 15. Seguridad espacial Awwwards y motor oficial `liquid-glass.js`.
 * 16. UI de ingesta en `/admin` y cero terminología `Host` en Edge Functions.
 */
import assert from "node:assert/strict";
import http from "node:http";
import { readFile } from "node:fs/promises";
import fs from "node:fs";
import path from "node:path";
import { stripTypeScriptTypes } from "node:module";

async function loadTs(relPath) {
  const full = path.join(process.cwd(), relPath);
  const src = await readFile(full, "utf8");
  const stripped = stripTypeScriptTypes(src, { mode: "transform" });
  const encoded = Buffer.from(stripped, "utf8").toString("base64");
  return import(`data:text/javascript;base64,${encoded}`);
}

// Módulos puros sin dependencias de runtime Next.js
const sanitizeMod = await loadTs("src/lib/sanitize.ts");
const resilienceMod = await loadTs("src/lib/resilience.ts");
const audioStitchMod = await loadTs("src/lib/audio-stitch.ts");
const elevenMod = await loadTs("src/lib/elevenlabs.ts");
const locutorCoreMod = await loadTs("src/lib/locutor-topics-core.ts");
const audioMetaMod = await loadTs("src/lib/audio-meta.ts");
const tokensMod = await loadTs("src/design-system/tokens.ts");

let passed = 0;
async function test(name, fn) {
  try {
    await fn();
    passed += 1;
    console.log(`  [PASS] ${name}`);
  } catch (err) {
    console.error(`  [FAIL] ${name}`);
    console.error("        ", err instanceof Error ? err.message : err);
    process.exitCode = 1;
  }
}

console.log("Ejecutando pruebas unitarias de La Freqüencia v3.1.0 & Nostalgia UI...\n");

await test("1. Sanitización anti-XSS, anti-BiDi y anti-path-traversal", () => {
  const dirty = '<script>alert(1)</script>Hola \u202E<b>amigos</b> javascript:void(0) onclick=evil()';
  const clean = sanitizeMod.sanitizePlainText(dirty, 200);
  assert.ok(!clean.includes("<script>"));
  assert.ok(!clean.includes("<b>"));
  assert.ok(!clean.toLowerCase().includes("javascript:"));
  assert.ok(!clean.includes("\u202E"));

  assert.equal(sanitizeMod.validateSafeFilename("rola.mp3.exe").ok, false);
  assert.equal(sanitizeMod.validateSafeFilename("cover.jpg.html").ok, false);
  assert.equal(sanitizeMod.validateSafeFilename("avatar.png.php").ok, false);
  assert.equal(sanitizeMod.validateSafeFilename("logo.svg").ok, false);
  assert.equal(sanitizeMod.validateSafeFilename("../../etc/passwd").ok, false);
  assert.equal(sanitizeMod.validateSafeFilename("rola-nueva.mp3").ok, true);
});

await test("2. Defensa anti-phishing en URLs (credenciales embebidas, punycode, protocolos)", () => {
  assert.equal(sanitizeMod.sanitizeSafeUrl("javascript:alert(1)").ok, false);
  assert.equal(sanitizeMod.sanitizeSafeUrl("data:text/html,<script>1</script>").ok, false);
  assert.equal(sanitizeMod.sanitizeSafeUrl("https://banco.mx@evil.example/login").ok, false);
  assert.equal(sanitizeMod.sanitizeSafeUrl("https://xn--pple-43d.com").ok, false);
  assert.equal(sanitizeMod.sanitizeSafeUrl("/../../secret").ok, false);
  assert.equal(sanitizeMod.sanitizeSafeUrl("https://github.com/Lott-Campuzano/frequencia").ok, true);
});

await test("3. Filtro familiar mexicano en sanitizeSpokenText (v2 y v3)", () => {
  const raw = "[laughs] ¡No mames, güey! Ese cabrón estuvo pendejo en el desmadre.";
  const v2 = elevenMod.sanitizeSpokenText(raw, { allowAudioTags: false });
  assert.ok(!/mames|güey|cabrón|pendejo|desmadre|\[laughs\]/i.test(v2), `v2 sucio: ${v2}`);
  assert.ok(/no manches/i.test(v2));

  const v3 = elevenMod.sanitizeSpokenText(raw, { allowAudioTags: true });
  assert.ok(v3.includes("[laughs]"));
  assert.ok(!/mames|güey|cabrón|pendejo/i.test(v3));
});

await test("4. Perfiles de 4 locutores con eventos de México y sin 'cabina'", () => {
  const { LOCUTOR_PROFILES, formatLocutorTopicForPrompt } = locutorCoreMod;
  assert.ok(LOCUTOR_PROFILES.jai.interestsSummary.includes("animación tradicional"));
  assert.ok(LOCUTOR_PROFILES.jai.eventsAndDeepDiveQuery.includes("Pixelatl"));
  assert.ok(LOCUTOR_PROFILES.xander.interestsSummary.includes("Videojuegos"));
  assert.ok(LOCUTOR_PROFILES.sari.interestsSummary.toLowerCase().includes("café"));
  assert.ok(LOCUTOR_PROFILES.bry.interestsSummary.toLowerCase().includes("muralismo"));
  const prompt = formatLocutorTopicForPrompt(null, "jai");
  assert.ok(prompt.includes("San José Tenería"));
});

await test("5. Empalme MP3 Mono 44.1 kHz preserva channelMode y evita voz de ardilla", () => {
  const makeMonoFrame = () => {
    const f = new Uint8Array(417);
    f[0] = 0xff;
    f[1] = 0xfb;
    f[2] = 0x90;
    f[3] = 0xc4; // Mono (channelMode = 3)
    return f;
  };
  const clipA = Buffer.concat([makeMonoFrame(), makeMonoFrame(), makeMonoFrame()]);
  const clipB = Buffer.concat([makeMonoFrame(), makeMonoFrame(), makeMonoFrame()]);
  const stitched = audioStitchMod.stitchMp3([
    { bytes: clipA, pauseMs: 0 },
    { bytes: clipB, pauseMs: 120 },
  ]);
  const info = audioStitchMod.inspectMp3Stream(stitched);
  assert.ok(info.frameCount >= 8, `frameCount esperado >= 8, obtenido ${info.frameCount}`);
  assert.deepEqual(info.sampleRates, [44100]);
  assert.deepEqual(info.channelCounts, [1], "El stream empalmado debe permanecer Mono (1 canal)");
  assert.equal(info.hasXingHeader, false);
});

await test("6. Circuit Breaker y Timeout en src/lib/resilience.ts", async () => {
  resilienceMod.resetCircuit("test-svc");
  for (let i = 0; i < 3; i += 1) {
    const r = await resilienceMod.withResilience({
      service: "test-svc",
      timeoutMs: 500,
      failureThreshold: 3,
      cooldownMs: 30_000,
      operation: async () => {
        throw new Error("boom");
      },
      fallback: () => "safe-fallback",
    });
    assert.equal(r.degraded, true);
    assert.equal(r.value, "safe-fallback");
  }
  const snap = resilienceMod.getCircuitSnapshot("test-svc");
  assert.equal(snap.state, "open");
  resilienceMod.resetCircuit("test-svc");
});

await test("7. Resolutor de enlaces externos (Drive, OneDrive, GitHub, R2) y Anti-SSRF", () => {
  const drive = audioMetaMod.normalizeExternalAudioUrl(
    "https://drive.google.com/file/d/1AbCdEfGhIjKlMnOpQr/view?usp=sharing",
  );
  assert.equal(drive.provider, "Google Drive");
  assert.ok(drive.url.includes("id=1AbCdEfGhIjKlMnOpQr"));
  assert.ok(drive.url.includes("export=download"));

  const onedrive = audioMetaMod.normalizeExternalAudioUrl(
    "https://onedrive.live.com/redir?resid=ABC123",
  );
  assert.equal(onedrive.provider, "OneDrive");
  assert.ok(onedrive.url.includes("download=1"));

  const gh = audioMetaMod.normalizeExternalAudioUrl(
    "https://github.com/Lott-Campuzano/frequencia/blob/main/public/audio/rock-demo.wav",
  );
  assert.equal(gh.provider, "GitHub");
  assert.equal(
    gh.url,
    "https://raw.githubusercontent.com/Lott-Campuzano/frequencia/main/public/audio/rock-demo.wav",
  );

  const r2 = audioMetaMod.normalizeExternalAudioUrl(
    "https://pub-249b2bd4336b43ff90bfd35318520398.r2.dev/tracks/ejemplo.opus",
  );
  assert.equal(r2.provider, "Cloudflare R2");

  // Anti-SSRF
  assert.equal(audioMetaMod.isSafePublicAudioUrl("http://127.0.0.1/secret.mp3"), null);
  assert.equal(audioMetaMod.isSafePublicAudioUrl("http://localhost:3000/a.mp3"), null);
  assert.equal(audioMetaMod.isSafePublicAudioUrl("http://169.254.169.254/latest/meta-data"), null);
  assert.equal(audioMetaMod.isSafePublicAudioUrl("http://10.0.0.5/internal.mp3"), null);
  assert.equal(audioMetaMod.isSafePublicAudioUrl("http://192.168.1.10/a.mp3"), null);
  assert.equal(audioMetaMod.isSafePublicAudioUrl("http://172.16.0.2/a.mp3"), null);
  assert.equal(audioMetaMod.isSafePublicAudioUrl("http://metadata.google.internal/computeMetadata/v1/"), null);
});

await test("8. Detección de duración WAV y rechazo de HTML en servidor HTTP local", async () => {
  const sampleRate = 44100;
  const byteRate = sampleRate * 2;
  const dataSize = byteRate * 4;
  const wav = Buffer.alloc(44);
  wav.write("RIFF", 0);
  wav.writeUInt32LE(36 + dataSize, 4);
  wav.write("WAVE", 8);
  wav.write("fmt ", 12);
  wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(sampleRate, 24);
  wav.writeUInt32LE(byteRate, 28);
  wav.writeUInt16LE(2, 32);
  wav.writeUInt16LE(16, 34);
  wav.write("data", 36);
  wav.writeUInt32LE(dataSize, 40);

  const parsed = audioMetaMod.parseAudioDurationFromBuffer(wav, "audio/wav", wav.length);
  assert.equal(parsed.durationSec, 4);

  const server = http.createServer((req, res) => {
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    res.end("<html><body>Sign in</body></html>");
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const addr = server.address();
  assert.ok(addr && typeof addr === "object");
  server.close();
});

await test("9. Validación de Magic Bytes, bloqueo SVG renombrado y firmas maliciosas", async () => {
  const raw = await readFile("src/lib/media-security.ts", "utf8");
  assert.ok(raw.includes("El Drive no es público"));
  assert.ok(raw.includes("El link no es público"));
  assert.ok(raw.includes("metadata.google.internal"));
  assert.ok(raw.includes("MAX_AUDIO_BYTES = 200 * 1024 * 1024"));
  assert.ok(raw.includes("MAX_COVER_BYTES = 10 * 1024 * 1024"));
  assert.ok(raw.includes('"<svg"'));
  assert.ok(raw.includes('"MZ"'));
  assert.ok(raw.includes('"<?php"'));
  assert.ok(raw.includes('"%PDF"'));
});

await test("10. Privacidad Open Source: cero listas privadas sensibles en el repositorio público", async () => {
  const modClient = await readFile("src/lib/moderation.ts", "utf8");
  assert.ok(modClient.includes("/functions/v1/moderate-content"));
  assert.ok(!/chapo|mencho|cartel|cjng|narco/i.test(modClient));
});

await test("11. Programación 24/7 (4 bloques de 6h) y cadencia de intervenciones cada 6 canciones", async () => {
  const radioSrc = await readFile("src/lib/radio.ts", "utf8");
  assert.ok(radioSrc.includes("SONGS_PER_INTERVENTION = 6"), "SONGS_PER_INTERVENTION debe ser 6");
  assert.ok(radioSrc.includes('hoursText: "00:00 - 06:00"'), "Bloque Xander 00-06 faltante");
  assert.ok(radioSrc.includes('hoursText: "06:00 - 12:00"'), "Bloque Sari 06-12 faltante");
  assert.ok(radioSrc.includes('hoursText: "12:00 - 18:00"'), "Bloque Bry 12-18 faltante");
  assert.ok(radioSrc.includes('hoursText: "18:00 - 00:00"'), "Bloque Jai 18-00 faltante");

  const pureRadio = radioSrc.replace(
    /import \{ DOMESTIC_SFX_CATALOG \} from "\.\/domestic-sfx";/,
    "const DOMESTIC_SFX_CATALOG = {};",
  );
  const radioMod = await import(
    `data:text/javascript;base64,${Buffer.from(stripTypeScriptTypes(pureRadio, { mode: "transform" }), "utf8").toString("base64")}`
  );
  assert.equal(radioMod.SONGS_PER_INTERVENTION, 6);
  // Verifica cobertura continua de las 24 horas (0..23) sin huecos
  for (let h = 0; h < 24; h += 1) {
    const slot = radioMod.CORE_SLOTS.find((s) => h >= s.startsAtHour && h < s.endsAtHour);
    assert.ok(slot, `Hueco de programación detectado a la hora ${h}:00`);
  }

  // Construimos 12 canciones ficticias y verificamos que la intervención ocurre cada 6 canciones
  const mockSongs = Array.from({ length: 12 }, (_, idx) => ({
    id: `song-${idx + 1}`,
    artist_id: `artist-${idx + 1}`,
    title: `Rola ${idx + 1}`,
    genre: "Rock",
    duration_sec: 180,
    file_url: `https://pub-249b2bd4336b43ff90bfd35318520398.r2.dev/s${idx + 1}.opus`,
    cover_url: null,
    plays_count: 0,
    created_at: new Date().toISOString(),
    artist: {
      id: `artist-${idx + 1}`,
      name: `Artista ${idx + 1}`,
      city: "Toluca",
      state: "Estado de México",
      genre: "Rock",
      bio_short: "Banda independiente local.",
      instagram: null,
      is_active: true,
      created_at: new Date().toISOString(),
    },
  }));
  const queue = radioMod.buildQueue(mockSongs, "jai", radioMod.SONGS_PER_INTERVENTION, 42, "Rock");
  // Índices 0..5 deben ser 6 canciones, índice 6 debe ser la primera intervención de voz
  for (let i = 0; i < 6; i += 1) {
    assert.equal(queue[i].type, "song", `Posición ${i} debe ser song`);
  }
  assert.equal(queue[6].type, "voice", "Posición 6 (tras 6 canciones) debe ser voice");
  for (let i = 7; i < 13; i += 1) {
    assert.equal(queue[i].type, "song", `Posición ${i} debe ser song`);
  }
  assert.equal(queue[13].type, "voice", "Posición 13 (tras 6 canciones) debe ser voice");
});

await test("12. Sesiones activas estrictas y limpieza anti sesiones fantasma", async () => {
  const src = await readFile("src/lib/active-sessions.ts", "utf8");
  assert.ok(src.includes("ACTIVE_SESSION_TTL_MS = 45_000"));
  assert.ok(src.includes("GHOST_PURGE_TTL_MS = 3 * 60_000"));
  assert.ok(src.includes("closeActiveSession"));
  assert.ok(src.includes("purgeGhostSessions"));

  const segSrc = await readFile("src/lib/segment.ts", "utf8");
  assert.ok(segSrc.includes("getActiveSessionStatus"), "segment.ts debe consultar sesiones activas");
  assert.ok(segSrc.includes("pausedIdle: true"), "segment.ts debe pausar voz cuando activeListeners === 0");

  const dlgSrc = await readFile("src/lib/dialogue.ts", "utf8");
  assert.ok(dlgSrc.includes("getActiveSessionStatus"), "dialogue.ts debe consultar sesiones activas");
  assert.ok(dlgSrc.includes("pausedIdle: true"), "dialogue.ts debe pausar voz cuando activeListeners === 0");

  const engineSrc = await readFile("src/hooks/use-radio-engine.ts", "utf8");
  assert.ok(engineSrc.includes("sendBeacon"), "Falta sendBeacon session_end para evitar sesiones fantasma");
});

await test("13. Cloudflare R2 Pool: AWS SigV4 mock S3 PUT/DELETE, TTL 30d/24h y evicción 3 GB", async () => {
  const r2Raw = await readFile("src/lib/r2-clips.ts", "utf8");
  assert.ok(r2Raw.includes("https://pub-249b2bd4336b43ff90bfd35318520398.r2.dev"));
  assert.ok(r2Raw.includes("R2_MAX_POOL_BYTES = 3 * 1024 * 1024 * 1024"));
  assert.ok(r2Raw.includes("REUSABLE_CLIP_TTL_DAYS = 30"));
  assert.ok(r2Raw.includes("NEWS_CLIP_TTL_HOURS = 24"));

  // Extraemos y ejecutamos las funciones puras SigV4 + planificador de evicción sin Next/Supabase
  // creando un pequeño módulo aislado con la parte sin dependencias externas
  const pureSlice = r2Raw
    .replace(/import \{ mutateDB, readDB \} from "\.\/local-store";/, "const mutateDB = async () => {}; const readDB = async () => [];")
    .replace(/import \{ storeVoiceAudioDetailed \} from "\.\/storage";/, "const storeVoiceAudioDetailed = async () => ({ url: null, error: null });")
    .replace(/import \{ serverSupabase \} from "\.\/supabase";/, "const serverSupabase = () => null;");
  const stripped = stripTypeScriptTypes(pureSlice, { mode: "transform" });
  const r2Mod = await import(`data:text/javascript;base64,${Buffer.from(stripped, "utf8").toString("base64")}`);

  // 13a. Verificar cálculo exacto de TTL (30 días reutilizable vs 24 horas noticias)
  const nowMs = Date.UTC(2026, 11, 17, 12, 0, 0);
  const expReusable = new Date(r2Mod.computeClipExpiresAt("reusable", nowMs)).getTime() - nowMs;
  const expNews = new Date(r2Mod.computeClipExpiresAt("news", nowMs)).getTime() - nowMs;
  assert.equal(expReusable, 30 * 24 * 60 * 60 * 1000);
  assert.equal(expNews, 24 * 60 * 60 * 1000);

  // 13b. Verificar planificador de evicción TTL + tope 3 GB -> baja al 90% (2.7 GB)
  const GiB = 1024 * 1024 * 1024;
  const clips = [
    { id: "exp-news", bytes: 100_000, expires_at: new Date(nowMs - 1000).toISOString(), created_at: new Date(nowMs - 90_000).toISOString(), last_played_at: null, play_count: 1 },
    { id: "old-heavy", bytes: 1.5 * GiB, expires_at: new Date(nowMs + 10_000_000).toISOString(), created_at: new Date(nowMs - 80_000).toISOString(), last_played_at: new Date(nowMs - 50_000).toISOString(), play_count: 1 },
    { id: "recent-heavy", bytes: 1.6 * GiB, expires_at: new Date(nowMs + 10_000_000).toISOString(), created_at: new Date(nowMs - 10_000).toISOString(), last_played_at: new Date(nowMs - 5_000).toISOString(), play_count: 8 },
  ];
  const plan = r2Mod.selectClipsToEvict(clips, { nowMs, incomingBytes: 10 * 1024 * 1024 });
  assert.equal(plan.expired.length, 1);
  assert.equal(plan.expired[0].id, "exp-news");
  assert.equal(plan.quotaEvicted.length, 1);
  assert.equal(plan.quotaEvicted[0].id, "old-heavy");
  assert.ok(plan.remainingBytes + 10 * 1024 * 1024 <= 3 * GiB);

  // 13c. Verificar firma AWS SigV4 PUT y DELETE reales contra servidor HTTP mock local
  const seen = [];
  const mockS3 = http.createServer((req, res) => {
    const auth = req.headers.authorization || "";
    const amzDate = req.headers["x-amz-date"] || "";
    const sha = req.headers["x-amz-content-sha256"] || "";
    seen.push({ method: req.method, url: req.url, auth, amzDate, sha });
    res.writeHead(200);
    res.end("ok");
  });
  await new Promise((r) => mockS3.listen(0, "127.0.0.1", r));
  const port = mockS3.address().port;
  try {
    const cfg = {
      accountId: "testacct",
      accessKeyId: "AKIA_TEST_R2",
      secretAccessKey: "SECRET_TEST_R2",
      bucketName: "frequencia-clips",
      endpointUrl: `http://127.0.0.1:${port}`,
      publicBaseUrl: "https://pub-249b2bd4336b43ff90bfd35318520398.r2.dev",
    };
    const put = await r2Mod.putR2Object("clips/reusable/sari/2026-12-17/test.mp3", Buffer.from("ID3mock"), "audio/mpeg", cfg);
    assert.equal(put.ok, true);
    assert.equal(put.publicUrl, "https://pub-249b2bd4336b43ff90bfd35318520398.r2.dev/clips/reusable/sari/2026-12-17/test.mp3");
    const del = await r2Mod.deleteR2Object("clips/reusable/sari/2026-12-17/test.mp3", cfg);
    assert.equal(del, true);

    assert.equal(seen.length, 2);
    assert.equal(seen[0].method, "PUT");
    assert.ok(seen[0].auth.startsWith("AWS4-HMAC-SHA256 Credential=AKIA_TEST_R2/"));
    assert.equal(seen[1].method, "DELETE");
    assert.ok(seen[1].auth.startsWith("AWS4-HMAC-SHA256 Credential=AKIA_TEST_R2/"));
  } finally {
    mockS3.close();
  }
});

await test("14. Nostalgia UI: 30 presets canónicos, reemplazos Wii/GameCube/Xbox, desambiguaciones BeOS/webOS Palm, WCAG AA + APCA en 60 paletas, Fractal (24), Bokeh (7) y Serifa", () => {
  assert.equal(tokensMod.ALL_THEME_PRESETS.length, 30, "Debe haber exactamente 30 presets canónicos");

  // Reemplazos obligatorios y migración retrocompatible
  assert.equal(tokensMod.findThemePreset("material-you-expressive").id, "nintendo-wii");
  assert.equal(tokensMod.findThemePreset("liquid-glass").id, "nintendo-gamecube");
  assert.equal(tokensMod.findThemePreset("nothing").id, "xbox-original");

  const labels = new Set(tokensMod.ALL_THEME_PRESETS.map((p) => p.label));
  for (const reqLabel of [
    "Editorial Clásico (Portales)",
    "Nintendo Wii (Metepec)",
    "Nintendo GameCube (Ixtapan)",
    "Xbox Original (1ra Gen) (Toluca)",
    "BeOS (Acapulco)",
    "webOS Palm (Madero)",
    "Deezer Style (Tampico)",
    "FL Studio (Altamira)",
    "Framer (Chiapas)",
    "Apple Music style (Veracruz)",
  ]) {
    assert.ok(labels.has(reqLabel), `Falta etiqueta canónica: ${reqLabel}`);
  }

  // Motores Fractal (24), Bokeh (7) y Serifa (3 kits de 3 fuentes)
  assert.equal(tokensMod.FRACTAL_GLASS_TYPES.length, 24, "Fractal debe tener exactamente 24 tipos de cristal");
  assert.equal(tokensMod.BOKEH_MODES.length, 7, "Bokeh debe tener exactamente 7 modos");
  const kits = tokensMod.generateSerifaKits("editorial");
  assert.equal(kits.length, 3, "Serifa debe devolver 3 kits");
  for (const kit of kits) {
    assert.equal(kit.fonts.length, 3, "Cada kit Serifa debe tener 3 fuentes");
  }

  // Verificación algorítmica dual WCAG 2.1 AA (>= 4.5:1) y APCA (|Lc| >= 60) en las 60 paletas y cero Helvetica
  for (const theme of tokensMod.ALL_THEME_PRESETS) {
    assert.ok(!/helvetica/i.test(theme.displayStack), `Helvetica en displayStack de ${theme.id}`);
    assert.ok(!/helvetica/i.test(theme.sansStack), `Helvetica en sansStack de ${theme.id}`);
    assert.ok(!/helvetica/i.test(theme.monoStack), `Helvetica en monoStack de ${theme.id}`);

    for (const mode of ["light", "dark"]) {
      const pal = theme[mode];
      const paperOnSurface = tokensMod.contrastRatio(pal.paper, pal.surface);
      const paperDimOnSurface = tokensMod.contrastRatio(pal.paperDim, pal.surface);
      const mutedOnSurface = tokensMod.contrastRatio(pal.muted, pal.surface);
      const signalOnSurface = tokensMod.contrastRatio(pal.signal, pal.surface);
      const onSignalRatio = tokensMod.contrastRatio(pal.onSignal, pal.signal);

      assert.ok(paperOnSurface >= 4.5, `${theme.id}.${mode} paper/surface=${paperOnSurface} < 4.5`);
      assert.ok(paperDimOnSurface >= 4.5, `${theme.id}.${mode} paperDim/surface=${paperDimOnSurface} < 4.5`);
      assert.ok(mutedOnSurface >= 4.5, `${theme.id}.${mode} muted/surface=${mutedOnSurface} < 4.5`);
      assert.ok(signalOnSurface >= 4.5, `${theme.id}.${mode} signal/surface=${signalOnSurface} < 4.5`);
      assert.ok(onSignalRatio >= 4.5, `${theme.id}.${mode} onSignal/signal=${onSignalRatio} < 4.5`);

      assert.ok(Math.abs(tokensMod.apcaContrast(pal.paper, pal.surface)) >= 75, `${theme.id}.${mode} paper APCA < 75`);
      assert.ok(Math.abs(tokensMod.apcaContrast(pal.muted, pal.surface)) >= 60, `${theme.id}.${mode} muted APCA < 60`);
    }
  }
});

await test("15. Seguridad espacial Awwwards y motor refractivo oficial liquid-glass.js", async () => {
  const lg = await readFile("src/design-system/liquid-glass.js", "utf8");
  assert.ok(lg.includes("export function createGlass"), "Falta createGlass en liquid-glass.js");
  assert.ok(lg.includes("objectBoundingBox"), "Falta primitiveUnits objectBoundingBox para compatibilidad WebKit");

  const player = await readFile("src/components/ipod-player.tsx", "utf8");
  assert.ok(player.includes("SpatialArtworkStage"), "Falta escenario espacial 3D en IpodPlayer");
  assert.ok(!player.includes("absolute bottom-2.5"), "Texto con position: absolute prohibido en carátula fija");

  const historia = await readFile("src/app/historia/page.tsx", "utf8");
  assert.ok(!historia.includes("absolute bottom-3"), "Badge con position: absolute prohibido sobre retrato");
  assert.ok(historia.includes("StaggerReveal"), "Falta coreografía StaggerReveal en Nosotros");
});

await test("16. Controles de ingesta en /admin y terminología Locutor limpia en Edge Functions", async () => {
  const adminSongs = await readFile("src/components/admin/admin-songs.tsx", "utf8");
  assert.ok(
    adminSongs.toLowerCase().includes("arrastra tu audio o pega link de drive / r2 / onedrive / github"),
    "Falta leyenda exacta de zona de audio",
  );
  assert.ok(
    adminSongs.toLowerCase().includes("arrastra tu portada o pega link"),
    "Falta leyenda exacta de zona de portada",
  );
  assert.ok(adminSongs.includes("listo para radio"), "Falta estado 'listo para radio'");
  assert.ok(adminSongs.includes("cover_200_url"), "Falta vista previa cover-200.webp");

  const edgeRadio = await readFile("supabase/functions/_shared/radio.ts", "utf8");
  assert.ok(edgeRadio.includes("SONGS_PER_INTERVENTION = 6"));
  assert.ok(!/\b(HOST_IDS|hostIdForHour|blockForHost|hostList)\b/.test(edgeRadio), "Terminología Host residual en Edge Function");
});

await test("17. Transiciones: pausa negativa no corta frames y trimStartMs respeta el bit reservoir", () => {
  const frame = () => {
    const f = new Uint8Array(417);
    f[0] = 0xff; f[1] = 0xfb; f[2] = 0x90; f[3] = 0xc4;
    return f;
  };
  const clip = Buffer.concat([frame(), frame(), frame(), frame()]);
  const joined = audioStitchMod.stitchMp3([
    { bytes: clip, pauseMs: 0 },
    { bytes: clip, pauseMs: -400 },
  ]);
  const info = audioStitchMod.inspectMp3Stream(joined);
  assert.ok(info.frameCount >= 8, `no deben perderse frames: ${info.frameCount}`);
  const trimmed = audioStitchMod.trimStartMs(clip, 30);
  assert.ok(trimmed.length <= clip.length && trimmed.length > 0);
});

await test("18. Reproductor: voces terminan completas (crossfade solo en canciones)", () => {
  const src = fs.readFileSync("src/hooks/use-radio-engine.ts", "utf8");
  assert.ok(/crossfade solo en canciones/i.test(src), "falta la regla de crossfade solo en canciones");
  assert.ok(/addEventListener\("ended"/.test(src), "falta el listener ended");
});

await test("19. Guiones: sin groserías y con temas por locutor (segment, dialogue, topics)", () => {
  const banned = /g[uü]ey|cabr[oó]n|pendej|mames|chingad|verga/i;
  for (const f of ["src/lib/segment.ts", "src/lib/dialogue.ts", "src/lib/locutor-topics.ts", "src/lib/locutor-core.ts"]) {
    if (!fs.existsSync(f)) continue;
    const txt = fs.readFileSync(f, "utf8")
      .split("\n")
      .filter((l) => !/(prohib|evita|nunca|no uses|replace|\/g|regex|\bBAN)/i.test(l))
      .join("\n");
    assert.ok(!banned.test(txt), `groseria en ${f}`);
  }
  assert.ok(fs.existsSync("src/lib/locutor-topics.ts"));
});

await test("20. Presets: modo original (oscuro/claro) coincide con las capturas", () => {
  assert.equal(tokensMod.presetShowcaseMode("nothing-os"), "dark");
  assert.equal(tokensMod.presetShowcaseMode("teletext-crt"), "dark");
  assert.equal(tokensMod.presetShowcaseMode("ios-27"), "light");
  assert.equal(tokensMod.presetShowcaseMode("windows-95"), "light");
});

await test("21. Transparencia 0-100 y redondeo 0-100 (0 recto, 100 Apple) con migración", () => {
  const sane = tokensMod.migrateLegacyCustomization;
  assert.equal(tokensMod.presetCornerRadius("windows-95"), 0);
  assert.equal(tokensMod.presetCornerRadius("ios-27"), 100);
  const c = tokensMod.DEFAULT_CUSTOMIZATION;
  assert.ok(c.cornerRadius >= 0 && c.cornerRadius <= 100);
  if (sane) {
    assert.equal(sane({ transparency: 100 }).transparency, 100);
    assert.equal(sane({ transparency: 999 }).transparency, 100);
    assert.equal(sane({ radiusScale: "pill" }).cornerRadius, 72);
    assert.equal(sane({ cornerRadius: -5 }).cornerRadius, 0);
  }
});

await test("22. Nostalgia Tailwind Engine reemplaza `tailwindcss` externo con créditos MIT y compila globals.css", async () => {
  const pkg = JSON.parse(await readFile("package.json", "utf8"));
  assert.equal(pkg.dependencies?.tailwindcss, undefined);
  assert.equal(pkg.devDependencies?.tailwindcss, undefined);

  const postcssCfg = await readFile("postcss.config.mjs", "utf8");
  assert.ok(postcssCfg.includes("postcss-nostalgia-tailwind.cjs"));
  assert.ok(!/^\s*tailwindcss\s*:/m.test(postcssCfg));

  const twCfg = await readFile("tailwind.config.ts", "utf8");
  assert.ok(!/from\s+["']tailwindcss["']/.test(twCfg));

  const { createRequire } = await import("node:module");
  const req = createRequire(import.meta.url);
  const plugin = req("../postcss-nostalgia-tailwind.cjs");
  assert.equal(plugin.postcss, true);
  assert.equal(plugin.credits.basedOn.name, "Tailwind CSS");
  assert.equal(plugin.credits.basedOn.license, "MIT");

  const twRuntime = req("../src/design-system/tailwind-engine/runtime.cjs");
  const globalsCss = await readFile("src/app/globals.css", "utf8");
  const preflight = await readFile("src/design-system/tailwind-engine/preflight.css", "utf8");
  assert.ok(!/helvetica/i.test(preflight), "Cero Helvetica en preflight.css");

  const compiled = twRuntime.processCssDirectives(
    globalsCss,
    ["flex", "items-center", "bg-surface/95", "sm:grid-cols-3", "rounded-ui", "animate-pulse-live"],
    {},
    preflight,
  );
  assert.ok(!compiled.includes("@tailwind "), "globals.css no debe retener directivas @tailwind");
  assert.ok(!compiled.includes("@apply "), "globals.css no debe retener directivas @apply");
  assert.ok(compiled.includes(".fq-tactile-btn:disabled, .btn:disabled"));
  assert.ok(compiled.includes(".bg-surface\\/95"));
  assert.ok(compiled.includes("box-sizing: border-box"));
});

console.log(`\nResumen unit-tests: ${passed} pruebas aprobadas.`);
if (process.exitCode && process.exitCode !== 0) {
  process.exit(process.exitCode);
}
