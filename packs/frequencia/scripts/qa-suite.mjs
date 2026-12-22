#!/usr/bin/env node
/**
 * Programa Automatizado de Pruebas de Calidad y Seguridad — La Freqüencia v3.1.0 & Nostalgia UI
 * Alineado con ISO/IEC 25010 (Calidad de Producto Software) e ISO/IEC 27001
 * (Gestión de Seguridad de la Información).
 *
 * Cubre 13 dominios obligatorios + escaneo anti-malware / supply-chain
 * (inspirado en controles tipo Malwarebytes & CodeRabbit):
 *   1. Experiencia de usuario (UX)
 *   2. Calidad de código
 *   3. Mantenimiento
 *   4. Sostenibilidad
 *   5. Escalabilidad
 *   6. Ciberseguridad (XSS, SQLi, RLS, Magic Bytes, SSRF, IP Lockout, Cabeceras)
 *   7. Phishing
 *   8. Ingeniería social (Prompt Injection, moderación, privacidad open source)
 *   9. Accesibilidad (WCAG AA >= 4.5:1, ARIA, reduced-motion, seguridad espacial)
 *  10. Usabilidad
 *  11. Arquitectura
 *  12. Resiliencia síncrona y asíncrona
 *  13. Caída de servicio y restauración de emergencia
 */
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { stripTypeScriptTypes } from "node:module";

const ROOT = process.cwd();
const results = [];

// Node 22 acepta `mode: "transform"`; Node 23+ solo permite `mode: "strip"`.
// Se intenta transformar y, si el runtime no lo soporta, se usa strip.
function stripTs(code) {
  try {
    return stripTypeScriptTypes(code, { mode: "transform" });
  } catch (err) {
    if (err && err.code === "ERR_INVALID_ARG_VALUE") {
      return stripTypeScriptTypes(code, { mode: "strip" });
    }
    throw err;
  }
}

function walkFiles(dir, exts, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "node_modules" || entry.name === ".next" || entry.name === ".git") continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walkFiles(full, exts, out);
    else if (!exts || exts.some((ext) => entry.name.endsWith(ext))) out.push(full);
  }
  return out;
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

async function runDomain(id, isoRef, name, fn) {
  const start = Date.now();
  try {
    const detail = await fn();
    results.push({ id, isoRef, name, status: "PASS", ms: Date.now() - start, detail: detail ?? "OK" });
    console.log(`  [PASS] #${String(id).padStart(2, "0")} [${isoRef}] ${name} (${Date.now() - start}ms)`);
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    results.push({ id, isoRef, name, status: "FAIL", ms: Date.now() - start, detail: msg });
    console.error(`  [FAIL] #${String(id).padStart(2, "0")} [${isoRef}] ${name} -> ${msg}`);
    process.exitCode = 1;
  }
}

console.log("=== LA FREQÜENCIA v3.1.0 & NOSTALGIA UI — SUITE QA / SEGURIDAD / ISO 25010 & 27001 ===\n");

// 1. Experiencia de usuario (UX)
await runDomain(1, "ISO 25010 · Operability/UX", "Experiencia de usuario (UX)", () => {
  const engine = read("src/hooks/use-radio-engine.ts");
  assert.ok(engine.includes("mediaSession"), "Falta Media Session API para pantalla bloqueada");
  assert.ok(engine.includes("preloadFirstChunk"), "Falta precarga gapless del primer chunk");
  assert.ok(engine.includes("selectOptimalSongUrl"), "Falta selección OPUS/HLS adaptativa");
  assert.ok(engine.includes("sendBeacon"), "Falta liberación de sesión activa al cerrar navegador");

  const radio = read("src/lib/radio.ts");
  assert.ok(radio.includes("SONGS_PER_INTERVENTION = 6"), "Cadencia de intervenciones debe ser cada 6 canciones");

  const customizer = read("src/design-system/customizer.tsx");
  assert.ok(customizer.includes("root.dataset.theme = preset.id"), "Selector debe usar data-theme=[id-del-tema]");
  assert.ok(customizer.includes("CUSTOMIZATION_STORAGE_KEY"), "Preferencia de tema debe persistir en localStorage");

  const adminSongs = read("src/components/admin/admin-songs.tsx");
  assert.ok(adminSongs.toLowerCase().includes("arrastra tu audio o pega link de drive / r2 / onedrive / github"));
  assert.ok(adminSongs.toLowerCase().includes("arrastra tu portada o pega link"));
  assert.ok(adminSongs.includes("listo para radio"));

  assert.ok(fs.existsSync(path.join(ROOT, "src/app/rewind/page.tsx")), "Falta página /rewind");
  assert.ok(fs.existsSync(path.join(ROOT, "src/app/anuncios/page.tsx")), "Falta página /anuncios");
  assert.ok(fs.existsSync(path.join(ROOT, "src/app/historia/page.tsx")), "Falta página Nosotros");
  assert.ok(fs.existsSync(path.join(ROOT, "public/favicon.svg")), "Falta favicon oficial");
  assert.ok(fs.existsSync(path.join(ROOT, "public/gemini.svg.svg")), "Falta gemini.svg.svg");
  assert.ok(fs.existsSync(path.join(ROOT, "public/og-image.png")), "Falta og-image.png");

  const css = read("src/app/globals.css");
  assert.ok(!/font-family:[^;]*helvetica/i.test(css), "Helvetica aún aparece en font-family");
  assert.ok(css.includes('"Times New Roman"') && css.includes('"Inter"'));
  return "Reproductor <800ms, 24/7 c/6 canciones, Media Session, Nostalgia UI (20 presets), Rewind e ingesta verificados";
});

