# Política de Seguridad de Behemoth

Behemoth es un programa de pruebas, calidad y seguridad para repositorios web (escáner anti-malware / anti-SSRF / supply-chain, runner QA ISO/IEC 25010 & 27001, benchmark multimedia y plantillas CI). Esta política aplica al propio repositorio `Lott-Campuzano/behemoth`.

## Versiones soportadas

| Versión | Soporte |
|---|---|
| `main` (Node.js `>= 22.18.0`) | Sí |
| Versiones anteriores de Node.js | No: las pruebas de contrato usan ejecución directa de `.ts` (type stripping habilitado por defecto desde Node.js 22.18 / 23.6) |

## Cómo reportar una vulnerabilidad

- **No abras un issue público** para vulnerabilidades explotables.
- Usa el reporte privado de GitHub: pestaña **Security → Report a vulnerability** en `https://github.com/Lott-Campuzano/behemoth/security/advisories/new`.
- Incluye versión/commit afectado, sistema operativo y Node.js, pasos mínimos para reproducir, impacto esperado y, si es posible, una prueba de regresión.
- Tiempo de respuesta objetivo: acuse de recibo en 72 h y evaluación inicial en 7 días naturales.

## Alcance (superficie de ataque)

- `bin/scan-malware.mjs`: detección de magic bytes, polyglots, payloads activos en HTML/SVG/XML, dobles extensiones, Anti-SSRF (IPv4/IPv6) y supply-chain.
- `bin/run-qa.mjs`: ejecución de suites del proyecto objetivo (`scripts/qa-suite.mjs`, `scripts/unit-tests.mjs`) y generación del reporte JSON.
- `bin/run-media-benchmark.mjs`: servidor HTTP efímero en `127.0.0.1` para medir arranque de audio/imagen.
- `templates/`: plantillas de CI y CodeRabbit; no contienen credenciales.

## Garantías y límites conocidos

- El escáner es una capa de defensa adicional, no un antivirus completo: no sustituye revisión humana, SAST, SCA ni auditoría de dependencias.
- No se almacenan secretos ni credenciales en el repositorio; los workflows declaran `permissions: contents: read` por defecto.
- Las URLs de laboratorio o intranet se bloquean por diseño (Anti-SSRF); si necesitas probar contra un host local, hazlo con una prueba aislada y no desactives la comprobación en producción.

## Pruebas de seguridad

```bash
node bin/scan-malware.mjs --self-test
node --test tests/scanner-hardening.test.mjs tests/qa-runner.test.mjs
node bin/run-qa.mjs --target .
```

## Licencia

MIT — Lott-Campuzano.
