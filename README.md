<div align="center">

# Behemoth (`@lott-campuzano/behemoth`)

**A zero-crate Rust QA CLI, because someone had to stop `node_modules` from eating the whole SSD.**  
Runs Playwright E2E, dual WCAG/APCA contrast checks, and 13 domains of ISO/IEC 25010 & 27001 audits in local or Docker test rooms.

[![Docs](https://img.shields.io/badge/Docs-GitHub%20Pages-0ea5e9?style=flat-square&logo=githubpages&logoColor=white)](https://lott-campuzano.github.io/behemoth/)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B%20(std--only)-F97316?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Crates](https://img.shields.io/badge/External%20Crates-0-22c55e?style=flat-square)](#)
[![OS](https://img.shields.io/badge/OS-Windows%20%7C%20Linux%20%7C%20macOS-111827?style=flat-square)](#)
[![License](https://img.shields.io/badge/License-MIT-22c55e?style=flat-square)](LICENSE)

**English** · [Español (Full Manual)](docs/README.es.md) · [Web Docs](https://lott-campuzano.github.io/behemoth/)

</div>

---

## What it actually does

**Behemoth** is written in **pure Rust standard library** (literally zero external crates). It works on Windows, Linux, and macOS and plays nice with GitHub, GitLab, and Bitbucket repos.

Drop into any project folder and run `behemoth -start`: it figures out your stack, spins up an isolated test *room* (local or Docker), picks the checks that make sense, runs them **fail-fast** while explaining *why* each check matters, and saves a traceable log plus JSON/CI summaries.

- **Version:** `20.12.2026` (uses its own versioning)
- **Build requirement:** Rust `>= 1.82` (Node, Python, git, or Docker are only touched if your project or room actually uses them)

## Screenshots

| `behemoth -start` (PASS) | `behemoth -start` (FAIL & report) |
| --- | --- |
| ![behemoth -start PASS](docs/screenshots/01-start-exito.png) | ![behemoth -start FAIL](docs/screenshots/02-start-fallo.png) |

| `behemoth -program` | `behemoth -room` |
| --- | --- |
| ![Test catalog by domain](docs/screenshots/03-program.png) | ![Test room configuration](docs/screenshots/04-room.png) |

| `behemoth -history` | `behemoth -explore` |
| --- | --- |
| ![Project log history](docs/screenshots/05-history.png) | ![Full project exploration](docs/screenshots/06-explore.png) |

## Install

### Build it yourself (Rust `>= 1.82`)

```bash
git clone https://github.com/Lott-Campuzano/behemoth.git
cd behemoth
cargo build --release
# Binary lands in target/release/behemoth (or .exe on Windows)
```

Put it on your `PATH` and prep the test room:

```bash
behemoth -unbox -hd        # already have Docker: builds behemoth-room:local
behemoth -unbox -nd        # no Docker yet: walks you through setup
behemoth -unbox --status   # check where things stand
```

### Standalone installers (no Wrench needed)

- **Windows (`x86_64`):** Inno Setup (`behemoth-20.12.2026-windows-x86_64-setup.exe`, per-user, no admin needed) or portable `.zip` + `install.cmd`.
- **Linux (`x86_64`):** `.deb` (`sudo dpkg -i ...`), `.run`, or `.tar.gz` (`./install.sh`).
- **macOS (universal `arm64` + `x86_64`):** `.pkg` or `.tar.gz`.
- **Clean uninstall:** `behemoth-uninstall` / `uninstall.cmd` wipes the binary, `PATH` entries, `~/.behemoth`, and Behemoth Docker rooms (pass `--keep-project-data` or `--keep-docker` if you want to keep those). Full details in [`installers/common/INSTALACION.txt`](installers/common/INSTALACION.txt).

Or via [Wrench](https://github.com/Lott-Campuzano/wrench):

```bash
wrench install behemoth
```

## The commands

| Command | What it does |
| --- | --- |
| `behemoth` | Opens the interactive menu |
| `behemoth -start [flags]` | Detects stack, starts room/server, runs fail-fast plan, writes logs & CI summary |
| `behemoth -restart` | Resumes right from the check that failed (up to 2 partial retries; 3rd starts fresh) |
| `behemoth -stop` | Emergency brake for test processes & room without messing up your project |
| `behemoth -fix` | Cleans `.behemoth/work`, resets state, and runs everything from scratch |
| `behemoth -history [show <id\|latest>]` | Reads project logs from `<project>/.behemoth/logs/` |
| `behemoth -program [--dominio N \| profile ...]` | Lists the 13-domain test catalog or manages custom profiles |
| `behemoth -explore` | Dumps everything detected: stack, deps, tools, and runnable checks |
| `behemoth -room [subcommand]` | Inspects or edits `local` / `docker` / `auto` room settings |
| `behemoth -alert / -alerts / -approve / -deny` | Approval gate for AI coding agents |
| `behemoth qa \| scan \| bench \| contrast` | Direct legacy tools (ISO QA, anti-malware, media bench, WCAG/APCA contrast) |

### Useful `-start` flags

`--full` (includes slow/network checks) · `--ci` (writes GitHub Actions summary) · `--base-url <url>` · `--no-server` · `--plan` (dry run) · `--report <path>` · `--room-mode auto|docker|local` · `--profile <id>` · `--target <dir>` · `--no-color`.

> Want the full technical reference (AI agent alert protocol, CI templates, custom profiles, room schema)? Read [`docs/README.es.md`](docs/README.es.md).

## License

MIT © 2026 [Lott Campuzano](https://github.com/Lott-Campuzano)
