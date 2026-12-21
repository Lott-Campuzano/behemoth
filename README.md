# Behemoth (`@lott-campuzano/behemoth`)

**Behemoth** es el programa **único y unificado** de pruebas, calidad y seguridad de **La Freqüencia** *(fusiona la suite original de Seguridad & Calidad ISO `frequencia-security-qa` con la suite Playwright E2E y contraste WCAG/APCA)*:

- **Playwright E2E multi-pantalla** (`1440px`, `768px`, `375px`)
- **Contraste dual WCAG 2.1 AA (`>= 4.5:1`) + APCA (`|Lc| >= 60`)** y modo seguridad Pigmento
- **Verificación de controles globales** (`--ui-opacity`, `--ui-radius`, `--ui-radius-media`, `data-font-preset` independiente de `data-theme`, 30 presets, Fractal y Bokeh)
- **13 dominios ISO/IEC 25010 & ISO/IEC 27001**
- **Escáner Anti-Malware, Magic Bytes, Anti-SSRF y Supply-Chain** (`behemoth-malware-scan` / `fq-malware-scan`)
- **Benchmark multimedia `<800 ms`** con `ffmpeg` (`behemoth-media-bench` / `fq-media-bench`)
- **Plantillas CI / CodeRabbit** (`templates/test-gate.yml` y `templates/.coderabbit.yaml`)
- **CI en matriz** Ubuntu + Windows y Node.js 22 + 24 (`.github/workflows/ci.yml`)

> **Regla estricta de versionado:** `behemoth` es independiente y **no hereda la numeración de versiones ni releases de La Freqüencia**.

> **Requisito de Node.js:** `>= 22.18.0` (la prueba de contrato ejecuta `.ts` directamente; el type stripping está habilitado por defecto desde Node.js 22.18 / 23.6).

---

## Instalación con Wrench

```bash
wrench install behemoth
```

---

## Estructura unificada

```text
behemoth/
├── .github/workflows/
│   └── ci.yml                      # Matriz Ubuntu/Windows · Node 22/24: self-test, regresiones y run-qa
├── .coderabbit.yaml                # Reglas de revisión automatizada del propio repositorio
├── SECURITY.md                     # Política de reporte de vulnerabilidades y alcance
├── bin/
│   ├── run-qa.mjs                  # CLI `behemoth-qa` / `fq-qa`: 13 dominios ISO + escaneo supply-chain
│   ├── scan-malware.mjs            # CLI `behemoth-malware-scan` / `fq-malware-scan`: Magic Bytes, Anti-SSRF, doble extensión y hooks npm
│   └── run-media-benchmark.mjs     # CLI `behemoth-media-bench` / `fq-media-bench`: benchmark ffmpeg (<800 ms)
├── checklists/
│   └── ISO-25010-27001.md          # Matriz de cumplimiento ISO/IEC 25010 & 27001 y política 0 CVE
├── templates/
│   ├── .coderabbit.yaml            # Reglas de revisión automatizada de PRs con CodeRabbit
│   └── test-gate.yml               # Workflow GitHub Actions de compuerta obligatoria en rama `test`
├── tests/
│   ├── customizer-globals.spec.ts  # E2E: 30 presets, --ui-opacity, --ui-radius*, Serifa, Fractal, Bokeh
│   ├── a11y-contrast.spec.ts       # E2E: contraste real WCAG AA + APCA, Pigmento, Escape, cero overflow
│   ├── behemoth-contract.test.ts   # Verificación offline de contratos, CLI ISO y aislamiento de versiones
│   ├── scanner-hardening.test.mjs  # Regresiones: CLI portable, polyglots, SSRF IPv6, supply-chain, dobles extensiones
│   └── qa-runner.test.mjs          # Regresiones: captura de fallos en run-qa y cierre del servidor del benchmark
└── playwright.config.ts            # Proyectos desktop-1440, tablet-768 y mobile-375
```

---

## Los 13 dominios ISO/IEC 25010 & 27001

1. **Experiencia de usuario (UX)** — arranque `<800 ms`, continuidad en segundo plano, flujos clave.
2. **Calidad de código** — tipado estricto, cero `eval()`, linting y consistencia terminológica.
3. **Mantenimiento** — modularidad, documentación clara en código y bajo acoplamiento.
4. **Sostenibilidad** — caché inmutable, `loading="lazy"`, retención y eficiencia de recursos.
5. **Escalabilidad** — control de ráfagas, límites de memoria e índices compuestos.
6. **Ciberseguridad** — XSS, SQLi, RLS estricto, bloqueo por IP, Magic Bytes, cuarentena, Anti-SSRF, cabeceras HTTP y supply chain.
7. **Phishing** — rechazo de `user:pass@host`, homógrafos IDN/punycode (`xn--`), caracteres BiDi (Trojan Source) y `rel="noreferrer noopener"`.
8. **Ingeniería social** — resistencia a *prompt injection*, moderación híbrida y cero exposición de reglas internas en código público.
9. **Accesibilidad** — WCAG AA + APCA, `lang`, *skip-link*, foco visible y `prefers-reduced-motion`.
10. **Usabilidad** — retroalimentación clara, navegación por teclado (`Escape`) y prevención de errores.
11. **Arquitectura** — aislamiento cliente/servidor, fronteras SEO (`/admin` y `/api` excluidos).
12. **Resiliencia síncrona y asíncrona** — *timeouts*, *circuit breakers*, degradación elegante y watchdog de `120 s` en procesos `ffmpeg`.
13. **Caída de servicio y restauración de emergencia** — *kill switches*, `/api/health` y recuperación/rollback sin pérdida de datos.

