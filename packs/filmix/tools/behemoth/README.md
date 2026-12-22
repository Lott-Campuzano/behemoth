# Behemoth (`@lott-campuzano/behemoth`)

**Behemoth** es el programa **único y unificado** de pruebas, calidad y seguridad de **La Freqüencia** *(fusiona la suite original de Seguridad & Calidad ISO `frequencia-security-qa` con la suite Playwright E2E y contraste WCAG/APCA)*:

- **Playwright E2E multi-pantalla** (`1440px`, `768px`, `375px`)
- **Contraste dual WCAG 2.1 AA (`>= 4.5:1`) + APCA (`|Lc| >= 60`)** y modo seguridad Pigmento
- **Verificación de controles globales** (`--ui-opacity`, `--ui-radius`, `--ui-radius-media`, `data-font-preset` independiente de `data-theme`, 30 presets, Fractal y Bokeh)
- **13 dominios ISO/IEC 25010 & ISO/IEC 27001**
- **Escáner Anti-Malware, Magic Bytes, Anti-SSRF y Supply-Chain** (`behemoth-malware-scan` / `fq-malware-scan`)
- **Benchmark real multimedia `<800 ms`** con `ffmpeg` (`behemoth-media-bench` / `fq-media-bench`)
- **Plantillas CI / CodeRabbit** (`templates/test-gate.yml` y `templates/.coderabbit.yaml`)

> **Regla estricta de versionado:** `behemoth` es independiente y **no hereda la numeración de versiones ni releases de La Freqüencia**.

---

## Instalación con Wrench

```bash
wrench install behemoth
```

---

## Estructura unificada

```text
behemoth/
├── bin/
│   ├── run-qa.mjs              # CLI `behemoth-qa` / `fq-qa`: 13 dominios ISO + escaneo supply-chain
│   ├── scan-malware.mjs        # CLI `behemoth-malware-scan` / `fq-malware-scan`: Magic Bytes, Anti-SSRF, doble extensión y hooks npm
│   └── run-media-benchmark.mjs # CLI `behemoth-media-bench` / `fq-media-bench`: benchmark ffmpeg (<800 ms)
├── checklists/
│   └── ISO-25010-27001.md      # Matriz de cumplimiento ISO/IEC 25010 & 27001 y política 0 CVE
├── templates/
│   ├── .coderabbit.yaml        # Reglas de revisión automatizada de PRs con CodeRabbit
│   └── test-gate.yml           # Workflow GitHub Actions de compuerta obligatoria en rama `test`
├── tests/
│   ├── customizer-globals.spec.ts # E2E: 30 presets, --ui-opacity, --ui-radius*, Serifa, Fractal, Bokeh
│   ├── a11y-contrast.spec.ts      # E2E: contraste real WCAG AA + APCA, Pigmento, Escape, cero overflow
│   └── behemoth-contract.test.ts  # Verificación offline de contratos, CLI ISO y aislamiento de versiones
└── playwright.config.ts        # Proyectos desktop-1440, tablet-768 y mobile-375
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
# Verificación offline completa (contratos Behemoth + autoverificación Anti-Malware/Magic Bytes/SSRF)
npm test

# Auditar un repositorio local con los 13 dominios ISO + supply-chain
node bin/run-qa.mjs --target ../frequencia --json reporte-iso.json

# Escanear un archivo o URL contra malware/Magic Bytes/SSRF
node bin/scan-malware.mjs --file /ruta/al/archivo.mp3
node bin/scan-malware.mjs --url "https://raw.githubusercontent.com/Lott-Campuzano/frequencia/main/README.md"

# Benchmark real multimedia (<800 ms) con ffmpeg instalado
node bin/run-media-benchmark.mjs

# Suite Playwright E2E multi-pantalla + WCAG/APCA contra La Freqüencia en ejecución
BASE_URL=http://127.0.0.1:3000 npm run test:e2e
```

---

## Ecosistema conectado

- **Estación principal:** [`Lott-Campuzano/frequencia`](https://github.com/Lott-Campuzano/frequencia)
- **Sistema de diseño:** [`Lott-Campuzano/nostalgia-ui`](https://github.com/Lott-Campuzano/nostalgia-ui)
- **Instalador CLI:** [`Lott-Campuzano/wrench`](https://github.com/Lott-Campuzano/wrench)

## Licencia

MIT — Lott-Campuzano.