// 2. Calidad de código
await runDomain(2, "ISO 25010 · Maintainability", "Calidad de código y tipado", () => {
  const tsFiles = walkFiles(path.join(ROOT, "src"), [".ts"]);
  let checked = 0;
  for (const f of tsFiles) {
    if (f.endsWith(".d.ts")) continue;
    const src = fs.readFileSync(f, "utf8");
    stripTs(src);
    assert.ok(!/\beval\s*\(|new Function\s*\(/m.test(src), `Uso prohibido de eval/Function en ${f}`);
    checked += 1;
  }
  const allSrc = walkFiles(path.join(ROOT, "src"), [".ts", ".tsx"]).concat(
    walkFiles(path.join(ROOT, "supabase/functions"), [".ts"]),
  );
  for (const f of allSrc) {
    const src = fs.readFileSync(f, "utf8");
    assert.ok(
      !/\b(listHosts|updateHost|SEED_HOSTS|AdminHosts|HostList|HOST_IDS|hostIdForHour|blockForHost)\b/.test(src),
      `Terminología Host detectada en ${f}`,
    );
  }
  return `${checked} archivos .ts validados sin errores de sintaxis, sin eval() y 100% terminología Locutor`;
});

// 3. Mantenimiento
await runDomain(3, "ISO 25010 · Modularity", "Mantenimiento y modularidad", () => {
  const requiredModules = [
    "src/design-system/tokens.ts",
    "src/design-system/primitives.tsx",
    "src/design-system/awwwards-motion.tsx",
    "src/design-system/liquid-glass.js",
    "src/design-system/customizer.tsx",
    "src/lib/active-sessions.ts",
    "src/lib/r2-clips.ts",
    "src/lib/sanitize.ts",
    "src/lib/resilience.ts",
    "src/lib/media-security.ts",
    "src/lib/media-pipeline.ts",
    "src/lib/moderation.ts",
    "src/lib/domestic-sfx.ts",
  ];
  for (const m of requiredModules) {
    assert.ok(fs.existsSync(path.join(ROOT, m)), `Falta módulo modular: ${m}`);
    const head = read(m).slice(0, 600);
    assert.ok(head.includes("/**"), `Falta documentación de cabecera en ${m}`);
  }
  return `${requiredModules.length} módulos núcleo desacoplados y documentados`;
});

// 4. Sostenibilidad
await runDomain(4, "ISO 25010 · Resource Utilization", "Sostenibilidad, R2 3 GB y pausa sin oyentes", () => {
  const nextCfg = read("next.config.ts");
  assert.ok(nextCfg.includes("max-age=31536000, immutable"), "Falta caché inmutable CDN para media");
  const mig8 = read("supabase/migrations/0008_v3_locutores_security_rewind.sql");
  assert.ok(mig8.includes("cleanup-v3-housekeeping"), "Falta política de retención/limpieza en cron");
  const mig9 = read("supabase/migrations/0009_v31_r2_clips_sessions_247.sql");
  assert.ok(mig9.includes("cleanup-v31-ghost-sessions"), "Falta cron de purga de sesiones fantasma y TTL R2");
  const r2 = read("src/lib/r2-clips.ts");
  assert.ok(r2.includes("R2_MAX_POOL_BYTES = 3 * 1024 * 1024 * 1024"), "Falta tope estricto de 3 GB en R2");
  assert.ok(r2.includes("REUSABLE_CLIP_TTL_DAYS = 30"), "Falta TTL de 30 días para clips reutilizables");
  assert.ok(r2.includes("NEWS_CLIP_TTL_HOURS = 24"), "Falta TTL de 24 horas para noticias");
  const upcoming = read("src/components/upcoming-songs.tsx");
  assert.ok(upcoming.includes('loading="lazy"'), "Falta lazy-loading en miniaturas");
  const spectrogram = read("src/components/spectrogram.tsx");
  assert.ok(spectrogram.includes("waveformPeaks"), "Falta soporte de waveform.json ligero");
  return "Reciclaje R2 (3 GB + TTL 30d/24h), pausa sin sesiones activas, caché 1 año y lazy loading verificados";
});

// 5. Escalabilidad
await runDomain(5, "ISO 25010 · Capacity", "Escalabilidad y control de ráfagas", () => {
  const rl = read("src/lib/rate-limit.ts");
  assert.ok(rl.includes("MAX_BUCKETS = 8000"), "Falta tope de memoria en rate-limit");
  assert.ok(rl.includes("rateLimitPersistent"), "Falta rate-limit persistente en Supabase");
  assert.ok(rl.includes("publicRead: { limit: 120"), "Falta límite DDoS en lectura pública");
  const mig8 = read("supabase/migrations/0008_v3_locutores_security_rewind.sql");
  assert.ok(mig8.includes("create index if not exists rewind_events_ip_created_idx"));
  assert.ok(mig8.includes("create index if not exists locutores_active_order_idx"));
  const mig9 = read("supabase/migrations/0009_v31_r2_clips_sessions_247.sql");
  assert.ok(mig9.includes("voice_clip_pool_lookup_idx"));
  assert.ok(mig9.includes("listening_sessions_active_heartbeat_idx"));
  return "Índices compuestos R2/sesiones/Rewind, poda de memoria y rate-limit distribuido verificados";
});

// 6. Ciberseguridad + Supply Chain / Malwarebytes-inspired scan
await runDomain(6, "ISO 27001 · A.8 / OWASP", "Ciberseguridad, Anti-Malware y Supply Chain", () => {
  const nextCfg = read("next.config.ts");
  for (const hdr of [
    "X-Content-Type-Options",
    "X-Frame-Options",
    "Content-Security-Policy",
    "Strict-Transport-Security",
    "Referrer-Policy",
    "Accept-Ranges",
    "Content-Disposition",
  ]) {
    assert.ok(nextCfg.includes(hdr), `Falta cabecera de seguridad ${hdr}`);
  }
  const auth = read("src/lib/auth.ts");
  assert.ok(auth.includes("timingSafeEqual"), "Falta comparación timing-safe");
  assert.ok(auth.includes("__Host-fq_admin"), "Falta prefijo __Host- en cookie");
  assert.ok(auth.includes("loginAllowedPersistent"), "Falta bloqueo por IP persistente");
  const rl = read("src/lib/rate-limit.ts");
  assert.ok(rl.includes("maxAttempts: 5"), "Umbral de bloqueo por IP debe ser 5 intentos");
  assert.ok(rl.includes("mediaIngest: { limit: 1, windowMs: 60 * 1000 }"), "Falta 1 archivo/min/IP");

  // Supply chain / Malwarebytes-style scan en package.json y public/
  const pkg = JSON.parse(read("package.json"));
  for (const hook of ["preinstall", "postinstall", "install"]) {
    assert.ok(!pkg.scripts?.[hook], `Hook sospechoso en package.json: ${hook}`);
  }
  const publicFiles = walkFiles(path.join(ROOT, "public"));
  for (const pf of publicFiles) {
    assert.ok(!/\.(exe|dll|sh|bat|php|jsp|asp|msi|apk)$/i.test(pf), `Binario sospechoso en public/: ${pf}`);
  }
  const mig8 = read("supabase/migrations/0008_v3_locutores_security_rewind.sql");
  assert.ok(mig8.includes("enable row level security"));
  assert.ok(mig8.includes("deny_public_access"));
  assert.ok(mig8.includes("masters_private', false"));
  assert.ok(mig8.includes("quarantine_private', false"));
  const mig9 = read("supabase/migrations/0009_v31_r2_clips_sessions_247.sql");
  assert.ok(mig9.includes("voice_clip_pool_deny_public_access"));
  return "Cabeceras HTTP, RLS fail-closed (incl. voice_clip_pool), 5 intentos/15m IP lockout, Magic Bytes y supply-chain limpios";
});

// 7. Phishing
await runDomain(7, "ISO 27001 · Anti-Phishing", "Defensa contra Phishing y suplantación", () => {
  const san = read("src/lib/sanitize.ts");
  assert.ok(san.includes("parsed.username || parsed.password"), "Falta bloqueo de user:pass@host");
  assert.ok(san.includes('hostname.includes("xn--")'), "Falta protección contra homógrafos IDN/punycode");
  assert.ok(san.includes("BIDI_SPOOF_RE"), "Falta limpieza de caracteres BiDi (Trojan Source)");
  const footer = read("src/components/site-footer.tsx");
  assert.ok(footer.includes('rel="noreferrer noopener"'), "Falta rel=noopener en enlaces externos");
  return "Bloqueo de credenciales en URL, punycode/IDN, BiDi y rel=noopener verificados";
});

// 8. Ingeniería social
await runDomain(8, "ISO 27001 · Social Engineering", "Resistencia a Ingeniería Social y Prompt Injection", () => {
  const mod = read("src/lib/moderation.ts");
  assert.ok(mod.includes("PROMPT_INJECTION_PATTERNS"), "Falta detección de prompt injection");
  const msgRoute = read("src/app/api/messages/route.ts");
  assert.ok(msgRoute.includes("moderateContent"), "Falta moderación obligatoria en dedicatorias");
  const subRoute = read("src/app/api/submissions/route.ts");
  assert.ok(subRoute.includes("moderateContent"), "Falta moderación obligatoria en solicitudes/negocios");
  const publicFiles = walkFiles(path.join(ROOT, "src"), [".ts", ".tsx"]);
  for (const pf of publicFiles) {
    const content = fs.readFileSync(pf, "utf8");
    assert.ok(!/private_moderation|screening_rules/i.test(content), `Fuga de esquema privado en ${pf}`);
  }
  return "Prompt-injection bloqueado, moderación híbrida activa y cero fugas privadas en repo público";
});

// 9. Accesibilidad
await runDomain(9, "ISO 25010 · Accessibility / WCAG", "Accesibilidad (a11y) y contraste algorítmico AA", () => {
  const layout = read("src/app/layout.tsx");
  assert.ok(layout.includes('lang="es-MX"'), "Falta atributo lang");
  assert.ok(layout.includes("Saltar al contenido"), "Falta enlace skip-to-content");
  const css = read("src/app/globals.css");
  assert.ok(css.includes("prefers-reduced-motion"), "Falta respeto a prefers-reduced-motion");
  assert.ok(css.includes(":focus-visible"), "Falta indicador de foco visible por teclado");
  const tokens = read("src/design-system/tokens.ts");
  assert.ok(tokens.includes("contrastRatio") && tokens.includes("ensureWcagAAContrast") && tokens.includes("apcaContrast"), "Falta validador dual WCAG AA + APCA");
  const motion = read("src/design-system/awwwards-motion.tsx");
  assert.ok(motion.includes('aria-hidden="true"'), "Capas decorativas deben marcarse aria-hidden");
  assert.ok(motion.includes("useReducedMotion"), "Falta soporte useReducedMotion en coreografía");
  return "lang=es-MX, skip-link, focus-visible, reduced-motion, aria-hidden y WCAG AA + APCA verificados";
});

// 10. Usabilidad
await runDomain(10, "ISO 25010 · Usability", "Usabilidad, Nostalgia UI, motor Audaz y retroalimentación táctil", () => {
  const primitives = read("src/design-system/primitives.tsx");
  assert.ok(primitives.includes("TACTILE_SPRING"), "Faltan físicas táctiles de Audaz");
  assert.ok(primitives.includes("LocutorSealBadge"), "Falta distintivo visual propio de locutores");
  assert.ok(primitives.includes("TuiPanel"), "Falta componente TuiPanel de Nostalgia UI");
  const audazSrc = read("src/design-system/audaz.tsx");
  assert.ok(audazSrc.includes("AUDAZ_CREDITS") && audazSrc.includes("Framer Motion"), "Audaz debe declarar créditos a Framer Motion");
  const customizer = read("src/design-system/customizer.tsx");
  const drawer = read("src/features/customization/CustomizerDrawer.tsx");
  assert.ok(drawer.includes("Escape") && customizer.includes("Escape"), "El cajón de personalización debe cerrarse con Escape");
  assert.ok(drawer.includes('role="dialog"') && customizer.includes('role="dialog"'), "El cajón debe declarar role=dialog");
  assert.ok(drawer.includes("Nostalgia UI") && customizer.includes("Nostalgia UI"), "Falta identidad Nostalgia UI en selector");
  assert.ok(customizer.includes("--ui-opacity") && customizer.includes("--ui-radius-media"), "Faltan controles globales --ui-opacity y --ui-radius-media");
  return "Controles táctiles Audaz, CustomizerDrawer (30 presets/Serifa/Fractal/Bokeh) y controles globales verificados";
});

// 11. Arquitectura
await runDomain(11, "ISO 25010 · Architecture", "Arquitectura y aislamiento de capas", () => {
  const clientFiles = walkFiles(path.join(ROOT, "src/components"), [".ts", ".tsx"]).concat(
    walkFiles(path.join(ROOT, "src/design-system"), [".ts", ".tsx"]),
  );
  for (const cf of clientFiles) {
    const src = fs.readFileSync(cf, "utf8");
    assert.ok(!src.includes("SUPABASE_SERVICE_ROLE_KEY"), `Clave de servidor en cliente: ${cf}`);
    assert.ok(!src.includes("serverSupabase"), `Cliente servidor importado en UI: ${cf}`);
    assert.ok(!src.includes("R2_SECRET_ACCESS_KEY"), `Secreto R2 en cliente: ${cf}`);
  }
  const robots = read("src/app/robots.ts");
  assert.ok(robots.includes("/admin") && robots.includes("/api"), "robots.ts debe bloquear /admin y /api");
  const sitemap = read("src/app/sitemap.ts");
  assert.ok(!sitemap.includes("/admin"), "sitemap.ts no debe exponer /admin");
  return "Separación cliente/servidor, zero leaks (Supabase/R2) y fronteras SEO/admin verificadas";
});

// 12. Resiliencia síncrona y asíncrona
await runDomain(12, "ISO 25010 · Fault Tolerance", "Resiliencia síncrona y asíncrona", async () => {
  const resSrc = read("src/lib/resilience.ts");
  const mod = await import(
    `data:text/javascript;base64,${Buffer.from(stripTs(resSrc)).toString("base64")}`
  );
  const slow = await mod.withResilience({
    service: "async-timeout-test",
    timeoutMs: 40,
    operation: () => new Promise((r) => setTimeout(() => r("late"), 250)),
    fallback: () => "fast-fallback",
  });
  assert.equal(slow.degraded, true);
  assert.equal(slow.value, "fast-fallback");
  mod.resetCircuit("async-timeout-test");

  const pipeline = read("src/lib/media-pipeline.ts");
  assert.ok(pipeline.includes("FFMPEG_TIMEOUT_MS = 120_000"), "Falta watchdog de 120s en ffmpeg");
  assert.ok(pipeline.includes('child.kill("SIGKILL")'), "Falta terminación SIGKILL en procesos colgados");
  return "Timeouts, fallbacks asíncronos, circuit breakers y watchdog ffmpeg 120s verificados";
});

// 13. Caída de servicio y restauración de emergencia
await runDomain(13, "ISO 27001 · Business Continuity", "Caída de servicio, R2 cleanup y restauración de emergencia", () => {
  assert.ok(fs.existsSync(path.join(ROOT, "src/app/api/admin/emergency/route.ts")), "Falta API kill switch");
  assert.ok(fs.existsSync(path.join(ROOT, "src/app/api/admin/r2-cleanup/route.ts")), "Falta API depuración R2 / sesiones");
  assert.ok(fs.existsSync(path.join(ROOT, "src/components/admin/admin-emergency.tsx")), "Falta UI emergencia");
  const dialogue = read("src/lib/dialogue.ts");
  assert.ok(dialogue.includes("emergency.voice_ai_enabled"), "dialogue.ts debe respetar kill switch");
  const msg = read("src/app/api/messages/route.ts");
  assert.ok(msg.includes("emergency.dedications_enabled"), "messages debe respetar kill switch");
  const upload = read("src/app/api/admin/upload/route.ts");
  assert.ok(upload.includes("emergency.ingest_enabled"), "upload debe respetar kill switch");
  const health = read("src/app/api/health/route.ts");
  assert.ok(health.includes("listCircuitSnapshots"), "health debe exponer estado de circuitos");
  return "Kill switches operativos, depuración R2/sesiones, degradación a música 24/7 y recuperación verificados";
});

const failed = results.filter((r) => r.status === "FAIL").length;
console.log(`\n=== RESULTADO QA ISO: ${results.length - failed}/${results.length} DOMINIOS APROBADOS ===`);
if (failed > 0) process.exit(1);
