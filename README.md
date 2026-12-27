<div align="center">

<img src="docs/icon.svg" alt="Behemoth" width="96" />

# Behemoth (`@lott-campuzano/behemoth`)

**A zero-crate Rust QA CLI, because someone had to stop `node_modules` from eating the whole SSD.**  
Runs Playwright E2E, dual WCAG/APCA contrast checks, and 13 domains of ISO/IEC 25010 & 27001 audits in local or Docker test rooms.

[![Docs](https://img.shields.io/badge/Docs-GitHub%20Pages-0ea5e9?style=flat-square&logo=githubpages&logoColor=white)](https://lott-campuzano.github.io/behemoth/)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B%20(std--only)-F97316?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Crates](https://img.shields.io/badge/External%20Crates-0-22c55e?style=flat-square)](#)
[![OS](https://img.shields.io/badge/OS-Windows%20%7C%20Linux%20%7C%20macOS-111827?style=flat-square)](#)
[![License](https://img.shields.io/badge/License-MIT-22c55e?style=flat-square)](LICENSE)

[English](#english) · [Español](#español) · [Web Docs](https://lott-campuzano.github.io/behemoth/)

</div>

---

<a id="english"></a>

## English

### What it actually does

**Behemoth** is written in **pure Rust standard library** (literally zero external crates). It works on **Windows, Linux, and macOS** and plays nice with **GitHub, GitLab, and Bitbucket** repos.

Drop into any project folder and run `behemoth -start`: it figures out your stack, spins up an isolated test *room* (local or Docker), picks the checks that make sense, runs them **fail-fast** while explaining *why* each check matters, and saves a traceable log plus JSON/CI summaries. It ships with a built-in `generic` test profile for any kind of app, and lets you create, edit, and delete custom profiles with `behemoth -program profile`.

- **Website & docs:** <https://lott-campuzano.github.io/behemoth/> (static HTML, CSS, and JS in `docs/`).
- **Version:** `20.12.2026` (uses its own versioning; does not inherit `3.*` versions from other projects).
- **Build requirement:** Rust `>= 1.82` (Node.js, Python, git, Cargo, or Docker are only touched if your project or room actually uses them).

### Screenshots

| `behemoth -start` (PASS) | `behemoth -start` (FAIL & report) |
| --- | --- |
| ![behemoth -start PASS](docs/screenshots/01-start-exito.png) | ![behemoth -start FAIL](docs/screenshots/02-start-fallo.png) |

| `behemoth -program` | `behemoth -room` |
| --- | --- |
| ![Test catalog by domain](docs/screenshots/03-program.png) | ![Test room configuration](docs/screenshots/04-room.png) |

| `behemoth -history` | `behemoth -explore` |
| --- | --- |
| ![Project log history](docs/screenshots/05-history.png) | ![Full project exploration](docs/screenshots/06-explore.png) |

### Install

#### Build it yourself (Rust `>= 1.82`)

```bash
git clone https://github.com/Lott-Campuzano/behemoth.git
cd behemoth
cargo build --release
# Binary lands in:
#   Windows: target/release/behemoth.exe
#   Linux/macOS: target/release/behemoth
```

On Windows without the MSVC linker, you can build with the GNU toolchain:

```bash
cargo +stable-x86_64-pc-windows-gnu build --release
```

Put the binary on your `PATH` and prep the test room with `-unbox`:

```bash
behemoth -unbox -hd        # already have Docker: pulls base image, builds behemoth-room:local, verifies container
behemoth -unbox -nd        # no Docker yet: walks you through platform setup & saves progress
behemoth -unbox --status   # check where things stand (--json for machine output)
behemoth -unbox --dry-run  # preview without making changes
```

State and logs live in `~/.behemoth/unbox.json` and `~/.behemoth/unbox.log`. Exit codes: `0` ready, `2` manual steps pending, `1` error.

#### Standalone installers (no Wrench needed)

Full install/uninstall guide in [`installers/common/INSTALACION.txt`](installers/common/INSTALACION.txt):

- **Windows (`x86_64`):** Inno Setup (`behemoth-20.12.2026-windows-x86_64-setup.exe`, per-user in `%LOCALAPPDATA%\Programs\Behemoth`, no admin needed) or portable `.zip` + `install.cmd`.
- **Linux (`x86_64`):** `.deb` (`sudo dpkg -i ...`), `.run`, or `.tar.gz` (`./install.sh`, supports `--prefix`).
- **macOS (universal `arm64` + `x86_64`):** `.pkg` (installs to `/usr/local/bin`) or `.tar.gz` (`./install.sh`).
- **Clean uninstall:** `behemoth-uninstall` / `uninstall.cmd` wipes the binary, `PATH` entries, shortcuts/package receipts, `~/.behemoth`, AI alerts outside projects, global logs, temp files, Behemoth Docker containers/images (`behemoth.room=true`, `behemoth-room:local`), and project `.behemoth` folders. Pass `--keep-project-data` or `--keep-docker` (or `-KeepProjectData` / `-KeepDocker` on Windows) to keep those. Packages are unsigned, so Windows SmartScreen or macOS Gatekeeper may show a trust warning.

Or via [Wrench](https://github.com/Lott-Campuzano/wrench):

```bash
wrench install behemoth
```

### The commands

| Command | What it does | Outside a project? |
| --- | --- | --- |
| `behemoth` | Opens the interactive menu | Yes (allowed actions only) |
| `behemoth -help [command]` | General or per-command help | Yes |
| `behemoth --version` | Prints version `20.12.2026` | Yes |
| `behemoth -start [flags]` | Detects stack, starts room/server, runs fail-fast plan, writes logs, JSON report & CI summary | No |
| `behemoth -restart` | Resumes right from the check that failed (up to **2 partial retries**; the **3rd** restarts everything from scratch) | No |
| `behemoth -stop` | Emergency brake for test processes & room without messing up your project | No |
| `behemoth -fix` | Cleans `.behemoth/work`, resets state, and runs everything from scratch | No |
| `behemoth -history [show <id\|latest> \| --json]` | Reads project logs from `<project>/.behemoth/logs/` | No |
| `behemoth -program [--dominio N \| --dominios \| --json]` | Lists the 13-domain test catalog (what it checks, how, when, why) | Yes |
| `behemoth -program profile <subcommand> [--json]` | Manage test profiles: `list`, `show`, `create`, `edit`, `delete`, `reset`, `help` (also `perfil`) | Yes |
| `behemoth -explore` | Dumps everything detected: stack, deps, tools, and runnable checks | Yes |
| `behemoth -room [subcommand]` | Inspects or edits `local` / `docker` / `auto` room settings | Yes (mutations require a project) |
| `behemoth -unbox -nd \| -hd \| --status` | Sets up and inspects the test environment | Yes |
| `behemoth -exit` | Leaves interactive mode | Yes |
| `behemoth -alert / -alerts / -approve / -deny / -edit` | Approval gate for AI coding agents | Yes |
| `behemoth qa \| scan \| bench \| contrast` | Direct legacy tools (ISO QA, anti-malware, media bench, WCAG/APCA contrast) | Yes |

#### Useful `-start` & `-restart` flags

`--full` (includes slow/network checks) · `--ci` (writes `GITHUB_STEP_SUMMARY`) · `--base-url <url>` (reuses a running server) · `--no-server` · `--plan` (dry run) · `--report <path>` · `--room-mode auto|docker|local` · `--profile <id>` (defaults to `generic`).

Global flags: `--target <dir|file>` (`--dir`, `--cwd`) · `--agent` (forces AI agent protocol) · `--no-color` (`NO_COLOR=1`). Exit codes: `0` pass · `1` failure/error · `2` bad usage.

### What counts as a project

A project is a folder (or file) opened in an IDE/editor, or any folder with a project marker (`package.json`, `Cargo.toml`, `go.mod`, `pyproject.toml`, `index.html`, `.git`, `.behemoth`, `*.csproj`, `*.sln`, etc.). Drive roots and home directories never count. Running `-start`, `-restart`, `-stop`, `-fix`, or `-history` outside a project exits with code `1` and an explanation.

### The test room (`behemoth -room`)

Configured per project in `<project>/.behemoth/room.json`:

- **`local`**: runs directly on the host, no Docker.
- **`docker`**: requires Docker, builds `behemoth-room:local` from `node:22-bookworm` (or your chosen base image), mounts the project at `/workspace`, binds ports on `127.0.0.1`, and stops on exit unless `keepAlive` is `true`.
- **`auto`** (default): tries Docker first and falls back to `local` with an explicit note if the daemon or image fails.

You can tweak every field (`set-mode`, `set-image`, `set-base-image`, `add-package`, `set-env`, `add-port`, `add-mount`, `add-docker-arg`, `start`, `stop`, `apply`, `remove`, `reset`, and `dockerfile` to inspect the generated Dockerfile) directly via `behemoth -room`.

### The test program, profiles, and 13 domains

`behemoth -start` runs in **fail-fast** mode: on the first `[FAIL]` it stops, prints a failure report (where, when, how, and why it failed), and saves state for `behemoth -restart`. When everything passes, it tells you you're clear to open your PR (`Ya puedes realizar tu PR.`).

- **Built-in `generic` profile** (protected, default): runs Behemoth's native checks (anti-malware & supply-chain scan including Magic Bytes/polyglots/Anti-SSRF, exposed secrets, static HTML accessibility & security audit, local links) plus detected stack tests (`npm test`, `cargo test`, `go test ./...`, `pytest`, PHPUnit, Maven/Gradle, and project Playwright suites).
- **Custom profiles** (`~/.behemoth/profiles.json`): attach your own commands with requirements (`none`, `server`, `playwright`, `server_and_playwright`, `node_modules`, `dist`, `ffmpeg`), timeouts, and ISO domains via `behemoth -program profile create/edit/delete`, and run them with `behemoth -start --profile <id>`.
- **13 ISO/IEC 25010 & 27001 domains** (`behemoth -program --dominio N`): (1) UX, (2) Code Quality, (3) Maintainability, (4) Sustainability, (5) Scalability, (6) Cybersecurity, (7) Phishing, (8) Social Engineering, (9) Accessibility, (10) Usability, (11) Architecture, (12) Resilience, and (13) Service Outage & Emergency Restoration.

### Logs, AI agents, and CI

- **Traceable logs:** each run writes `<project>/.behemoth/logs/<ID>.log`, a restricted global copy in `<Documents>/Behemoth/logs/<ID>.log` (never read by `behemoth -history`), `<project>/.behemoth/report.json`, and `GITHUB_STEP_SUMMARY` in CI. Log IDs follow `roomID-userID-YYYYMMDD-HHMMSS` (UTC).
- **AI agent protocol:** when invoked by an AI coding agent (`OPENCODE`, `ANTIGRAVITY_AGENT`, `CLAUDECODE`, `CURSOR_AGENT`, `CODEX_*`, `BEHEMOTH_AI_AGENT`, or `--agent`), Behemoth activates a local alert inbox in `<project>/.behemoth/ai/` where agents log actions (`behemoth -alert`) for humans to `-approve`, `-deny`, or `-edit`. Automatically disabled in CI.
- **CI & auto-merge:** ships equivalent pipelines for GitHub Actions (`.github/workflows/ci.yml`), GitLab CI (`.gitlab-ci.yml`), and Bitbucket Pipelines (`bitbucket-pipelines.yml`) that only auto-merge when the full matrix is green, plus reusable templates in `templates/test-gate.yml` and `templates/.coderabbit.yaml`.
- **Legacy utilities:** `bin/*.mjs` scripts (`npm test`, `npm run test:regressions`, `bin/run-qa.mjs`, `bin/scan-malware.mjs`, `bin/run-media-benchmark.mjs`) remain supported alongside the Rust subcommands `behemoth qa | scan | bench | contrast`.

### Environment variables

`BEHEMOTH_ROOM_MODE` (`auto|docker|local`) · `BEHEMOTH_GLOBAL_LOGS_DIR` · `BEHEMOTH_DOCKER_BUILD_TIMEOUT` (default `1800`, min `30`) · `BEHEMOTH_SERVER_TIMEOUT` · `BEHEMOTH_HOME` (default `~/.behemoth`) · `BEHEMOTH_SESSION_ID` · `BEHEMOTH_PROJECT_DIR` / `BEHEMOTH_PROJECT_FILE` · `BEHEMOTH_AI_AGENT` / `BEHEMOTH_AGENT` / `AI_AGENT` · `BEHEMOTH_INTERACTIVE` · `NO_COLOR`.

### Documentation & Help

- **Full manual (Getting Started → Troubleshooting):** [`docs/DOCUMENTACION.md`](docs/DOCUMENTACION.md)
- **Interactive Help page:** <https://lott-campuzano.github.io/behemoth/ayuda.html>
- **Contact (only official channels):**
  - Open a GitHub Issue: <https://github.com/Lott-Campuzano/behemoth/issues/new>
  - Email: <mailto:lott-campuzano@proton.me> (`lott-campuzano@proton.me`)

### License

MIT © 2026 [Lott Campuzano](https://github.com/Lott-Campuzano)

---

<a id="español"></a>

## Español

**Behemoth** es el CLI unificado de pruebas, calidad y seguridad para proyectos de software. Está escrito en **Rust (solo biblioteca estándar, cero crates externos)**, funciona en **Windows, Linux y macOS** y es compatible con repositorios alojados en **GitHub, GitLab y Bitbucket**.

Se ejecuta desde la terminal dentro de la carpeta del proyecto: detecta el stack, prepara la *room* de pruebas (local o Docker), selecciona las pruebas relevantes, las ejecuta con **fail-fast**, muestra qué evalúa cada una y por qué, y guarda un log trazable. Incluye el perfil de pruebas incorporado `generic`, válido para cualquier tipo de aplicación, y permite crear, editar y eliminar perfiles propios con `behemoth -program profile`.

- **Sitio web y documentación:** https://lott-campuzano.github.io/behemoth/ (HTML, CSS y JavaScript estáticos en `docs/`).
- **Versión:** `20.12.2026` (versionado propio de Behemoth; no hereda versiones `3.*` de otros proyectos).
- **Licencia:** MIT.
- **Requisito de compilación:** Rust `>= 1.82`. No requiere Node.js para funcionar; Node.js, git, cargo, Python o Docker se usan solo si el proyecto o la room los necesitan.

### Capturas

| `behemoth -start` (éxito) | `behemoth -start` (fallo y reporte) |
|---|---|
| ![behemoth -start con PASS](docs/screenshots/01-start-exito.png) | ![behemoth -start con FAIL](docs/screenshots/02-start-fallo.png) |

| `behemoth -program` | `behemoth -room` |
|---|---|
| ![Catálogo de pruebas por dominios](docs/screenshots/03-program.png) | ![Configuración de la room](docs/screenshots/04-room.png) |

| `behemoth -history` | `behemoth -explore` |
|---|---|
| ![Historial de logs del proyecto](docs/screenshots/05-history.png) | ![Exploración completa del proyecto](docs/screenshots/06-explore.png) |

### Instalación

#### Compilar el binario Rust

```bash
cargo build --release
# Binario resultante:
#   Windows: target/release/behemoth.exe
#   Linux/macOS: target/release/behemoth
```

Copia el binario a una carpeta de tu `PATH` y ejecuta `behemoth -unbox` para preparar el entorno de pruebas. En Windows, si el enlazador MSVC no está instalado, puedes compilar con la cadena GNU:

```bash
cargo +stable-x86_64-pc-windows-gnu build --release
```

#### Instaladores independientes (sin Wrench)

Los instaladores usan el binario compilado en modo `--release` y no necesitan Wrench ni clonar el repositorio. La guía completa de instalación y desinstalación está en [`installers/common/INSTALACION.txt`](installers/common/INSTALACION.txt).

**Windows (x86_64)**

- `behemoth-20.12.2026-windows-x86_64-setup.exe`: instalador Inno Setup por usuario en `%LOCALAPPDATA%\Programs\Behemoth`, sin administrador. Agrega la carpeta al `PATH`, crea accesos directos en el menú Inicio y registra Behemoth en Configuración > Aplicaciones.
- `behemoth-20.12.2026-windows-x86_64.zip`: paquete portable. Descomprímelo y ejecuta `install.cmd`.
- Desinstalar sin rastro: Configuración > Aplicaciones > Behemoth, el acceso directo «Desinstalar Behemoth» o `uninstall.cmd` (también desde el ZIP portable). Opciones: `-DryRun`, `-KeepProjectData`, `-KeepDocker`, `-SearchRoots <rutas>`.

**Linux (x86_64)**

- `.deb`: `sudo dpkg -i behemoth_20.12.2026_amd64.deb`. Desinstalar: `sudo behemoth-uninstall` (purga también el registro `dpkg`).
- `.run`: `chmod +x behemoth-20.12.2026-linux-x86_64-installer.run && ./behemoth-20.12.2026-linux-x86_64-installer.run`. Desinstalar: `./behemoth-20.12.2026-linux-x86_64-installer.run --uninstall` o `behemoth-uninstall`.
- `.tar.gz`: `./install.sh` instala en `~/.local` (o `/usr/local` como root) y `./install.sh --prefix RUTA` usa otro prefijo. Desinstalar: `./install.sh --uninstall` o `./uninstall.sh`.
- Opciones POSIX: `--dry-run`, `--keep-project-data`, `--keep-docker`, `--prefix RUTA`, `--search-root RUTA`.

**macOS (universal arm64 + x86_64)**

- `.pkg`: ábrelo y sigue el asistente. Instala `/usr/local/bin/behemoth` y `/usr/local/bin/behemoth-uninstall` y verifica la versión. Si Gatekeeper lo bloquea, usa clic derecho > Abrir.
- `.tar.gz`: descomprime y ejecuta `./install.sh`.
- Desinstalar sin rastro: `sudo behemoth-uninstall` (olvida el recibo `com.lottcampuzano.behemoth`) o `./uninstall.sh`.

**Qué elimina la desinstalación:** binario release, lanzador `behemoth-uninstall`, documentación instalada, entradas del `PATH`, accesos directos, registro de Aplicaciones o recibos `.deb`/`.pkg`, `~/.behemoth`, alertas de IA fuera de proyecto, logs globales, temporales `behemoth-*`, contenedores e imagen Docker de Behemoth (`behemoth.room=true`, `behemoth-room:local`) y directorios `.behemoth` de los proyectos encontrados. No desinstala Docker ni elimina imágenes base ajenas; `--keep-project-data` conserva los `.behemoth` de proyectos y `--keep-docker` conserva los recursos Docker de Behemoth.

Los paquetes no están firmados con certificados de código: Windows SmartScreen o macOS Gatekeeper pueden mostrar un aviso de confianza.

**Empaquetado y pruebas:** `installers/linux/build-linux.sh`, `installers/macos/build-macos.sh` y `installers/windows/build-windows.ps1` generan los paquetes; `.github/workflows/installers.yml` compila los binarios release, empaqueta y ejecuta pruebas de humo de instalación y desinstalación en Windows, Linux y macOS (incluidos `.deb`, `.pkg`, `.run`, Inno Setup y limpieza Docker).

#### Instalador heredado

```bash
wrench install behemoth
```

#### Preparar el entorno con `-unbox`

`behemoth -unbox` instala lo necesario, crea la room por defecto y deja instrucciones revisables:

```bash
behemoth -unbox -nd        # No tienes Docker: instala Docker y todo lo necesario y crea la room
behemoth -unbox -hd        # Ya tienes Docker: descarga la imagen base, construye la room y verifica el contenedor
behemoth -unbox --status   # Revisa el último estado guardado (--json para salida máquina)
behemoth -unbox --dry-run  # Simula sin ejecutar cambios ni guardar estado
```

- `-nd` (No Docker) detecta si Docker falta o está presente; si falta, da instrucciones paso a paso por plataforma (winget en Windows, Homebrew en macOS, script oficial en Linux con root/sudo) y guarda el estado para completar después.
- `-hd` (Have Docker) descarga la imagen base (`node:22-bookworm` por defecto), construye `behemoth-room:local` con los paquetes configurados y comprueba que el contenedor arranca y se detiene.
- Estado y registro: `~/.behemoth/unbox.json` y `~/.behemoth/unbox.log`.
- Códigos de salida: `0` listo, `2` pendiente de pasos manuales, `1` error.

### Comandos

| Comando | Qué hace | ¿Fuera de un proyecto? |
|---|---|---|
| `behemoth` | Modo interactivo con el menú de todas las opciones | Sí (solo acciones permitidas) |
| `behemoth -help [comando]` | Ayuda general o detallada de un comando | Sí |
| `behemoth --version` | Muestra la versión `20.12.2026` | Sí |
| `behemoth -start [opciones]` | Detecta el stack, arranca la room y el servidor, ejecuta el plan con fail-fast y guarda log, historial, reporte JSON y resumen de CI | No |
| `behemoth -restart` | Reanuda desde la prueba fallida. Máximo **2 reinicios parciales**; el **3.º** reinicia todo el programa desde cero y reinicia el contador | No |
| `behemoth -stop` | Parada de emergencia: detiene los procesos de prueba de Behemoth y la room. No rompe Behemoth ni modifica el proyecto auditado | No |
| `behemoth -fix` | Reinicio forzado: detiene procesos, limpia `.behemoth/work`, reinicia el estado y vuelve a ejecutar todo desde cero | No |
| `behemoth -history [show <id\|latest> \| --json]` | Historial de logs del proyecto actual (solo `<proyecto>/.behemoth/logs/`) | No |
| `behemoth -program [--dominio N \| --dominios \| --json]` | Catálogo completo de pruebas en los 13 dominios: nombre, qué busca, cómo se evalúa, cuándo, por qué y extras | Sí |
| `behemoth -program profile <subcomando> [--json]` | Perfiles de pruebas: `list`, `show`, `create`, `edit`, `delete`, `reset`, `help` (también `perfil`) | Sí |
| `behemoth -explore` | Exploración completa: tecnologías, dependencias, herramientas instaladas y todas las pruebas ejecutables aunque falle la autodetección | Sí |
| `behemoth -room [subcomando]` | Información y edición granular de la room de pruebas | Sí (las mutaciones requieren proyecto) |
| `behemoth -unbox -nd \| -hd \| --status` | Instalación y revisión del entorno de pruebas | Sí |
| `behemoth -exit` | Sale del modo interactivo | Sí |
| `behemoth -alert`, `-alerts`, `-approve`, `-deny`, `-edit` | Protocolo de alertas para agentes de IA | Sí |
| `behemoth qa \| scan \| bench \| contrast` | Utilidades heredadas: QA ISO, anti-malware, benchmark multimedia y contraste WCAG/APCA | Sí |

#### Opciones de `-start` y `-restart`

| Opción | Efecto |
|---|---|
| `--full` | Incluye también las pruebas largas o dependientes de red |
| `--ci` | Fuerza el resumen para GitHub Actions (`GITHUB_STEP_SUMMARY`) |
| `--base-url <url>` | Usa una URL ya levantada en lugar de arrancar servidor |
| `--no-server` | No levanta servidor de pruebas (las pruebas que lo requieren se omiten) |
| `--plan` | Solo muestra el plan, sin ejecutar pruebas |
| `--report <ruta>` | Escribe el reporte JSON en otra ruta |
| `--room-mode auto\|docker\|local` | Modo de la room (equivale a `BEHEMOTH_ROOM_MODE`) |
| `--profile <id>` | Aplica el perfil de pruebas indicado (por defecto `generic`). Los perfiles personalizados añaden sus comandos propios al plan |

#### Opciones globales

- `--target <carpeta|archivo>` (o `--dir`, `--cwd`): opera sobre otra carpeta o archivo; por defecto la carpeta actual.
- `--agent`: fuerza el protocolo de agente de IA aunque no se detecte el entorno.
- `--no-color`: desactiva colores ANSI (también con `NO_COLOR=1`).

#### Códigos de salida

`0` éxito · `1` prueba fallida o error de ejecución · `2` uso incorrecto.

### Qué es un proyecto y qué funciona fuera de él

Un proyecto es la carpeta (o el archivo) abierto en un IDE/editor de código, o cualquier carpeta con un marcador de proyecto: `package.json`, `Cargo.toml`, `go.mod`, `pyproject.toml`, `index.html`, `.git`, `.behemoth`, `*.csproj`, `*.sln`, entre otros. La raíz de disco y el directorio personal nunca cuentan como proyecto.

Behemoth puede activarse **fuera de proyectos**, pero solo funcionan los comandos que **no** inician, detienen o continúan el programa de pruebas. `-start`, `-restart`, `-stop`, `-fix` y `-history` se rechazan con un mensaje explicativo (código `1`) en la raíz de un disco, en el directorio personal o en carpetas que no son proyecto. Las alertas y el estado de `-unbox` fuera de un proyecto se guardan en una carpeta de estado del usuario, no en la carpeta actual.

### La room de pruebas

La room es el entorno aislado donde se ejecutan las pruebas. Se configura en `<proyecto>/.behemoth/room.json` y puede ser:

- **`local`**: se ejecuta directamente en la máquina, sin Docker.
- **`docker`**: exige Docker y usa un contenedor con la imagen de la room.
- **`auto`** (por defecto): intenta Docker y, si el demonio o la imagen fallan, continúa en modo local con una nota explícita.

En modo Docker, Behemoth construye la imagen `behemoth-room:local` a partir de `node:22-bookworm` (o la imagen base configurada) con los paquetes `apt` indicados, monta el proyecto en `/workspace`, publica los puertos solicitados en `127.0.0.1`, añade `host.docker.internal:host-gateway` y ejecuta las pruebas de nodo dentro del contenedor cuando corresponde. El contenedor se detiene al terminar salvo que `keepAlive` sea `true`.

#### Edición granular con `behemoth -room`

```text
behemoth -room [show [--json] | status | dockerfile | edit | help]
behemoth -room set-mode <auto|docker|local>
behemoth -room set-name <nombre> | set-image <imagen> | set-base-image <imagen>
behemoth -room set-workdir </ruta> | set-base-url <url|none> | set-server-port <puerto|none>
behemoth -room set-keep-alive <true|false>
behemoth -room add-package <paquete> | remove-package <paquete> | set-packages <p1,p2,...>
behemoth -room set-env <CLAVE=VALOR> | remove-env <CLAVE>
behemoth -room add-port <host:contenedor> | remove-port <host:contenedor>
behemoth -room add-mount <origen:destino[:ro]> | remove-mount <...> | clear-mounts
behemoth -room add-docker-arg <arg> | remove-docker-arg <arg> | clear-docker-args
behemoth -room start | up      (arrancar o reutilizar la room)
behemoth -room stop | down     (detener el contenedor)
behemoth -room apply | recreate (recrear la room con la configuración actual)
behemoth -room remove | rm     (eliminar el contenedor)
behemoth -room reset           (restaurar la configuración por defecto)
```

`behemoth -room dockerfile` muestra el Dockerfile que se generaría, de modo que la room puede revisarse y editarse también a mano con Docker o desde `behemoth -room`.

### El programa de pruebas

Al ejecutar `behemoth -start`, Behemoth:

1. Resuelve el contexto del proyecto y registra la trazabilidad (fecha, hora, usuario, sesión, perfil, máquina, IDE, room).
2. Detecta el stack y las tecnologías con `-explore` y heurísticas por marcadores y dependencias.
3. Selecciona las pruebas aplicables: pruebas nativas, pruebas del propio proyecto (`npm test`, `cargo test`, Playwright, scripts del proyecto) y los comandos propios del perfil indicado con `--profile` (por defecto `generic`).
4. Arranca la room y, si hace falta, un servidor de pruebas local o reutiliza `--base-url`.
5. Ejecuta el plan en orden con **fail-fast**: ante el primer `FAIL` se detiene, muestra el **reporte de fallo** (dónde, cuándo, cómo y por qué falló, prueba posterior no ejecutada) y guarda el estado para reanudar con `-restart`.
6. Escribe el log del proyecto, la copia global, el reporte JSON y, en CI, la tabla de resumen para `GITHUB_STEP_SUMMARY`.

Cada prueba muestra en pantalla y en el log:

- Nombre, dominio, identificador y qué consiste.
- Cómo se evalúa y por qué se evalúa así.
- Cuándo se ejecuta (requisitos: servidor, `node_modules`, `dist/`, herramientas, red).
- Resultado sin emojis: `[PASS]`, `[FAIL]`, `[OMITIDA]` o `[PENDIENTE]`.
- Fecha, hora con segundos y contexto de trazabilidad.

Al terminar sin fallos, Behemoth indica que **ya puedes realizar tu PR** (`Ya puedes realizar tu PR.`).

#### Perfil incorporado `generic` y perfiles personalizados

Behemoth no incrusta pruebas de proyectos concretos. El perfil incorporado `generic` sirve para cualquier tipo de aplicación y se aplica por defecto en `behemoth -start`:

| Tipo de proyecto | Qué ejecuta |
|---|---|
| `front`, `fullstack`, `static`, `library`, `back`, `unknown` (`any`) | Pruebas nativas de Behemoth (supply-chain, secretos, auditoría HTML y enlaces locales cuando aplican) más las pruebas detectadas del stack: script `test` de Node.js, `cargo test`, `go test ./...`, `pytest`, PHPUnit, Maven/Gradle y Playwright propio del proyecto |

Los perfiles personalizados añaden comandos de prueba propios con requisitos (`none`, `server`, `playwright`, `server_and_playwright`, `node_modules`, `dist`, `ffmpeg`), timeout y dominio ISO configurables. Se guardan en `~/.behemoth/profiles.json` (o `BEHEMOTH_HOME/profiles.json`) y se aplican con `behemoth -start --profile <id>`:

```bash
behemoth -program profile list
behemoth -program profile show generic
behemoth -program profile create api --name "API" --kind back,fullstack \
  --description "Pruebas propias del backend" \
  --command "unit=cargo test" \
  --command '{"id":"lint","program":"cargo","args":["clippy"],"requirement":"none","domain":2,"timeout":600}'
behemoth -program profile edit api --command "e2e=npx playwright test" --remove-command lint
behemoth -program profile edit api --rename api-v2 --kind any
behemoth -program profile delete api-v2
behemoth -program profile reset all
behemoth -program profile help
```

El perfil `generic` está protegido: no se puede crear, editar ni eliminar con su identificador reservado. Las pruebas que requieren `node_modules`, `dist/`, servidor o navegador se marcan como `OMITIDA` con un aviso cuando el entorno no las ofrece; las largas o de red solo se ejecutan con `--full`. `-restart` y `-fix` conservan el último perfil usado (puedes indicar otro con `--profile`). Los desinstaladores eliminan `~/.behemoth` (incluido `profiles.json`).

#### Los 13 dominios

`behemoth -program` lista el catálogo completo (nombre, qué busca, cómo se evalúa, cuándo, por qué y extras) y `behemoth -program --dominio N` filtra uno:

1. **Experiencia de usuario (UX)** — claridad de la interfaz, flujos de navegación, mensajes de error y coherencia visual; auditoría HTML, Playwright propio y perfiles con dominio 1.
2. **Calidad de código** — compilación y pruebas del proyecto (Node, Rust, Go, Python, PHP, Java/Kotlin), linting y ausencia de errores de tipado cuando el stack lo permite.
3. **Mantenimiento** — modularidad, documentación clara en código, bajo acoplamiento y scripts de test/lint/build del proyecto.
4. **Sostenibilidad** — consumo de recursos, peso de artefactos, eficiencia del sitio y buenas prácticas de sostenibilidad del código.
5. **Escalabilidad** — capacidad de crecer en usuarios, datos y funcionalidades sin degradar el rendimiento; comportamiento del servidor de pruebas y pruebas de carga propias.
6. **Ciberseguridad** — XSS, inyección, Magic Bytes, cuarentena, Anti-SSRF, cabeceras HTTP, secretos expuestos y supply chain.
7. **Phishing** — rechazo de `user:pass@host`, homógrafos IDN/punycode (`xn--`), caracteres BiDi (Trojan Source), protocolos peligrosos y `rel="noreferrer noopener"`.
8. **Ingeniería social** — resistencia a *prompt injection*, moderación de contenido y privacidad.
9. **Accesibilidad** — WCAG AA, `lang`, título, viewport, texto alternativo, foco visible y auditoría estática de HTML.
10. **Usabilidad** — retroalimentación clara, navegación por teclado, prevención de errores y resultados `PASS`/`FAIL`/`OMITIDA`/`PENDIENTE`.
11. **Arquitectura** — estructura del proyecto, separación de responsabilidades, dependencias y coherencia del stack.
12. **Resiliencia** — *timeouts*, manejo de fallos, degradación controlada y recuperación; mecanismos `-restart` y `-fix` de Behemoth.
13. **Caída de servicio y restauración de emergencia** — planes de respaldo, mensajes de error seguros, recuperación y restauración tras fallos; logs locales y copia global.

#### Pruebas nativas principales

- **Escaneo anti-malware y supply-chain**: Magic Bytes, polyglots, payloads activos en HTML/SVG/XML, dobles extensiones reales, hooks `npm` maliciosos, Anti-SSRF IPv4/IPv6 y scripts/eventos inline en `public/`. Una extensión repetida como `gemini.svg.svg` o `icon.png.png` no se marca como camuflaje.
- **Secretos expuestos y archivos sensibles**: claves, tokens y archivos que no deben publicarse.
- **Auditoría HTML de accesibilidad y seguridad**: `lang`, `title`, `viewport`, `alt`, `rel` en `_blank`, manejadores inline y `javascript:`; omite archivos de verificación de buscadores (`google*.html`, `yandex*.html`, `bing*.html`, `indexnow*.html`).
- **Enlaces locales**: comprobación estática de enlaces internos.
- **Pruebas del proyecto**: `npm test`, `cargo test`, suites Playwright y scripts propios cuando existen.

#### Regla de reinicio

- `behemoth -restart` reanuda solo desde la prueba fallida (reinicio parcial). Se permiten **2 reinicios parciales**.
- El **3.er `behemoth -restart`** reinicia **todo** el programa desde cero y reinicia el contador a `0/2`.
- `behemoth -fix` fuerza un reinicio completo limpio en cualquier momento (detiene procesos, limpia `.behemoth/work` y el estado de ejecución).

### Logs y trazabilidad

Cada ejecución crea:

- `<proyecto>/.behemoth/logs/<ID>.log` — visible solo con `behemoth -history` dentro de ese proyecto.
- Una copia en la carpeta global del equipo: `<Documentos>/Behemoth/logs/<ID>.log` (en Windows `Documentos\Behemoth\logs`; si no existe se usa `$XDG_STATE_HOME`, `~/.local/state` o el directorio de documentos detectado). La carpeta global está protegida con permisos restringidos y solo debe ser accesible con root/sudo/administrador; `behemoth -history` nunca lee la carpeta global ni logs de otros proyectos.
- `<proyecto>/.behemoth/report.json` y, con `--report <ruta>`, el reporte JSON en la ruta indicada.
- En CI, una tabla Markdown en `GITHUB_STEP_SUMMARY`.

El **ID del log** es exacto y no repetible: `IDcuarto-IDusuario-AAAAMMDD-HHMMSS` (UTC); si dos ejecuciones coinciden en el segundo se añade `-2`, `-3`, etc. Ejemplo:

```text
behemoth-room-behemoth-09754a6a-pc-20261222-054951
```

Tanto la cabecera como cada prueba incluyen: fecha completa y hora con segundos, usuario, sesión, perfil, máquina, IDE/editor detectado, ID de la room con su configuración y ruta del proyecto. El log enumera al final las pruebas evaluadas en esa ejecución y elimina los códigos ANSI.

`behemoth -history` solo funciona dentro de un proyecto real (se rechaza en la raíz de disco, en el home y en carpetas sin marcador), lista las ejecuciones con su trazabilidad y permite `show <id|latest>` y `--json`. Las rutas con `..` o fuera de `.behemoth/logs` se rechazan.

### Agentes de IA

Si Behemoth detecta que fue iniciado por un agente de IA (OpenCode, Claude Code, Cursor, Codex, Aider, vía variables de entorno como `OPENCODE`, `ANTIGRAVITY_AGENT`, `CLAUDECODE`, `CURSOR_AGENT`, `CODEX_*`, `BEHEMOTH_AI_AGENT`, o con `--agent`), muestra un aviso obligatorio y activa un buzón local de alertas:

- En un proyecto: `<proyecto>/.behemoth/ai/` (`AGENT_PROTOCOL.md`, `agent-context.json`, `alerts.json`, `alerts.jsonl`).
- Fuera de un proyecto: carpeta de estado del usuario (`%LOCALAPPDATA%\behemoth\ai-outside-project` o `~/.local/state/behemoth/ai-outside-project`).

El agente debe enviar alertas constantes al usuario por **cada cambio o acción** que haga con Behemoth para que el usuario revise, apruebe, niegue o edite manualmente:

```bash
behemoth -alert "Voy a cambiar el modo de la room a Docker" --tipo cambio --requiere-revision
behemoth -alerts --pending
behemoth -approve AI-0002 "Aprobado, continúa"
behemoth -deny AI-0003 "No cambies la imagen base"
behemoth -edit AI-0004 "Usa node:22-slim en lugar de node:22-bookworm"
```

Estados de revisión: `informativa`, `pendiente`, `aprobado`, `negado`, `editado`. En CI/Workflow (`CI=true`, `GITHUB_ACTIONS`, `GITLAB_CI`, `BITBUCKET_BUILD_NUMBER`) el protocolo se desactiva automáticamente. Las alertas se muestran con `[ALERTA IA #AI-0001]`.

### Integración continua y auto-merge

El repositorio incluye tres pipelines equivalentes que compilan Behemoth, ejecutan todas las pruebas integradas (Rust, contrato heredado y `behemoth -start --ci`) y hacen **auto-merge solo si todo está en verde**. Si algo falla, el pipeline se detiene y los cambios permanecen en la rama actual sin fusionar.

| Plataforma | Archivo | Matriz | Auto-merge |
|---|---|---|---|
| GitHub Actions | `.github/workflows/ci.yml` | Ubuntu, Windows y macOS; Rust + Node.js 22 | Job `auto-merge` en PR con `gh pr merge --squash` tras la matriz en verde |
| GitLab CI | `.gitlab-ci.yml` | Linux y Windows; Rust + Node.js 22 | Job `auto_merge` en merge requests con la API de GitLab (`merge_when_pipeline_succeeds`) |
| Bitbucket Pipelines | `bitbucket-pipelines.yml` | Linux y Windows | Paso `auto-merge` en pull requests con la API de Bitbucket |

Notas:

- El pipeline de GitHub emite la tabla de resultados en `GITHUB_STEP_SUMMARY`, publica los logs y reportes como artefactos y usa `BEHEMOTH_ROOM_MODE=local` para no depender de Docker en el runner.
- GitLab necesita una variable CI protegida `BEHEMOTH_GITLAB_TOKEN` (o `GITLAB_TOKEN`) con permiso `api` para fusionar la MR; si no existe, el job de merge falla sin tocar la rama.
- Bitbucket necesita credenciales con permiso de escritura sobre pull requests (`BITBUCKET_USER`/`BITBUCKET_APP_PASSWORD` o `BITBUCKET_ACCESS_TOKEN`) para el paso `auto-merge`.
- Las plantillas para otros proyectos están en `templates/test-gate.yml` (compuerta GitHub Actions) y `templates/.coderabbit.yaml` (revisión automatizada).
- En local puedes reproducir la parte de pruebas con `BEHEMOTH_ROOM_MODE=local behemoth -start --no-server --ci`.

### Variables de entorno

| Variable | Uso |
|---|---|
| `BEHEMOTH_ROOM_MODE` | `auto` (por defecto), `docker` o `local` |
| `BEHEMOTH_GLOBAL_LOGS_DIR` | Cambia la carpeta global de logs (útil en pruebas y CI) |
| `BEHEMOTH_DOCKER_BUILD_TIMEOUT` | Segundos de espera para `docker build` (por defecto `1800`, mínimo `30`) |
| `BEHEMOTH_SERVER_TIMEOUT` | Segundos de espera del servidor de pruebas local |
| `BEHEMOTH_HOME` | Cambia la carpeta de estado de `-unbox` (por defecto `~/.behemoth`) |
| `BEHEMOTH_SESSION_ID` | Fuerza el identificador de sesión en los logs |
| `BEHEMOTH_PROJECT_DIR` / `BEHEMOTH_PROJECT_FILE` | Declara la carpeta o archivo abierto en el IDE (también lo hacen las variables nativas de OpenCode, VS Code, Cursor, JetBrains, etc.) |
| `BEHEMOTH_AI_AGENT` / `BEHEMOTH_AGENT` / `AI_AGENT` | Fuerzan la detección de agente de IA |
| `BEHEMOTH_INTERACTIVE` | Permite el menú interactivo con stdin por tubería |
| `NO_COLOR` | Desactiva los colores ANSI |

### Utilidades heredadas y compatibilidad

Se mantienen los scripts `bin/*.mjs` y las pruebas de contrato para compatibilidad con instalaciones existentes y para el trabajo sin binario Rust:

```bash
npm test                                   # contrato + self-test del escáner + regresiones
npm run test:regressions                   # regresiones del escáner, QA runner y benchmark
node bin/run-qa.mjs --target ../mi-proyecto --json reporte-iso.json
node bin/scan-malware.mjs --file /ruta/al/archivo.mp3
node bin/scan-malware.mjs --url "https://raw.githubusercontent.com/Lott-Campuzano/behemoth/main/README.md"
node bin/run-media-benchmark.mjs
```

También están disponibles como subcomandos del binario Rust: `behemoth qa`, `behemoth scan`, `behemoth bench` y `behemoth contrast`.

Las reglas del escáner heredado se mantienen: CLI portable en Windows/macOS/Linux, Magic Bytes y polyglots sin distinguir mayúsculas, búsqueda de payloads activos, supply-chain en todos los `.svg/.xml/.xhtml/.html/.htm` de `public/`, doble extensión real sin falsos positivos (`jquery.min.js`, `site.config.js`, `archive.tar.gz`, `gemini.svg.svg`) y Anti-SSRF para IPv4/IPv6, credenciales en URL y hosts internos.

### Estructura del repositorio

```text
behemoth/
├── .github/workflows/ci.yml     # Matriz 3 SO, Rust + Node, behemoth -start --ci, auto-merge
├── .gitlab-ci.yml               # Pipeline GitLab equivalente con auto-merge de MR
├── bitbucket-pipelines.yml      # Pipeline Bitbucket equivalente con auto-merge de PR
├── .coderabbit.yaml             # Reglas de revisión automatizada del repositorio
├── Cargo.toml / Cargo.lock      # Binario Rust `behemoth` (sin dependencias externas)
├── package.json                 # Versión 20.12.2026, scripts y bin heredados
├── src/                         # Código Rust: CLI, detección, plan, ejecución, room, logs, IA
├── bin/                         # CLIs heredados: run-qa, scan-malware, run-media-benchmark
├── tests/                       # Contrato y regresiones offline (Node)
├── checklists/                  # Matriz ISO/IEC 25010 & 27001
├── templates/                   # Plantilla de compuerta CI y configuración CodeRabbit
├── docs/                        # Sitio GitHub Pages (HTML, CSS, JS) y capturas de la CLI
├── SECURITY.md                  # Política de seguridad
└── README.md
```

Módulos principales de `src/`:

- `main.rs` — análisis de argumentos, ayuda y despacho de comandos.
- `project_ctx.rs` — qué es un proyecto y comandos permitidos fuera de él.
- `detect.rs`, `env.rs` — detección del stack y herramientas, y arranque del servidor de pruebas.
- `plan.rs`, `exec.rs`, `runner.rs` — catálogo de pruebas, ejecución, fail-fast, reinicios y servidor.
- `profiles.rs`, `profiles_cli.rs` — perfil incorporado `generic`, perfiles personalizados, persistencia y CRUD de `-program profile`.
- `room.rs`, `unbox.rs` — room local/Docker y preparación del entorno.
- `scanner.rs`, `secrets.rs`, `html_audit.rs`, `qa.rs`, `media.rs`, `contrast.rs` — pruebas nativas y utilidades heredadas.
- `context.rs`, `history.rs` — trazabilidad, IDs de log, carpeta global e historial confinado.
- `ai.rs`, `extra.rs`, `json.rs`, `util.rs` — protocolo de IA, `-explore`/`-program`/`-room`, JSON y utilidades.

### Documentación y Ayuda

- **Manual completo (Getting Started → Problemas y soluciones):** [`docs/DOCUMENTACION.md`](docs/DOCUMENTACION.md)
- **Página de ayuda interactiva:** <https://lott-campuzano.github.io/behemoth/ayuda.html>
- **Contacto (únicos medios oficiales):**
  - Abrir un Issue en GitHub: <https://github.com/Lott-Campuzano/behemoth/issues/new>
  - Correo electrónico: <mailto:lott-campuzano@proton.me> (`lott-campuzano@proton.me`)

### Licencia

MIT © 2026 [Lott Campuzano](https://github.com/Lott-Campuzano) — También disponible en [`docs/README.es.md`](docs/README.es.md).