---

## Ejecución rápida

```bash
# Verificación offline completa (contratos + autoverificación + regresiones)
npm test

# Solo regresiones del escáner, QA runner y benchmark
npm run test:regressions

# Auditar un repositorio local con los 13 dominios ISO + supply-chain
node bin/run-qa.mjs --target ../frequencia --json reporte-iso.json

# Escanear un archivo o URL contra malware/Magic Bytes/SSRF
node bin/scan-malware.mjs --file /ruta/al/archivo.mp3
node bin/scan-malware.mjs --url "https://raw.githubusercontent.com/Lott-Campuzano/frequencia/main/README.md"

# Benchmark multimedia (<800 ms) con ffmpeg instalado
node bin/run-media-benchmark.mjs

# Suite Playwright E2E multi-pantalla + WCAG/APCA contra La Freqüencia en ejecución
BASE_URL=http://127.0.0.1:3000 npm run test:e2e
```

---

## Reglas del escáner y del runner QA

### `bin/scan-malware.mjs`

- **CLI portable (Windows, macOS, Linux):** la detección de ejecución directa usa `pathToFileURL(fs.realpathSync(process.argv[1]))`. Antes se comparaba contra `` `file://${process.argv[1]}` ``, que en Windows nunca coincide (`file://C:\...`), por lo que el CLI salía con código `0` sin ejecutar nada (falso verde). Ahora `--self-test`, `--file`, `--url` y `--target` devuelven códigos de salida reales.
- **Magic Bytes y polyglots:** los prefijos de texto activo se comparan sin distinguir mayúsculas (`<!DOCTYPE`, `<HTML`, `<SCRIPT`, `<?PHP`, `<svg`…) y se busca cualquier payload activo (`<script`, `<iframe`, `<object`, `<embed`, `<svg`, `<?php`, `javascript:`, `vbscript:`, `<!doctype html`) en todo el archivo, de modo que un JPG/PNG/GIF/PDF con `<script>` o `<?php` añadido al final se rechaza. Se reconocen `GIF87a` y `GIF89a`.
- **Supply-chain en `public/`:** se recorren todos los `.svg`, `.xml`, `.xhtml`, `.html` y `.htm` del directorio público (antes solo se miraban `public/favicon.svg` y `public/gemini.svg.svg`). En HTML solo se permite `<script src="relativo-local"></script>` vacío; se bloquean scripts inline/remotos, `javascript:`/`vbscript:`, manejadores `on*=`, `<iframe>/<object>/<embed>` y `<foreignObject>` en SVG/XML.
- **Doble extensión:** `track.mp3.exe`, `cover.jpg.html` o `evil.exe.txt` se marcan; `jquery.min.js`, `site.config.js` o `archive.tar.gz` ya no son falsos positivos.
- **Anti-SSRF:** bloquea IPv4 privadas, loopback, link-local (incluido `169.254.169.254`), CGNAT, rangos de benchmark y documentación; IPv6 `::1`, ULA `fc00::/7`, link-local `fe80::/10`, multicast, IPv4-compatible/mapeada (`[::ffff:127.0.0.1]`), 6to4 y NAT64 con IPv4 interna embebida; `localhost.`, `.localhost`, `.local`, `.internal`, `.home.arpa`, hosts de una sola etiqueta, `xn--`, credenciales en la URL y formas numéricas/hexadecimales de IPv4.

### `bin/run-qa.mjs`

- Ejecuta `scripts/qa-suite.mjs` y `scripts/unit-tests.mjs` del proyecto objetivo con `spawnSync`, capturando salida, código de salida y duración.
- El reporte JSON incluye `summary` (`total`, `passed`, `failed`) y, para cada suite, `exitCode`, `signal`, `durationMs` y `outputTail` (últimos 4000 caracteres de stdout/stderr) cuando falla, para saber qué rompió la compuerta sin volver a ejecutar a ciegas.
- El propio repositorio trae `SECURITY.md` y `.coderabbit.yaml`, por lo que `node bin/run-qa.mjs --target .` se aprueba a sí mismo.

### `bin/run-media-benchmark.mjs`

- El servidor HTTP local efímero se cierra siempre en `finally` (con `closeAllConnections`) aunque `fetch` falle; antes quedaba abierto y colgaba el proceso.
- `localBeforeMs`/`localAfterMs` miden una petición real por loopback (disco + servidor local + fetch). `net4GBeforeMs`/`net4GAfterMs` son una **estimación** a 10 Mbps más el costo de procesamiento; no son una medición de red real.
- El caso de Google Drive solo descarga un archivo real si se define `BENCHMARK_GDRIVE_URL`; si no, usa un WAV de muestra y el reporte lo marca con `driveSource: "local-sample"` y el caso como `(simulado)`.

---

## Ecosistema conectado

- **Estación principal:** [`Lott-Campuzano/frequencia`](https://github.com/Lott-Campuzano/frequencia)
- **Sistema de diseño:** [`Lott-Campuzano/nostalgia-ui`](https://github.com/Lott-Campuzano/nostalgia-ui)
- **Instalador CLI:** [`Lott-Campuzano/wrench`](https://github.com/Lott-Campuzano/wrench)

## Licencia

MIT — Lott-Campuzano.
