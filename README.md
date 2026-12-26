<div align="center">

# Behemoth (`@lott-campuzano/behemoth`)

**Zero-dependency Rust CLI for unified E2E testing (Playwright), dual WCAG/APCA contrast auditing, and ISO/IEC 25010 & 27001 security/quality assurance.**

[![Documentation](https://img.shields.io/badge/Docs-GitHub%20Pages-0ea5e9?style=flat-square&logo=githubpages&logoColor=white)](https://lott-campuzano.github.io/behemoth/)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B%20(std--only)-F97316?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Zero Crates](https://img.shields.io/badge/External%20Crates-0-22c55e?style=flat-square)](#)
[![Platforms](https://img.shields.io/badge/OS-Windows%20%7C%20Linux%20%7C%20macOS-111827?style=flat-square)](#)
[![License](https://img.shields.io/badge/License-MIT-22c55e?style=flat-square)](LICENSE)

**English** · [Español (Full Reference)](docs/README.es.md) · [Web Docs](https://lott-campuzano.github.io/behemoth/)

</div>

---

## Overview

**Behemoth** is a unified QA, accessibility, and security CLI written in **pure Rust standard library (zero external crates)**. It runs natively on **Windows, Linux, and macOS** and integrates with **GitHub, GitLab, and Bitbucket** repositories.

Run it inside any project directory: Behemoth auto-detects the tech stack, provisions an isolated test *room* (local or Docker), selects relevant tests across **13 ISO/IEC 25010 & 27001 domains**, runs them **fail-fast** with clear explanations, and writes traceable audit logs & JSON/CI reports.

- **Version:** `20.12.2026` (independent Behemoth versioning)
- **Build requirement:** Rust `>= 1.82` (Node.js, Python, git, or Docker are only needed if the audited project or room uses them)

---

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

---

## Installation

### Build from Source (Rust `>= 1.82`)

```bash
git clone https://github.com/Lott-Campuzano/behemoth.git
cd behemoth
cargo build --release
# Output: target/release/behemoth (or target/release/behemoth.exe on Windows)
```

Place the binary on your `PATH`, then initialize the test environment:

```bash
behemoth -unbox -hd        # Docker already installed: builds behemoth-room:local
behemoth -unbox -nd        # No Docker yet: guided platform setup
behemoth -unbox --status   # Check saved environment state
```

### Standalone Native Installers (No Wrench Needed)

- **Windows (`x86_64`):** Inno Setup (`behemoth-20.12.2026-windows-x86_64-setup.exe`, per-user, no admin required) or portable `.zip` + `install.cmd`.
- **Linux (`x86_64`):** `.deb` (`sudo dpkg -i ...`), self-extracting `.run`, or `.tar.gz` (`./install.sh`).
- **macOS (universal `arm64` + `x86_64`):** `.pkg` installer or `.tar.gz`.
- **Zero-trace uninstall:** `behemoth-uninstall` / `uninstall.cmd` removes the binary, `PATH` entries, `~/.behemoth`, and Behemoth Docker rooms (`--keep-project-data` and `--keep-docker` supported). See [`installers/common/INSTALACION.txt`](installers/common/INSTALACION.txt).

Or install via [Wrench](https://github.com/Lott-Campuzano/wrench):

```bash
wrench install behemoth
```

---

## Core Commands

| Command | Description |
| --- | --- |
| `behemoth` | Launch interactive menu |
| `behemoth -start [options]` | Detect stack, start room/server, run fail-fast QA plan, emit logs & CI summary |
| `behemoth -restart` | Resume from the failed check (up to 2 partial retries; 3rd restarts clean) |
| `behemoth -stop` | Emergency stop for Behemoth processes & room without touching project files |
| `behemoth -fix` | Force clean `.behemoth/work` state and re-run from scratch |
| `behemoth -history [show <id\|latest>]` | Inspect traceable run logs in `<project>/.behemoth/logs/` |
| `behemoth -program [--dominio N \| profile ...]` | Browse the 13-domain test catalog or manage custom test profiles |
| `behemoth -explore` | Full stack, dependency, and runnable-check discovery |
| `behemoth -room [subcommand]` | Inspect or configure `local` / `docker` / `auto` test rooms |
| `behemoth -alert / -alerts / -approve / -deny` | Human-in-the-loop alert protocol for AI coding agents |
| `behemoth qa \| scan \| bench \| contrast` | Legacy direct utilities (ISO QA, anti-malware, media benchmark, WCAG/APCA) |

### Common `-start` Flags

`--full` (long/network checks) · `--ci` (GitHub Actions step summary) · `--base-url <url>` · `--no-server` · `--plan` (dry run) · `--report <path>` · `--room-mode auto|docker|local` · `--profile <id>` · `--target <dir>` · `--no-color`.

> For the complete Spanish technical manual (AI agent alert protocol, CI templates, custom profiles, and room schema), see [`docs/README.es.md`](docs/README.es.md).

## License

MIT © 2026 [Lott Campuzano](https://github.com/Lott-Campuzano)
