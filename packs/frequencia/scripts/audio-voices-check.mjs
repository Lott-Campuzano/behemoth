#!/usr/bin/env node
/**
 * Prueba de audio REAL con las 4 voces de ElevenLabs de los locutores.
 *
 * Por que: las pruebas anteriores solo revisaban codigo; nada comprobaba que una voz
 * generada y empalmada en una transicion no sonara rota o "de ardilla".
 * Como: pide una frase corta por cada voz, valida el MP3 (44.1 kHz, frames, duracion),
 * empalma pares de voces con pausa 0 y negativa y comprueba que no se pierden frames
 * ni cambia la frecuencia de muestreo.
 * Cuando: workflow "audio-voices-check" (manual y antes de cada release) con el secreto
 * ELEVENLABS_API_KEY. Sin llave (p. ej. entornos sin red) se omite con codigo 0 y aviso.
 */
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { stripTypeScriptTypes } from "node:module";

const KEY = process.env.ELEVENLABS_API_KEY;
if (!KEY) {
  console.log("[SKIP] Sin ELEVENLABS_API_KEY: prueba de voces omitida.");
  process.exit(0);
}

async function loadTs(rel) {
  const src = fs.readFileSync(path.join(process.cwd(), rel), "utf8");
  const js = stripTypeScriptTypes(src, { mode: "transform" });
  return import(`data:text/javascript;base64,${Buffer.from(js).toString("base64")}`);
}
const stitch = await loadTs("src/lib/audio-stitch.ts");

// Los IDs de voz son identificadores publicos de ElevenLabs (no son secretos).
const VOICES = {
  jai: "y2ijeTfmnXjzheHO6zeN",
  bry: "OtF58elj2iMY1g7x8min",
  xander: "DztwMme0Y3ValLL6YsYN",
  sari: "Wie9IQJjZYrtryZrCVtA",
};
const LINES = {
  jai: "Hola, soy Jai. Ahora viene una rola que me encanta, quédense para escucharla completa.",
  bry: "Aquí Bry, un abrazo a todos los que nos escuchan desde casa. ¡Vamos con más música!",
  xander: "Soy Xander. Les cuento algo curioso de los videojuegos antes de seguir con la siguiente canción.",
  sari: "Qué tal, soy Sari. Prepárense un cafecito, que la siguiente canción está buenísima.",
};

const clips = {};
let failed = 0;
async function check(name, fn) {
  try {
    await fn();
    console.log(`  [PASS] ${name}`);
  } catch (e) {
    failed += 1;
    console.error(`  [FAIL] ${name}\n         ${e instanceof Error ? e.message : e}`);
  }
}

for (const [who, id] of Object.entries(VOICES)) {
  await check(`Voz de ${who}: MP3 válido 44.1 kHz y duración razonable`, async () => {
    const res = await fetch(`https://api.elevenlabs.io/v1/text-to-speech/${id}?output_format=mp3_44100_128`, {
      method: "POST",
      headers: { "xi-api-key": KEY, "content-type": "application/json" },
      body: JSON.stringify({
        text: LINES[who],
        model_id: process.env.ELEVENLABS_MODEL || "eleven_multilingual_v2",
        voice_settings: { stability: 0.55, similarity_boost: 0.75, style: 0.1 },
      }),
    });
    assert.equal(res.status, 200, `HTTP ${res.status} (voz ${who})`);
    const bytes = new Uint8Array(await res.arrayBuffer());
    const info = stitch.inspectMp3Stream(bytes);
    assert.deepEqual(info.sampleRates, [44100], `sample rate ${info.sampleRates}`);
    assert.ok(info.frameCount > 50, `muy pocos frames: ${info.frameCount}`);
    assert.ok(info.durationSec > 2 && info.durationSec < 20, `duración rara: ${info.durationSec}s`);
    clips[who] = { bytes, info };
  });
}

const order = ["jai", "bry", "xander", "sari"].filter((k) => clips[k]);
for (let i = 0; i < order.length; i += 1) {
  const a = order[i];
  const b = order[(i + 1) % order.length];
  if (a === b) continue;
  for (const pauseMs of [0, -350, 220]) {
    await check(`Transición ${a} → ${b} con pausa ${pauseMs} ms`, () => {
      const out = stitch.stitchMp3([
        { bytes: clips[a].bytes, pauseMs: 0 },
        { bytes: clips[b].bytes, pauseMs },
      ]);
      const info = stitch.inspectMp3Stream(out);
      assert.deepEqual(info.sampleRates, [44100], "cambió la frecuencia de muestreo (voz de ardilla)");
      assert.deepEqual(info.channelCounts, clips[a].info.channelCounts, "cambió el número de canales");
      const minFrames = clips[a].info.frameCount + clips[b].info.frameCount - 6;
      assert.ok(info.frameCount >= minFrames, `se perdieron frames: ${info.frameCount} < ${minFrames}`);
      assert.ok(info.durationSec >= clips[a].info.durationSec + clips[b].info.durationSec - 0.3, "audio recortado");
    });
  }
}

console.log(failed ? `\n${failed} pruebas de voz FALLARON` : "\nVoces y transiciones OK");
process.exit(failed ? 1 : 0);
