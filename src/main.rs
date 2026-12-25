//! Behemoth — CLI unificado de pruebas, calidad y seguridad.
//!
//! Punto de entrada: analiza los argumentos, aplica opciones globales y
//! despacha cada comando. Todos los comandos que no inician, detienen o
//! continúan el programa de pruebas (y `-history` tampoco) pueden ejecutarse
//! fuera de un proyecto.

mod ai;
mod context;
mod contrast;
mod detect;
mod env;
mod exec;
mod extra;
mod history;
mod html_audit;
mod json;
mod media;
mod plan;
mod profiles;
mod profiles_cli;
mod project_ctx;
mod qa;
mod room;
mod runner;
mod scanner;
mod secrets;
mod unbox;
mod util;

use runner::RunOptions;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Ayuda completa en español (`behemoth -help`).
pub fn print_help() {
    println!(
        r#"Behemoth {version} — suite de pruebas, calidad y seguridad multiplataforma (Windows · Linux · macOS)
Repos compatibles: GitHub · GitLab · Bitbucket. Funciona desde la terminal dentro de la carpeta del proyecto.

USO
  behemoth                          Modo interactivo (menú con todas las opciones)
  behemoth <comando> [opciones]     Ejecuta un comando directamente

COMANDOS DEL PROGRAMA DE PRUEBAS (solo dentro de un proyecto)
  -start [opciones]     Detecta el stack, arranca la room y el servidor, ejecuta el plan con
                        fail-fast y escribe log, historial, reporte JSON y resumen de CI.
      --full              Incluye también las pruebas largas o dependientes de red
      --ci                Fuerza el resumen para GitHub Actions (GITHUB_STEP_SUMMARY)
      --base-url <url>    Usa una URL ya levantada en lugar de arrancar servidor
      --no-server         No levanta servidor de pruebas (las pruebas que lo requieren se omiten)
      --plan              Solo muestra el plan, sin ejecutar pruebas
      --report <ruta>     Escribe el reporte JSON en otra ruta
      --room-mode <m>     auto | docker | local (equivale a BEHEMOTH_ROOM_MODE)
      --profile <id>      Perfil de pruebas a aplicar (por defecto: generic multiaplicación)
                          Los perfiles propios añaden comandos a los del proyecto; gestión en -program profile
  -restart              Reanuda desde la prueba fallida (máx. 2 reinicios parciales).
                        El 3.er -restart reinicia TODO el programa desde cero y el contador.
  -stop                 Parada de emergencia: detiene los procesos de prueba de Behemoth y la room.
                        No rompe Behemoth ni modifica el proyecto auditado.
  -fix                  Reinicio forzado: detiene procesos, limpia .behemoth/work, reinicia el
                        estado y vuelve a ejecutar todo el programa desde cero.
  -history [show <id|latest> | --json]
                        Historial de logs del proyecto actual. Solo funciona dentro de un proyecto
                        y solo muestra los logs de ese proyecto (archivos en .behemoth/logs/).

COMANDOS QUE FUNCIONAN TAMBIÉN FUERA DE UN PROYECTO
  -help                 Esta ayuda (-help <comando> para detalle de un comando)
  --version             Versión de Behemoth
  -explore              Exploración completa: tecnologías, dependencias, herramientas instaladas
                        y todas las pruebas ejecutables aunque falle la autodetección.
  -program [--dominio N | --dominios | --json]
                        Catálogo completo de pruebas en los 13 dominios: qué busca cada una,
                        cómo se evalúa, cuándo, por qué y extras.
  -program profile <subcomando> [--json]
                        Perfiles de pruebas: list, show, create, edit, delete, reset, help.
                        El perfil incorporado 'generic' sirve para cualquier tipo de aplicación;
                        los personalizados se guardan en ~/.behemoth/profiles.json y se aplican
                        con `behemoth -start --profile <id>`.
  -room [subcomando]    Información y edición granular de la room de pruebas (Docker o local):
                        set-mode, set-image, set-base-image, add-package, set-env, add-port,
                        add-mount, add-docker-arg, dockerfile, start, stop, apply, reset, help...
  -unbox -nd            No tienes Docker: instala Docker y todo lo necesario, crea la room por
                        defecto, descarga/construye su imagen y deja instrucciones de cómo seguir.
  -unbox -hd            Ya tienes Docker: descarga la imagen base, construye la room por defecto
                        y verifica que el contenedor arranca.
  -unbox --status [--json] [--dry-run]
                        Revisa (en cualquier momento) el último estado guardado de -unbox.
  -alert "<mensaje>" --tipo accion|cambio|aviso [--requiere-revision]
                        Registra una alerta para el usuario (protocolo de agentes de IA).
  -alerts [--json] [--pending]   Lista las alertas del proyecto.
  -approve <id> [nota] | -deny <id> [motivo] | -edit <id> "<instrucción>"
                        Revisión manual de alertas de IA.
  qa | scan | bench | contrast      Utilidades heredadas (QA ISO, anti-malware, benchmark, contraste).

OPCIONES GLOBALES
  --target <carpeta|archivo>   Opera sobre otra carpeta o archivo (por defecto la carpeta actual)
  --agent                      Fuerza el modo agente de IA aunque no se detecte el entorno
  --no-color                   Desactiva colores ANSI (también con NO_COLOR=1)

QUÉ ES UN PROYECTO
  La carpeta o archivo abierto en un IDE o editor de código, o cualquier carpeta con un marcador
  de proyecto (package.json, Cargo.toml, go.mod, pyproject.toml, index.html, .git, .behemoth,
  *.csproj, *.sln, etc.). La raíz de disco y el directorio personal nunca cuentan como proyecto.
  Fuera de un proyecto solo funcionan los comandos listados arriba; -start, -restart, -stop, -fix
  y -history se rechazan con un mensaje explicativo.

LOGS Y TRAZABILIDAD
  Cada ejecución crea un log en <proyecto>/.behemoth/logs/<ID>.log y una copia protegida en la
  carpeta global de Documentos (Behemoth/logs), accesible solo con root/sudo/administrador.
  El ID es exacto y no se repite: <IDcuarto>-<IDusuario>-<AAAAMMDD>-<HHMMSS>[-n].
  Todos los logs incluyen fecha completa, hora con segundos, usuario/sesión/perfil, máquina,
  IDE/editor, ID de la room con su configuración y, por cada prueba, la misma trazabilidad.
  -history solo puede leer los logs de este proyecto (nunca la carpeta global ni otros proyectos).

AGENTES DE IA
  Si Behemoth detecta que fue iniciado por un agente (OpenCode, Claude Code, Cursor, Codex, etc.)
  muestra el protocolo obligatorio: alertas constantes al usuario por cada cambio o acción para
  que el usuario revise, apruebe, niegue o edite manualmente. En CI/Workflow no se activa.

CÓDIGOS DE SALIDA
  0 éxito · 1 prueba fallida o error de ejecución · 2 uso incorrecto

Ejemplos:
  behemoth -unbox -hd                        (o -nd si aún no tienes Docker)
  behemoth -start                            (dentro de la carpeta del proyecto)
  behemoth -start --full --ci
  behemoth -restart                          (tras corregir la prueba fallida)
  behemoth -history show latest
  behemoth -program --dominio 6
"#,
        version = version()
    );
}

