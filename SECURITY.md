# Política de Seguridad de Behemoth

Behemoth es un CLI de pruebas, calidad y seguridad escrito en Rust (solo biblioteca estándar, sin crates externos) para proyectos en Windows, Linux y macOS. Incluye escáner anti-malware / anti-SSRF / supply-chain, auditoría HTML, detección de secretos, runner QA ISO/IEC 25010 & 27001, benchmark multimedia, room de pruebas local o Docker y plantillas CI. Esta política aplica al repositorio `Lott-Campuzano/behemoth`.

## Versiones soportadas

| Versión | Soporte |
|---|---|
| `20.12.2026` / rama `main` | Sí |
| Ramas de desarrollo (`test` y ramas de trabajo) | Sujeto a revisión antes de fusionar |
| Versiones anteriores a `20.12.2026` | No |

- El binario Rust (`src/`) se compila con Rust `>= 1.82` y no tiene dependencias externas de crates (`Cargo.toml` sin `[dependencies]`).
- Los scripts heredados `bin/*.mjs` y las pruebas de contrato requieren Node.js `>= 22.18.0` (ejecución directa de `.ts`).

## Cómo reportar una vulnerabilidad

- **No abras un issue público** para vulnerabilidades explotables.
- Usa el reporte privado de GitHub: pestaña **Security → Report a vulnerability** en `https://github.com/Lott-Campuzano/behemoth/security/advisories/new`.
- Incluye versión/commit afectado, sistema operativo, pasos mínimos para reproducir, impacto esperado y, si es posible, una prueba de regresión.
- Tiempo de respuesta objetivo: acuse de recibo en 72 h y evaluación inicial en 7 días naturales.

## Alcance (superficie de ataque)

- `src/scanner.rs`, `src/secrets.rs`, `src/html_audit.rs`: análisis estático de archivos y del directorio público (Magic Bytes, polyglots, payloads activos, dobles extensiones, hooks `npm`, Anti-SSRF IPv4/IPv6, secretos, enlaces locales y atributos HTML peligrosos).
- `src/exec.rs`, `src/plan.rs`, `src/runner.rs`: selección y ejecución de las pruebas nativas, las del proyecto y los comandos de perfiles personalizados; fail-fast, reportes y `-stop`/`-fix`/`-restart`.
- `src/room.rs`, `src/unbox.rs`: configuración de la room (`.behemoth/room.json`), generación del Dockerfile, ejecución de `docker build`/`run` y preparación del entorno con `-unbox`.
- `src/context.rs`, `src/history.rs`: generación de IDs de log, contexto de trazabilidad, copia global protegida e historial confinado a `<proyecto>/.behemoth/logs/`.
- `src/ai.rs`: detección de agentes de IA y buzón local de alertas.
- `src/project_ctx.rs`: resolución de qué es un proyecto y rechazo de comandos de ejecución fuera de él.
- `src/profiles.rs`, `src/profiles_cli.rs`: perfil incorporado `generic` (sin pruebas de proyectos concretos) y perfiles personalizados en `~/.behemoth/profiles.json`; sus comandos se ejecutan con el runtime del proyecto auditado.
- `bin/scan-malware.mjs`, `bin/run-qa.mjs`, `bin/run-media-benchmark.mjs`: CLIs heredados.
- `templates/` y workflows CI: plantillas de compuerta, auto-merge y CodeRabbit; no contienen credenciales.

## Garantías y límites conocidos

- El escáner es una capa de defensa adicional, no un antivirus completo: no sustituye revisión humana, SAST, SCA ni auditoría de dependencias.
- No se almacenan secretos ni credenciales en el repositorio; los workflows declaran permisos mínimos por defecto y el auto-merge solo se ejecuta tras todas las pruebas en verde.
- Las URLs de laboratorio o intranet se bloquean por diseño (Anti-SSRF); para probar contra un host local debe usarse una prueba aislada y no desactivar la comprobación en producción.
- Los logs se guardan en `<proyecto>/.behemoth/logs/` y en la carpeta global `<Documentos>/Behemoth/logs/` con permisos restringidos (solo root/sudo/administrador en el equipo). `behemoth -history` no puede leer la carpeta global ni logs de otros proyectos, y rechaza rutas con `..` o fuera de la carpeta de logs del proyecto.
- Las variables y rutas de la room se validan antes de usarse (nombre de contenedor, imagen, paquetes `apt`, claves de entorno, puertos y montajes). Los argumentos adicionales de `docker run` solo pueden añadirse desde `behemoth -room` dentro de un proyecto real y quedan registrados en `.behemoth/room.json`.
- `behemoth -stop` detiene únicamente los procesos de prueba y contenedores identificados por Behemoth; no modifica ni borra archivos del proyecto auditado.
- El protocolo de alertas de IA es local (archivos en `.behemoth/ai/` o en la carpeta de estado del usuario fuera de un proyecto); en CI se desactiva automáticamente.
- Los comandos declarados en perfiles personalizados se ejecutan con los permisos del usuario que invoca Behemoth; el usuario debe revisar los comandos que añade a sus perfiles.

## Pruebas de seguridad

```bash
# Suite Rust (48+ pruebas unitarias)
cargo test

# Pruebas de contrato y regresiones heredadas
npm test
node bin/scan-malware.mjs --self-test
node --test tests/scanner-hardening.test.mjs tests/qa-runner.test.mjs

# Programa completo de Behemoth sobre el propio repositorio
BEHEMOTH_ROOM_MODE=local behemoth -start --no-server
behemoth -start --plan
behemoth -unbox --status
```

## Licencia

MIT — Lott-Campuzano.
