import { readFile, writeFile } from "node:fs/promises";
const file = new URL("../src/data/catalog.json", import.meta.url);
const catalog = JSON.parse(await readFile(file, "utf8"));
const urls = new Map();
for (const a of catalog.assets) {
  if (a.media?.poster) urls.set(a.media.poster, []);
  if (a.media?.sample?.url) urls.set(a.media.sample.url, []);
}
const queue = [...urls.keys()];
const result = new Map();
async function check(url) {
  try {
    const r = await fetch(url, { method: "GET", redirect: "follow", signal: AbortSignal.timeout(20000), headers: { "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/122 Safari/537.36", Range: "bytes=0-8" } });
    const type = r.headers.get("content-type") || "";
    result.set(url, { status: r.status, type });
  } catch (e) { result.set(url, { status: 0, type: String(e.name) }); }
}
async function worker() { while (queue.length) await check(queue.shift()); }
await Promise.all(Array.from({length: 10}, worker));
const bad = [];
for (const [url, r] of result) if (r.status !== 200 && r.status !== 206) bad.push({url, ...r});
console.log("checked", result.size, "bad", bad.length);
for (const b of bad) console.log(b.status, b.type, b.url);