fn print_help_topic(topic: &str) {
    let t = topic.trim_start_matches('-').to_lowercase();
    match t.as_str() {
        "unbox" => {
            println!("behemoth -unbox — instalación y revisión del entorno de pruebas\n");
            println!("  behemoth -unbox -nd     No Docker: instala Docker (winget en Windows, Homebrew en macOS,");
            println!("                          script oficial en Linux con root/sudo) y prepara la room por defecto.");
            println!("  behemoth -unbox -hd     Have Docker: descarga la imagen base, construye la imagen de la");
            println!("                          room por defecto y verifica que el contenedor arranca y se detiene.");
            println!("  behemoth -unbox --status [--json]   Muestra el último estado guardado (revisitable).");
            println!("  behemoth -unbox --dry-run           Simula sin ejecutar cambios.");
            println!("  Estado y registro: ~/.behemoth/unbox.json y ~/.behemoth/unbox.log");
            println!("  Si falta un paso manual (abrir Docker Desktop, reiniciar sesión, sudo), -unbox lo indica");
            println!("  paso a paso y guarda el estado para completarlo después con -unbox -hd.");
        }
        "room" => {
            println!("behemoth -room — información y edición granular de la room de pruebas\n");
            println!("  Sin subcomando muestra Docker disponible, contenedor, configuración y Dockerfile.");
            println!("  Subcomandos: show, status, dockerfile, edit, set-mode, set-name, set-image,");
            println!("  set-base-image, set-workdir, set-base-url, set-server-port, set-keep-alive,");
            println!("  add-package, remove-package, set-packages, set-env, remove-env, add-port,");
            println!("  remove-port, add-mount, remove-mount, clear-mounts, add-docker-arg,");
            println!("  remove-docker-arg, clear-docker-args, start, stop, apply, remove, reset, help.");
            println!("  Configuración: <proyecto>/.behemoth/room.json · Detalle: behemoth -room help");
        }
        "program" => {
            println!("behemoth -program — catálogo completo de pruebas por dominios y perfiles\n");
            println!("  Muestra para cada prueba: nombre, qué busca, cómo se evalúa, cuándo, por qué y extras.");
            println!("  --dominio N (1-13)   Solo ese dominio · --dominios  Lista resumida · --json  Salida JSON");
            println!();
            println!("  behemoth -program profile <subcomando> [--json]   Perfiles de pruebas");
            println!("    list                         Lista perfiles (incorporado 'generic' + personalizados)");
            println!("    show <id>                    Detalle y comandos del perfil");
            println!("    create <id> [opciones]       Crea un perfil personalizado");
            println!("    edit <id> [opciones]         Edita nombre, descripción, tipos o comandos");
            println!("    delete <id>                  Elimina un perfil personalizado");
            println!("    reset [generic|all]          Restaura el incorporado o borra todos los personalizados");
            println!("  Opciones de create/edit: --name <texto>, --description <texto>, --kind <tipos>,");
            println!("    --command \"<id>=<programa> [args]\" (o JSON), --remove-command <id>, --clear-commands, --rename <id>.");
            println!("  Tipos: any, front, back, fullstack, static, library, unknown · Almacén: ~/.behemoth/profiles.json");
            println!("  Detalle: behemoth -program profile help");
        }
        "explore" => {
            println!("behemoth -explore — exploración completa de la carpeta actual\n");
            println!("  Tecnologías, dependencias, herramientas instaladas y pruebas ejecutables (con o sin --full).");
            println!("  Dentro de un proyecto guarda además .behemoth/explore.json.");
        }
        "history" => {
            println!("behemoth -history — historial de logs del proyecto actual\n");
            println!("  behemoth -history                  Lista las ejecuciones del proyecto con trazabilidad.");
            println!("  behemoth -history show <id|latest> Muestra un log completo (solo de .behemoth/logs/).");
            println!("  behemoth -history --json           Historial en JSON.");
            println!("  Se rechaza en la raíz de disco, en el directorio personal y fuera de un proyecto.");
        }
        "start" | "restart" | "stop" | "fix" => {
            println!("behemoth -{} — ejecución del programa de pruebas\n", t);
            println!("  Solo dentro de un proyecto. Opciones de -start: --full, --ci, --base-url <url>,");
            println!("  --no-server, --plan, --report <ruta>, --room-mode auto|docker|local, --profile <id>.");
            println!("  -restart: máx. 2 reinicios parciales desde la prueba fallida; el 3.º reinicia todo.");
            println!("  -stop: parada de emergencia de los procesos de prueba y la room.");
            println!("  -fix: detiene procesos, limpia .behemoth/work, reinicia estado y ejecuta todo de nuevo.");
        }
        "alert" | "alerts" | "approve" | "deny" | "edit" => {
            println!("Protocolo de alertas para agentes de IA\n");
            println!("  behemoth -alert \"<mensaje>\" --tipo accion|cambio|aviso [--requiere-revision]");
            println!("  behemoth -alerts [--json] [--pending]");
            println!("  behemoth -approve <id> [nota] · behemoth -deny <id> [motivo] · behemoth -edit <id> \"instrucción\"");
            println!("  Las alertas viven en <proyecto>/.behemoth/ai/ (alerts.json, alerts.jsonl, AGENT_PROTOCOL.md).");
        }
        _ => print_help(),
    }
}

