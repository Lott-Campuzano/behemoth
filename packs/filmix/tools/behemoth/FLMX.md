# Behemoth en FLMX

Copia vendorizada de [`Lott-Campuzano/behemoth`](https://github.com/Lott-Campuzano/behemoth)
(MIT, autor Lott-Campuzano), fijada en el commit
`fd88654982c18d4e3195d7fc94d96a0d453c61d8`.

Behemoth es el programa de pruebas, calidad y seguridad del ecosistema de
Lott-Campuzano. FLMX lo usa como compuerta de la rama `test`:

| Pieza | Uso en FLMX |
| --- | --- |
| `bin/run-qa.mjs --target .` | 13 dominios ISO/IEC 25010 y 27001 + escaneo supply-chain + `scripts/qa-suite.mjs` + `scripts/unit-tests.mjs` |
| `bin/scan-malware.mjs --target .` | Anti-malware, doble extensión, ejecutables y hooks peligrosos |
| `bin/scan-malware.mjs --self-test` | Autoverificación de Magic Bytes, Anti-SSRF y doble extensión |
| `tests/behemoth-contract.test.ts` | Contrato offline de la copia vendorizada |
| `checklists/ISO-25010-27001.md` | Matriz de referencia ISO |
| `templates/` | Plantillas originales de Behemoth (la adaptación de FLMX vive en `.github/workflows/test-gate.yml` y `.coderabbit.yaml`) |

## Adaptación a FLMX

- La suite E2E original de `tests/*.spec.ts` está escrita para la interfaz de La
  Freqüencia / Nostalgia UI. Se conserva sin cambios dentro de `tools/behemoth/` como
  referencia de Behemoth; la suite E2E adaptada a FLMX vive en `tests/e2e/` y se ejecuta
  con `playwright.config.ts` de la raíz (multi-pantalla 1440/768/375, contraste dual
  WCAG 2.1 AA + APCA, teclado, diálogos y cero overflow).
- La suite específica de FLMX para los 13 dominios vive en `scripts/qa-suite.mjs` y las
  pruebas unitarias de negocio/seguridad en `scripts/unit-tests.mjs`. Behemoth las
  ejecuta automáticamente al pasar `--target .`.
- El benchmark multimedia `<800 ms` (`bin/run-media-benchmark.mjs`) aplica al pipeline de
  audio de La Freqüencia; FLMX es un sitio estático sin pipeline de audio, así que no se
  ejecuta en la compuerta. El presupuesto de arranque de FLMX se comprueba en
  `scripts/qa-suite.mjs` (dominio 1).

## Parche local

`bin/scan-malware.mjs`: la guarda de entrada usaba `file://${process.argv[1]}`, que no
coincide con `import.meta.url` en Windows. Se sustituyó por
`pathToFileURL(process.argv[1]).href` para que el CLI y `--self-test` funcionen igual en
Windows, Linux y macOS. No cambia ninguna regla de detección.

## Uso

```bash
npm run behemoth:verify   # contrato + self-test del escáner
npm run behemoth:scan     # escaneo del repositorio
npm run behemoth:qa       # 13 dominios + unit tests + qa-suite (requiere build)
npm run test:e2e          # Playwright E2E adaptado a FLMX
npm test                  # compuerta completa
```

Licencia MIT original en `tools/behemoth/LICENSE`.