fn cwd() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn absolutize(raw: &str, base: &Path) -> PathBuf {
    let p = PathBuf::from(raw);
    if p.is_absolute() {
        p
    } else {
        base.join(p)
    }
}

fn contrast_cli(args: &[String]) -> i32 {
    let colors: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if colors.len() < 2 {
        eprintln!("Uso: behemoth contrast <color-texto> <color-fondo>");
        eprintln!("  Acepta hex (#rrggbb / #rgb) y rgb(r,g,b). Ejemplo: behemoth contrast \"#111827\" \"#f9fafb\"");
        return 2;
    }
    let (Some(fg), Some(bg)) = (contrast::parse_color(colors[0]), contrast::parse_color(colors[1])) else {
        eprintln!("[FAIL] No se pudo interpretar algún color. Usa hex (#rrggbb) o rgb(r,g,b).");
        return 2;
    };
    let wcag = contrast::wcag_ratio(fg, bg);
    let apca = contrast::apca_abs(fg, bg);
    let dual = contrast::passes_dual_contrast(fg, bg);
    let aa = wcag >= 4.5;
    let aaa = wcag >= 7.0;
    println!("Contraste texto {} sobre fondo {}", colors[0], colors[1]);
    println!("  WCAG 2.x: {:.2}:1 — AA texto normal: {} · AAA: {}", wcag, if aa { "sí" } else { "no" }, if aaa { "sí" } else { "no" });
    println!("  APCA (|Lc|): {:.1}", apca);
    println!("  Criterio dual Behemoth (WCAG AA + APCA): {}", if dual { "[PASS]" } else { "[FAIL]" });
    if dual {
        0
    } else {
        1
    }
}

fn parse_start_options(target: &Path, rest: &[String], explicit_agent: bool) -> Result<RunOptions, String> {
    let mut o = RunOptions::new(target.to_path_buf());
    o.explicit_agent = explicit_agent;
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i].as_str();
        match a {
            "--full" | "-full" => o.full = true,
            "--ci" => o.ci = true,
            "--no-server" => o.no_server = true,
            "--plan" | "--plan-only" => o.plan_only = true,
            "--base-url" => {
                let v = rest.get(i + 1).ok_or_else(|| "Falta la URL después de --base-url".to_string())?;
                o.base_url = Some(v.clone());
                i += 1;
            }
            "--report" => {
                let v = rest.get(i + 1).ok_or_else(|| "Falta la ruta después de --report".to_string())?;
                let p = absolutize(v, target);
                o.report_path = Some(p);
                i += 1;
            }
            "--room-mode" => {
                let v = rest.get(i + 1).ok_or_else(|| "Falta el modo después de --room-mode (auto|docker|local)".to_string())?;
                let lower = v.trim().to_lowercase();
                if !matches!(lower.as_str(), "auto" | "docker" | "local") {
                    return Err(format!("Modo de room inválido '{}': usa auto, docker o local.", v));
                }
                o.room_mode = Some(lower);
                i += 1;
            }
            "--profile" | "--perfil" => {
                let v = rest.get(i + 1).ok_or_else(|| "Falta el identificador después de --profile".to_string())?;
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    return Err("El identificador de perfil no puede estar vacío.".to_string());
                }
                o.profile = Some(trimmed.to_string());
                i += 1;
            }
            other if other.starts_with("--base-url=") => {
                o.base_url = Some(other["--base-url=".len()..].to_string());
            }
            other if other.starts_with("--report=") => {
                o.report_path = Some(absolutize(&other["--report=".len()..], target));
            }
            other if other.starts_with("--room-mode=") => {
                let lower = other["--room-mode=".len()..].trim().to_lowercase();
                if !matches!(lower.as_str(), "auto" | "docker" | "local") {
                    return Err(format!("Modo de room inválido '{}': usa auto, docker o local.", lower));
                }
                o.room_mode = Some(lower);
            }
            other if other.starts_with("--profile=") || other.starts_with("--perfil=") => {
                let idx = other.find('=').map(|i| i + 1).unwrap_or(0);
                let trimmed = other[idx..].trim();
                if trimmed.is_empty() {
                    return Err("El identificador de perfil no puede estar vacío.".to_string());
                }
                o.profile = Some(trimmed.to_string());
            }
            other => return Err(format!("Opción no reconocida para iniciar pruebas: '{}'. Usa `behemoth -help`.", other)),
        }
        i += 1;
    }
    Ok(o)
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let base = cwd();
    let mut target: PathBuf = base.clone();
    let mut explicit_agent = false;
    let mut no_color = std::env::var("NO_COLOR").map(|v| !v.trim().is_empty()).unwrap_or(false);
    let mut positionals: Vec<String> = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let a = raw[i].as_str();
        match a {
            "--target" | "--dir" | "--cwd" => {
                if let Some(v) = raw.get(i + 1) {
                    target = absolutize(v, &base);
                    i += 1;
                } else {
                    eprintln!("[FAIL] Falta la ruta después de {}.\n", a);
                    std::process::exit(2);
                }
            }
            "--no-color" => no_color = true,
            "--agent" => explicit_agent = true,
            other if other.starts_with("--target=") => {
                target = absolutize(&other["--target=".len()..], &base);
            }
            other if other.starts_with("--dir=") => {
                target = absolutize(&other["--dir=".len()..], &base);
            }
            _ => positionals.push(raw[i].clone()),
        }
        i += 1;
    }

    // Si el objetivo es un archivo (p. ej. abierto en un IDE), se opera sobre su carpeta.
    if target.is_file() {
        if let Some(parent) = target.parent() {
            target = parent.to_path_buf();
        }
    }

    let use_color = !no_color && std::io::stdout().is_terminal() && std::env::var("TERM").map(|t| t != "dumb").unwrap_or(true);
    util::set_color_enabled(use_color);

    let Some(cmd_raw) = positionals.first().cloned() else {
        // Modo interactivo: requiere sesión de terminal; con stdin cerrado sale limpiamente.
        if !std::io::stdin().is_terminal() && std::env::var("BEHEMOTH_INTERACTIVE").is_err() {
            // Aun sin TTY se acepta entrada por tubería (menú scriptado).
        }
        let opts = RunOptions {
            target: target.clone(),
            explicit_agent,
            ..RunOptions::new(target)
        };
        let code = runner::interactive_cli(&opts);
        std::process::exit(code);
    };
    let cmd = cmd_raw.to_lowercase();
    let rest: Vec<String> = positionals.iter().skip(1).cloned().collect();

    let code: i32 = match cmd.as_str() {
        "-help" | "--help" | "-h" | "help" | "ayuda" => {
            if let Some(topic) = rest.first() {
                print_help_topic(topic);
            } else {
                print_help();
            }
            0
        }
        "--version" | "-version" | "-v" | "version" => {
            println!("behemoth {}", version());
            0
        }
        "-start" | "start" => match parse_start_options(&target, &rest, explicit_agent) {
            Ok(o) => runner::start_cli(&o),
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                2
            }
        },
        "-restart" | "restart" => match parse_start_options(&target, &rest, explicit_agent) {
            Ok(o) => runner::restart_cli(&o),
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                2
            }
        },
        "-fix" | "fix" => match parse_start_options(&target, &rest, explicit_agent) {
            Ok(o) => runner::fix_cli(&o),
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                2
            }
        },
        "-stop" | "stop" => {
            let o = RunOptions {
                target: target.clone(),
                explicit_agent,
                ..RunOptions::new(target.clone())
            };
            runner::stop_cli(&target, &o, false)
        }
        "-explore" | "explore" => extra::explore_cli(&target),
        "-program" | "program" => extra::program_cli(&rest),
        "-history" | "history" => {
            if let Err(msg) = project_ctx::require_project(&target, "-history") {
                eprintln!("{}", msg);
                1
            } else {
                history::history_cli(&target, &rest)
            }
        }
        "-room" | "room" => {
            let o = RunOptions {
                target: target.clone(),
                explicit_agent,
                ..RunOptions::new(target.clone())
            };
            extra::room_cli(&target, &rest, &o)
        }
        "-unbox" | "unbox" => unbox::unbox_cli(&target, &rest, explicit_agent),
        "-alert" => ai::alerts_cli(&target, "alert", &rest),
        "-alerts" | "--alerts" => ai::alerts_cli(&target, "alerts", &rest),
        "-approve" | "--approve" => ai::alerts_cli(&target, "approve", &rest),
        "-deny" | "--deny" => ai::alerts_cli(&target, "deny", &rest),
        "-edit" | "--edit" => ai::alerts_cli(&target, "edit", &rest),
        "-exit" | "exit" | "salir" => 0,
        "qa" => qa::qa_cli(&rest),
        "scan" => scanner::scan_cli(&rest),
        "bench" => media::bench_cli(&rest),
        "contrast" => contrast_cli(&rest),
        other => {
            eprintln!("[FAIL] Comando no reconocido: '{}'.", other);
            eprintln!("Ejecuta `behemoth -help` para ver todos los comandos disponibles.");
            2
        }
    };

    let _ = std::io::stdout().flush();
    std::process::exit(code);
}
