//! Comandos complementarios del CLI: `-explore`, `-program` (catálogo y perfiles) y `-room`.
//!
//! Ninguno de estos comandos inicia, detiene ni continúa el programa de
//! pruebas, por lo que pueden ejecutarse fuera de un proyecto.

use crate::detect::{detect_project, package_dependency_details};
use crate::history;
use crate::json::Json;
use crate::plan::{build_plan, describe_action, program_catalog, ProgramItem, DOMAINS};
use crate::profiles;
use crate::room::{self, RoomConfig};
use crate::runner::RunOptions;
use crate::util::{bold, command_exists, cyan, dim, green, yellow};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// -explore
// ---------------------------------------------------------------------------

fn tool_version(program: &str, args: &[&str]) -> Option<String> {
    if !command_exists(program) {
        return None;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let out = crate::util::run_command(
        &crate::util::CommandSpec::new(program, &owned, &cwd).timeout(std::time::Duration::from_secs(10)),
    );
    if !out.ok {
        return Some("disponible".to_string());
    }
    let text = format!("{} {}", out.stdout, out.stderr);
    let first = text
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("disponible");
    Some(crate::util::tail_chars(first, 90))
}

fn collect_tools() -> Vec<(String, String, Option<String>)> {
    let checks: [(&str, &[&str]); 17] = [
        ("node", &["--version"]),
        ("npm", &["--version"]),
        ("pnpm", &["--version"]),
        ("yarn", &["--version"]),
        ("bun", &["--version"]),
        ("npx", &["--version"]),
        ("git", &["--version"]),
        ("docker", &["--version"]),
        ("cargo", &["--version"]),
        ("rustc", &["--version"]),
        ("go", &["version"]),
        ("python", &["--version"]),
        ("python3", &["--version"]),
        ("pip", &["--version"]),
        ("ffmpeg", &["-version"]),
        ("ffprobe", &["-version"]),
        ("playwright", &["--version"]),
    ];
    let mut found = Vec::new();
    for (name, args) in checks {
        if let Some(v) = tool_version(name, args) {
            found.push((name.to_string(), v, crate::util::resolve_program(name).map(|p| p.to_string_lossy().to_string())));
        }
    }
    found
}

/// `behemoth -explore`: informe completo de tecnologías, dependencias,
/// herramientas y pruebas ejecutables aunque la autodetección falle.
pub fn explore_cli(target: &Path) -> i32 {
    let canon = crate::util::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    println!("{}", bold("=== BEHEMOTH — EXPLORACIÓN COMPLETA (-explore) ==="));
    println!("Carpeta: {}", canon.display());
    if !canon.is_dir() {
        eprintln!("[FAIL] La carpeta no existe o no es accesible.");
        return 2;
    }
    let pctx = crate::project_ctx::resolve_project_context(&canon);
    if pctx.is_project {
        println!("Proyecto: sí ({})", pctx.reason);
    } else {
        println!("Proyecto: no ({}) — exploración de solo lectura", pctx.reason);
    }
    println!();

    // 1. Archivos y estructura principal
    let mut entries: Vec<String> = Vec::new();
    let mut dirs: Vec<String> = Vec::new();
    if let Ok(rd) = fs::read_dir(&canon) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if e.path().is_dir() {
                dirs.push(name);
            } else {
                entries.push(name);
            }
        }
    }
    entries.sort();
    dirs.sort();
    println!("{}", cyan("── Estructura de primer nivel ──"));
    println!("  Carpetas: {}", if dirs.is_empty() { "(ninguna)".to_string() } else { dirs.join(", ") });
    println!("  Archivos: {}", if entries.is_empty() { "(ninguno)".to_string() } else { entries.join(", ") });
    println!();

    // 2. Detección de stack
    let info = detect_project(&canon);
    println!("{}", cyan("── Tecnologías detectadas ──"));
    println!("  Tipo: {} ({})", info.kind, info.label);
    println!("  Lenguajes: {}", if info.languages.is_empty() { "ninguno detectado".to_string() } else { info.languages.join(", ") });
    println!("  Frameworks: {}", if info.frameworks.is_empty() { "ninguno detectado".to_string() } else { info.frameworks.join(", ") });
    if let Some(n) = &info.package_name {
        println!("  Paquete: {} {}", n, info.package_version.clone().unwrap_or_default());
    }
    println!(
        "  Señales: package.json={} · node_modules={} · @playwright/test={} · src/={} · public/={} · tests/={} · dist/={}",
        info.has_package_json,
        info.has_node_modules,
        info.has_playwright,
        info.has_src,
        info.has_public,
        info.has_tests_dir,
        canon.join("dist").is_dir()
    );
    for marker in ["Cargo.toml", "go.mod", "pyproject.toml", "requirements.txt", "composer.json", "pom.xml", "Gemfile", "build.gradle", "index.html", "Dockerfile"] {
        if canon.join(marker).exists() {
            println!("  Marcador presente: {}", marker);
        }
    }
    if !info.notes.is_empty() {
        for n in &info.notes {
            println!("  Nota: {}", n);
        }
    }
    println!();

    // 3. Dependencias
    let deps = package_dependency_details(&canon);
    println!("{}", cyan("── Dependencias declaradas en package.json ──"));
    if deps.is_empty() {
        println!("  (sin dependencias de package.json)");
    } else {
        for (name, ver) in &deps {
            println!("  - {} @ {}", name, ver);
        }
    }
    if info.has_package_json {
        if let Ok(text) = fs::read_to_string(canon.join("package.json")) {
            if let Ok(v) = Json::parse(&text) {
                if let Some(scripts) = v.get("scripts").and_then(Json::as_object) {
                    println!("  Scripts:");
                    for (k, val) in scripts {
                        if let Some(cmd) = val.as_str() {
                            println!("    - {}: {}", k, cmd);
                        }
                    }
                }
            }
        }
    }
    println!();

    // 4. Herramientas disponibles
    let tools = collect_tools();
    println!("{}", cyan("── Herramientas disponibles en este equipo ──"));
    for (name, version, path) in &tools {
        println!("  [OK] {} · {} · {}", name, version, path.clone().unwrap_or_default());
    }
    let missing = ["node", "npm", "git", "docker", "cargo", "go", "python", "ffmpeg"];
    let missing_list: Vec<&str> = missing
        .iter()
        .filter(|m| !tools.iter().any(|(n, _, _)| n == *m))
        .cloned()
        .collect();
    if !missing_list.is_empty() {
        println!("  No encontradas: {}", missing_list.join(", "));
    }
    println!();

    // 5. Perfiles de pruebas (generic + personalizados)
    println!("{}", cyan("── Perfiles de pruebas disponibles ──"));
    match profiles::list_profiles() {
        Ok(list) => {
            for p in &list {
                let applies = p.applies_to(&info.kind);
                println!(
                    "  - {} [{}] · {} · tipos: {} · aplica a este proyecto ({}): {} · {} comando(s)",
                    p.id,
                    p.source_label(),
                    p.effective_name(),
                    p.kinds_label(),
                    info.kind,
                    if applies { "sí" } else { "no" },
                    p.commands.len()
                );
            }
        }
        Err(e) => println!("  {}", yellow(&format!("[AVISO] No se pudieron leer los perfiles: {}", e))),
    }
    println!("  Gestión: behemoth -program profile help · Ejecutar con un perfil: behemoth -start --profile <id>");
    println!();

    // 6. Pruebas ejecutables (plan normal y plan completo)
    let plan_std = build_plan(&canon, &info, false);
    let plan_full = build_plan(&canon, &info, true);
    let docker_ok = room::docker_available();
    println!("{}", cyan("── Pruebas ejecutables detectadas ──"));
    if plan_full.is_empty() {
        println!("  No se detectaron pruebas ejecutables. Aun así puedes revisar el stack y las herramientas anteriores.");
    }
    let mut json_tests: Vec<Json> = Vec::new();
    for (i, item) in plan_full.iter().enumerate() {
        let in_std = plan_std.iter().any(|s| s.id == item.id);
        let estado = if !in_std { "solo con --full" } else { "ejecutable en -start" };
        println!(
            "  {:>2}. [{}] {} · {} · requisito: {} · {}",
            i + 1,
            estado,
            item.name,
            item.domain_name(),
            item.requirement_label(),
            describe_action(&item.action)
        );
        json_tests.push(Json::obj(vec![
            ("id", Json::s(item.id.clone())),
            ("name", Json::s(item.name.clone())),
            ("domain", Json::s(item.domain_name())),
            ("runsInStart", Json::Bool(in_std)),
            ("requiresFull", Json::Bool(item.requires_full)),
            ("requirement", Json::s(item.requirement_label())),
            ("action", Json::s(describe_action(&item.action))),
            ("what", Json::s(item.what.clone())),
            ("how", Json::s(item.how.clone())),
            ("why", Json::s(item.why.clone())),
        ]));
    }
    println!();

    // 7. Room
    let cfg = room::load(&canon);
    println!("{}", cyan("── Room de pruebas ──"));
    println!(
        "  Docker disponible: {} · room '{}' · modo solicitado: {} · imagen: {} (base {})",
        if docker_ok { "sí" } else { "no" },
        cfg.name,
        cfg.mode,
        cfg.image,
        cfg.base_image
    );
    println!("  Configuración: {}", room::room_config_path(&canon).display());
    println!();

    let ready = !plan_std.is_empty();
    println!(
        "DICTAMEN FINAL: {}",
        if ready {
            green(&format!("EXPLORACIÓN COMPLETA — {} prueba(s) ejecutables con -start, {} con --full", plan_std.len(), plan_full.len()))
        } else {
            yellow("EXPLORACIÓN COMPLETA — sin pruebas ejecutables detectadas automáticamente")
        }
    );

    if pctx.is_project {
        let report = Json::obj(vec![
            ("tool", Json::s("behemoth")),
            ("version", Json::s(env!("CARGO_PKG_VERSION"))),
            ("target", Json::s(canon.to_string_lossy().to_string())),
            ("timestamp", Json::s(crate::util::iso8601_now())),
            ("project", Json::Bool(true)),
            ("stack", info.to_json()),
            ("languages", Json::str_arr(&info.languages)),
            ("frameworks", Json::str_arr(&info.frameworks)),
            ("signals", Json::obj(vec![
                ("hasPackageJson", Json::Bool(info.has_package_json)),
                ("hasNodeModules", Json::Bool(info.has_node_modules)),
                ("hasPlaywright", Json::Bool(info.has_playwright)),
                ("hasSrc", Json::Bool(info.has_src)),
                ("hasPublic", Json::Bool(info.has_public)),
                ("hasTestsDir", Json::Bool(info.has_tests_dir)),
                ("hasDist", Json::Bool(canon.join("dist").is_dir())),
            ])),
            (
                "dependencies",
                Json::Arr(
                    deps.iter()
                        .map(|(n, v)| Json::obj(vec![("name", Json::s(n.clone())), ("version", Json::s(v.clone()))]))
                        .collect(),
                ),
            ),
            (
                "tools",
                Json::Arr(
                    tools
                        .iter()
                        .map(|(n, v, p)| {
                            Json::obj(vec![
                                ("name", Json::s(n.clone())),
                                ("version", Json::s(v.clone())),
                                ("path", Json::opt_s(p.clone())),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "profiles",
                Json::Arr(
                    profiles::list_profiles()
                        .unwrap_or_default()
                        .iter()
                        .map(|p| {
                            Json::obj(vec![
                                ("id", Json::s(p.id.clone())),
                                ("name", Json::s(p.effective_name())),
                                ("kinds", Json::str_arr(&p.kinds)),
                                ("builtin", Json::Bool(p.builtin)),
                                ("applies", Json::Bool(p.applies_to(&info.kind))),
                                ("commands", Json::Int(p.commands.len() as i64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("runnableTests", Json::Arr(json_tests)),
            ("counts", Json::obj(vec![
                ("start", Json::Int(plan_std.len() as i64)),
                ("full", Json::Int(plan_full.len() as i64)),
            ])),
            ("room", cfg.to_json()),
            ("dockerAvailable", Json::Bool(docker_ok)),
        ]);
        let path = history::explore_path(&canon);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::write(&path, format!("{}\n", report.to_string_pretty())) {
            Ok(()) => println!("Informe JSON guardado en: {}", path.display()),
            Err(e) => println!("{} No se pudo guardar {}: {}", yellow("[AVISO]"), path.display(), e),
        }
    }
    if ready {
        0
    } else {
        1
    }
}

// ---------------------------------------------------------------------------
// -program
// ---------------------------------------------------------------------------

fn print_program_item(i: usize, item: &ProgramItem, show_domain: bool) {
    println!("  {:>2}. {} · {}", i, item.name, dim(&format!("[{}]", item.id)));
    if show_domain {
        println!("      Dominio: {}", DOMAINS[item.domain]);
    }
    println!("      Qué busca: {}", item.what);
    println!("      Cómo se evalúa: {}", item.how);
    println!("      Cuándo se evalúa: {}", item.when);
    println!("      Por qué se evalúa así: {}", item.why);
    println!("      Extras: {}", item.extra);
    println!();
}

fn program_item_json(item: &ProgramItem) -> Json {
    Json::obj(vec![
        ("id", Json::s(item.id.clone())),
        ("domainIndex", Json::Int(item.domain as i64)),
        ("domain", Json::s(DOMAINS[item.domain])),
        ("name", Json::s(item.name.clone())),
        ("what", Json::s(item.what.clone())),
        ("how", Json::s(item.how.clone())),
        ("when", Json::s(item.when.clone())),
        ("why", Json::s(item.why.clone())),
        ("extra", Json::s(item.extra.clone())),
    ])
}

/// `behemoth -program [--dominio N] [--json]`
pub fn program_cli(args: &[String]) -> i32 {
    if let Some(first) = args.first() {
        let f = first.trim().to_lowercase();
        if matches!(f.as_str(), "profile" | "profiles" | "perfil" | "perfiles") {
            return crate::profiles_cli::profile_cli(&args[1..]);
        }
    }
    let catalog = program_catalog();
    let as_json = args.iter().any(|a| a == "--json");
    let domain_filter: Option<usize> = args
        .iter()
        .position(|a| a == "--dominio" || a == "--domain" || a == "-d")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.trim().trim_end_matches('.').parse::<usize>().ok())
        .filter(|n| (1..=DOMAINS.len()).contains(n));

    if args.iter().any(|a| a == "--dominios" || a == "--domains") {
        for (i, d) in DOMAINS.iter().enumerate() {
            let n = catalog.iter().filter(|c| c.domain == i).count();
            println!("{:<50} {} prueba(s)", d, n);
        }
        return 0;
    }

    if let Some(n) = domain_filter {
        let idx = n - 1;
        let items: Vec<&ProgramItem> = catalog.iter().filter(|c| c.domain == idx).collect();
        if as_json {
            let arr = Json::Arr(items.iter().map(|it| program_item_json(it)).collect());
            println!("{}", arr.to_string_pretty());
            return 0;
        }
        println!("{}", bold(&format!("=== BEHEMOTH — DOMINIO {} ===", DOMAINS[idx])));
        println!("{} prueba(s) en este dominio:\n", items.len());
        for (i, it) in items.iter().enumerate() {
            print_program_item(i + 1, it, false);
        }
        println!("Total: {} prueba(s) en el dominio {}.", items.len(), n);
        return 0;
    }

    if as_json {
        let doc = Json::obj(vec![
            ("tool", Json::s("behemoth")),
            ("version", Json::s(env!("CARGO_PKG_VERSION"))),
            ("totalTests", Json::Int(catalog.len() as i64)),
            (
                "domains",
                Json::Arr(
                    DOMAINS
                        .iter()
                        .enumerate()
                        .map(|(i, d)| {
                            Json::obj(vec![
                                ("index", Json::Int((i + 1) as i64)),
                                ("name", Json::s(*d)),
                                ("tests", Json::Arr(catalog.iter().filter(|c| c.domain == i).map(program_item_json).collect())),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("tests", Json::Arr(catalog.iter().map(program_item_json).collect())),
        ]);
        println!("{}", doc.to_string_pretty());
        return 0;
    }

    println!("{}", bold("=== BEHEMOTH — PROGRAMA COMPLETO DE PRUEBAS (-program) ==="));
    println!(
        "{} dominios · {} pruebas en el catálogo · perfil incorporado genérico multiaplicación · versión {}",
        DOMAINS.len(),
        catalog.len(),
        env!("CARGO_PKG_VERSION")
    );
    println!(
        "{}",
        dim("Perfiles de pruebas: behemoth -program profile help · Ejecutar con un perfil: behemoth -start --profile <id>")
    );
    println!(
        "{}",
        dim("Filtra por dominio con: behemoth -program --dominio <1-13> · solo la lista: behemoth -program --dominios · JSON: behemoth -program --json")
    );
    println!();
    for (i, d) in DOMAINS.iter().enumerate() {
        let items: Vec<&ProgramItem> = catalog.iter().filter(|c| c.domain == i).collect();
        println!("{}", cyan(&format!("══ {} — {} prueba(s) ══", d, items.len())));
        if items.is_empty() {
            println!("  (sin pruebas registradas en este dominio)\n");
            continue;
        }
        println!();
        for (j, it) in items.iter().enumerate() {
            print_program_item(j + 1, it, false);
        }
    }
    println!(
        "Perfiles de pruebas: el incorporado 'generic' cubre cualquier tipo de aplicación (front, back, fullstack, static, library, unknown) y los perfiles personalizados añaden comandos propios. Gestión: behemoth -program profile list"
    );
    println!(
        "\nTotal: {} prueba(s) en {} dominios. Las pruebas que requieren servidor, node_modules, dist/ o herramientas concretas se omiten con aviso cuando el entorno no las ofrece; las largas solo se ejecutan con `behemoth -start --full`.",
        catalog.len(),
        DOMAINS.len()
    );
    0
}

// ---------------------------------------------------------------------------
// -room
// ---------------------------------------------------------------------------

fn docker_state(name: &str) -> Option<String> {
    if !room::docker_available() {
        return None;
    }
    let cwd = std::env::temp_dir();
    let args = vec![
        "inspect".to_string(),
        "--format".to_string(),
        "{{.State.Status}}".to_string(),
        name.to_string(),
    ];
    let out = crate::util::run_command(
        &crate::util::CommandSpec::new("docker", &args, &cwd).timeout(std::time::Duration::from_secs(8)),
    );
    if out.ok {
        let s = out.stdout.trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    } else {
        None
    }
}

fn room_help() {
    println!("{}", bold("Edición granular de la room (behemoth -room <subcomando>):"));
    println!("  (sin subcomando) | show [--json]      Mostrar información y configuración de la room");
    println!("  status                                Estado de Docker y del contenedor de la room");
    println!("  dockerfile                            Ver el Dockerfile que se generaría");
    println!("  edit                                  Mostrar la ruta de room.json para editarla a mano");
    println!("  set-mode <auto|docker|local>          Modo de la room (auto usa Docker si está disponible)");
    println!("  set-name <nombre>                     Nombre del contenedor");
    println!("  set-image <imagen>                    Imagen propia de la room (por defecto behemoth-room:local)");
    println!("  set-base-image <imagen>               Imagen base del Dockerfile (por defecto node:22-bookworm)");
    println!("  set-workdir </ruta>                   Directorio de trabajo dentro del contenedor");
    println!("  set-base-url <url|none>               URL externa que usarán las pruebas en lugar de levantar servidor");
    println!("  set-server-port <puerto|none>         Puerto preferido para el servidor de pruebas local");
    println!("  set-keep-alive <true|false>           Mantener el contenedor arrancado al terminar las pruebas");
    println!("  add-package <paquete>                 Añadir paquete apt a la imagen (ej.: ffmpeg)");
    println!("  remove-package <paquete>              Quitar paquete apt de la imagen");
    println!("  set-packages <p1,p2,...>              Reemplazar la lista completa de paquetes apt");
    println!("  set-env <CLAVE=VALOR>                 Añadir o cambiar una variable de entorno de la room");
    println!("  remove-env <CLAVE>                    Quitar una variable de entorno");
    println!("  add-port <host:contenedor>            Publicar un puerto del contenedor en el host");
    println!("  remove-port <host:contenedor>         Dejar de publicar un puerto");
    println!("  add-mount <origen:destino[:ro]>       Añadir un montaje adicional (-v) al contenedor");
    println!("  remove-mount <origen:destino[:ro]>    Quitar un montaje adicional");
    println!("  clear-mounts                          Quitar todos los montajes adicionales");
    println!("  add-docker-arg <arg>                  Añadir un argumento extra a `docker run`");
    println!("  remove-docker-arg <arg>               Quitar un argumento extra");
    println!("  clear-docker-args                     Quitar todos los argumentos extra");
    println!("  start | up                            Arrancar (o reutilizar) la room ahora");
    println!("  stop | down                           Detener el contenedor de la room");
    println!("  apply | recreate                      Recrear la room con la configuración actual");
    println!("  remove | rm                           Eliminar el contenedor de la room");
    println!("  reset                                 Restaurar la configuración por defecto");
}

fn room_value(args: &[String], idx: usize, usage: &str) -> Result<String, String> {
    match args.get(idx + 1) {
        Some(v) if !v.trim().is_empty() => Ok(v.trim().to_string()),
        _ => Err(format!("Falta el valor. Uso: behemoth -room {}", usage)),
    }
}

/// `behemoth -room [subcomando]` — información y edición granular de la room.
pub fn room_cli(target: &Path, args: &[String], opts: &RunOptions) -> i32 {
    let canon = crate::util::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    let pctx = crate::project_ctx::resolve_project_context(&canon);
    let cmd = args.first().map(|s| s.to_lowercase()).unwrap_or_else(|| "show".to_string());
    let as_json = args.iter().any(|a| a == "--json");

    if cmd == "help" || cmd == "--help" || cmd == "-h" || cmd == "-help" {
        room_help();
        return 0;
    }

    let mut cfg = room::load(&canon);
    if let Some(m) = opts.room_mode.clone() {
        if matches!(m.as_str(), "auto" | "docker" | "local") {
            cfg.mode = m;
        }
    }

    // Subcomandos informativos (permitidos fuera de un proyecto).
    match cmd.as_str() {
        "show" | "info" | "status" | "dockerfile" | "edit" => {}
        _ if !pctx.is_project => {
            eprintln!("{}", crate::project_ctx::outside_project_message(&format!("-room {}", cmd), &pctx));
            eprintln!("Dentro de un proyecto podrás editar la room con: behemoth -room help");
            return 1;
        }
        _ => {}
    }

    if cmd == "dockerfile" {
        println!("{}", room::dockerfile_preview(&cfg));
        return 0;
    }
    if cmd == "edit" {
        let path = room::room_config_path(&canon);
        if !path.is_file() {
            let _ = cfg.save(&canon);
        }
        println!("Edita la configuración de la room en: {}", path.display());
        println!("Cuando termines, valídala y recrea la room con: behemoth -room apply");
        return 0;
    }
    if cmd == "show" || cmd == "info" {
        let docker_ok = room::docker_available();
        let state = docker_state(&cfg.name);
        let effective = if cfg.mode == "auto" {
            if docker_ok { "docker" } else { "local" }
        } else {
            cfg.mode.as_str()
        };
        if as_json {
            let doc = Json::obj(vec![
                ("config", cfg.to_json()),
                ("configPath", Json::s(room::room_config_path(&canon).to_string_lossy().to_string())),
                ("dockerAvailable", Json::Bool(docker_ok)),
                ("containerState", Json::opt_s(state)),
                ("containerId", Json::opt_s(room::room_container_id(&canon, &cfg))),
                ("dockerfile", Json::s(room::dockerfile_preview(&cfg))),
                ("effectiveMode", Json::s(effective)),
            ]);
            println!("{}", doc.to_string_pretty());
            return 0;
        }
        println!("{}", bold("=== BEHEMOTH — ROOM DE PRUEBAS ==="));
        println!("Proyecto: {}", canon.display());
        if !pctx.is_project {
            println!("{}", yellow("Fuera de un proyecto: la room se muestra con su configuración por defecto (solo informativo)."));
        }
        println!("Configuración: {}", room::room_config_path(&canon).display());
        println!();
        println!("{}", cyan("── Entorno ──"));
        println!(
            "  Docker: {} · modo solicitado: {} · modo efectivo: {}",
            if docker_ok { "disponible" } else { "no disponible" },
            cfg.mode,
            effective
        );
        println!(
            "  Contenedor: {} · estado: {} · id: {}",
            cfg.name,
            state.clone().unwrap_or_else(|| "no existe / Docker no disponible".to_string()),
            room::room_container_id(&canon, &cfg).unwrap_or_else(|| "(ninguno)".to_string())
        );
        println!("  Imagen de la room: {} · imagen base: {}", cfg.image, cfg.base_image);
        println!("  Directorio de trabajo en el contenedor: {}", cfg.workdir);
        println!("  Mantener contenedor al terminar (keepAlive): {}", cfg.keep_alive);
        println!();
        println!("{}", cyan("── Configuración granular ──"));
        println!("  Paquetes apt de la room: {}", if cfg.install.is_empty() { "(ninguno; la imagen base ya trae git, curl, python3, make y compiladores)".to_string() } else { cfg.install.join(" ") });
        println!("  Variables de entorno:");
        if cfg.env.is_empty() {
            println!("    (ninguna)");
        } else {
            for (k, v) in &cfg.env {
                println!("    {}={}", k, v);
            }
        }
        println!("  Puertos publicados:");
        if cfg.ports.is_empty() {
            println!("    (ninguno)");
        } else {
            for (h, c) in &cfg.ports {
                println!("    host {} -> contenedor {}", h, c);
            }
        }
        println!("  URL base externa: {}", cfg.base_url.clone().unwrap_or_else(|| "(ninguna; Behemoth levanta el servidor)".to_string()));
        println!("  Puerto del servidor de pruebas: {}", cfg.server_port.map(|p| p.to_string()).unwrap_or_else(|| "(automático)".to_string()));
        println!("  Montajes adicionales: {}", if cfg.mounts.is_empty() { "(ninguno)".to_string() } else { cfg.mounts.join(" · ") });
        println!("  Argumentos extra de docker run: {}", if cfg.docker_args.is_empty() { "(ninguno)".to_string() } else { cfg.docker_args.join(" ") });
        println!();
        println!("{}", cyan("── Dockerfile generado ──"));
        for l in room::dockerfile_preview(&cfg).lines() {
            println!("  {}", l);
        }
        println!();
        if let Some(last) = crate::unbox::load_last_report() {
            println!(
                "Último -unbox: {} · modo {} · listo: {} · revisar con: behemoth -unbox --status",
                last.timestamp,
                last.mode,
                if last.ready { "sí" } else { "no" }
            );
            println!();
        }
        room_help();
        return 0;
    }

    let agent = crate::ai::detect_agent(opts.explicit_agent);
    let mut alert_note: Option<String> = None;
    let mut changed = false;
    let mut result: i32 = 0;

    let mut save_and_report = |cfg: &RoomConfig, what: &str, target: &Path, alert_note: &mut Option<String>| -> bool {
        match cfg.save(target) {
            Ok(()) => {
                println!("{} {}", green("[OK]"), what);
                println!("  Configuración guardada en: {}", room::room_config_path(target).display());
                println!("  Para aplicar los cambios en el contenedor: behemoth -room apply");
                *alert_note = Some(what.to_string());
                true
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                false
            }
        }
    };

    match cmd.as_str() {
        "set-mode" => match room_value(args, 0, "set-mode <auto|docker|local>") {
            Ok(v) if matches!(v.as_str(), "auto" | "docker" | "local") => {
                cfg.mode = v.clone();
                changed = save_and_report(&cfg, &format!("Modo de la room cambiado a '{}'", v), &canon, &mut alert_note);
            }
            Ok(v) => {
                eprintln!("[FAIL] Modo inválido '{}'. Usa auto, docker o local.", v);
                result = 2;
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "set-name" => match room_value(args, 0, "set-name <nombre>") {
            Ok(v) if room::is_valid_name(&v) => {
                cfg.name = v.clone();
                changed = save_and_report(&cfg, &format!("Nombre de la room cambiado a '{}'", v), &canon, &mut alert_note);
            }
            Ok(v) => {
                eprintln!("[FAIL] Nombre inválido '{}': usa letras, números, '.', '_' o '-' (máx. 64, empezando por letra o número).", v);
                result = 2;
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "set-image" => match room_value(args, 0, "set-image <imagen>") {
            Ok(v) if room::is_valid_image(&v) => {
                cfg.image = v.clone();
                changed = save_and_report(&cfg, &format!("Imagen de la room cambiada a '{}'", v), &canon, &mut alert_note);
            }
            Ok(v) => {
                eprintln!("[FAIL] Imagen inválida '{}'.", v);
                result = 2;
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "set-base-image" => match room_value(args, 0, "set-base-image <imagen>") {
            Ok(v) if room::is_valid_image(&v) => {
                cfg.base_image = v.clone();
                changed = save_and_report(&cfg, &format!("Imagen base cambiada a '{}' (se reconstruirá la imagen de la room)", v), &canon, &mut alert_note);
            }
            Ok(v) => {
                eprintln!("[FAIL] Imagen inválida '{}'.", v);
                result = 2;
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "set-workdir" => match room_value(args, 0, "set-workdir </ruta>") {
            Ok(v) if v.starts_with('/') => {
                cfg.workdir = v.clone();
                changed = save_and_report(&cfg, &format!("Workdir de la room cambiado a '{}'", v), &canon, &mut alert_note);
            }
            Ok(v) => {
                eprintln!("[FAIL] El workdir debe ser una ruta absoluta dentro del contenedor (empezar por '/'): '{}'.", v);
                result = 2;
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "set-base-url" => match room_value(args, 0, "set-base-url <url|none>") {
            Ok(v) if v == "none" || v == "ninguna" || v == "null" => {
                cfg.base_url = None;
                changed = save_and_report(&cfg, "URL base externa eliminada (Behemoth levantará el servidor)", &canon, &mut alert_note);
            }
            Ok(v) if v.starts_with("http://") || v.starts_with("https://") => {
                cfg.base_url = Some(v.trim_end_matches('/').to_string());
                changed = save_and_report(&cfg, &format!("URL base externa cambiada a '{}'", v.trim_end_matches('/')), &canon, &mut alert_note);
            }
            Ok(v) => {
                eprintln!("[FAIL] URL inválida '{}': debe empezar por http:// o https:// (o usa 'none').", v);
                result = 2;
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "set-server-port" => match room_value(args, 0, "set-server-port <puerto|none>") {
            Ok(v) if v == "none" || v == "ninguna" || v == "auto" => {
                cfg.server_port = None;
                changed = save_and_report(&cfg, "Puerto del servidor de pruebas: automático", &canon, &mut alert_note);
            }
            Ok(v) => match v.parse::<u16>() {
                Ok(p) if p >= 1 => {
                    cfg.server_port = Some(p);
                    changed = save_and_report(&cfg, &format!("Puerto del servidor de pruebas cambiado a {}", p), &canon, &mut alert_note);
                }
                _ => {
                    eprintln!("[FAIL] Puerto inválido '{}'. Usa un número entre 1 y 65535 o 'none'.", v);
                    result = 2;
                }
            },
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "set-keep-alive" => match room_value(args, 0, "set-keep-alive <true|false>") {
            Ok(v) => {
                let lower = v.to_lowercase();
                if matches!(lower.as_str(), "true" | "1" | "si" | "sí" | "on") {
                    cfg.keep_alive = true;
                } else if matches!(lower.as_str(), "false" | "0" | "no" | "off") {
                    cfg.keep_alive = false;
                } else {
                    eprintln!("[FAIL] Valor inválido '{}'. Usa true o false.", v);
                    return 2;
                }
                changed = save_and_report(&cfg, &format!("keepAlive cambiado a {}", cfg.keep_alive), &canon, &mut alert_note);
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "add-package" | "add-pkg" => match room_value(args, 0, "add-package <paquete>") {
            Ok(v) if room::is_valid_package(&v) => {
                if cfg.install.iter().any(|p| p == &v) {
                    println!("El paquete '{}' ya estaba en la lista.", v);
                } else {
                    cfg.install.push(v.clone());
                    changed = save_and_report(&cfg, &format!("Paquete '{}' añadido a la imagen de la room", v), &canon, &mut alert_note);
                }
            }
            Ok(v) => {
                eprintln!("[FAIL] Nombre de paquete inválido '{}'.", v);
                result = 2;
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "remove-package" | "remove-pkg" => match room_value(args, 0, "remove-package <paquete>") {
            Ok(v) => {
                let before = cfg.install.len();
                cfg.install.retain(|p| p != &v);
                if cfg.install.len() == before {
                    println!("El paquete '{}' no estaba en la lista.", v);
                } else {
                    changed = save_and_report(&cfg, &format!("Paquete '{}' quitado de la imagen de la room", v), &canon, &mut alert_note);
                }
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "set-packages" => match room_value(args, 0, "set-packages <p1,p2,...>") {
            Ok(v) => {
                let pkgs: Vec<String> = v
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if let Some(bad) = pkgs.iter().find(|p| !room::is_valid_package(p)) {
                    eprintln!("[FAIL] Nombre de paquete inválido '{}'.", bad);
                    result = 2;
                } else {
                    cfg.install = pkgs;
                    changed = save_and_report(&cfg, &format!("Lista de paquetes de la room establecida: {}", if cfg.install.is_empty() { "(vacía)".to_string() } else { cfg.install.join(" ") }), &canon, &mut alert_note);
                }
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "set-env" => match room_value(args, 0, "set-env <CLAVE=VALOR>") {
            Ok(v) => match v.split_once('=') {
                Some((k, val)) if room::is_valid_env_key(k.trim()) => {
                    let k = k.trim().to_string();
                    let val = val.to_string();
                    if let Some(pair) = cfg.env.iter_mut().find(|(key, _)| key == &k) {
                        pair.1 = val.clone();
                    } else {
                        cfg.env.push((k.clone(), val.clone()));
                    }
                    changed = save_and_report(&cfg, &format!("Variable de entorno {} actualizada", k), &canon, &mut alert_note);
                }
                _ => {
                    eprintln!("[FAIL] Formato inválido '{}'. Usa CLAVE=VALOR (la clave empieza por letra o '_' y solo usa letras, números y '_').", v);
                    result = 2;
                }
            },
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "remove-env" | "unset-env" => match room_value(args, 0, "remove-env <CLAVE>") {
            Ok(v) => {
                let before = cfg.env.len();
                cfg.env.retain(|(k, _)| k != &v);
                if cfg.env.len() == before {
                    println!("La variable '{}' no estaba definida.", v);
                } else {
                    changed = save_and_report(&cfg, &format!("Variable de entorno {} eliminada", v), &canon, &mut alert_note);
                }
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "add-port" => match room_value(args, 0, "add-port <host:contenedor>") {
            Ok(v) => {
                let parsed = v.split_once(':').and_then(|(h, c)| Some((h.parse::<u16>().ok()?, c.parse::<u16>().ok()?)));
                match parsed {
                    Some((h, c)) if h >= 1 && c >= 1 => {
                        if cfg.ports.contains(&(h, c)) {
                            println!("El puerto {}:{} ya estaba publicado.", h, c);
                        } else {
                            cfg.ports.push((h, c));
                            changed = save_and_report(&cfg, &format!("Puerto publicado: host {} -> contenedor {}", h, c), &canon, &mut alert_note);
                        }
                    }
                    _ => {
                        eprintln!("[FAIL] Formato inválido '{}'. Usa host:contenedor (por ejemplo 3000:3000).", v);
                        result = 2;
                    }
                }
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "remove-port" => match room_value(args, 0, "remove-port <host:contenedor>") {
            Ok(v) => {
                let parsed = v.split_once(':').and_then(|(h, c)| Some((h.parse::<u16>().ok()?, c.parse::<u16>().ok()?)));
                if let Some(pair) = parsed {
                    let before = cfg.ports.len();
                    cfg.ports.retain(|p| p != &pair);
                    if cfg.ports.len() == before {
                        println!("El puerto {}:{} no estaba publicado.", pair.0, pair.1);
                    } else {
                        changed = save_and_report(&cfg, &format!("Puerto retirado: host {} -> contenedor {}", pair.0, pair.1), &canon, &mut alert_note);
                    }
                } else {
                    eprintln!("[FAIL] Formato inválido '{}'. Usa host:contenedor.", v);
                    result = 2;
                }
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "add-mount" => match room_value(args, 0, "add-mount <origen:destino[:ro]>") {
            Ok(v) => {
                if !v.contains(':') || v.starts_with('-') || v.contains(char::is_whitespace) {
                    eprintln!("[FAIL] Montaje inválido '{}'. Usa origen:destino o origen:destino:ro (sin espacios).", v);
                    result = 2;
                } else if cfg.mounts.contains(&v) {
                    println!("El montaje '{}' ya estaba configurado.", v);
                } else {
                    cfg.mounts.push(v.clone());
                    changed = save_and_report(&cfg, &format!("Montaje añadido: {}", v), &canon, &mut alert_note);
                }
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "remove-mount" => match room_value(args, 0, "remove-mount <origen:destino[:ro]>") {
            Ok(v) => {
                let before = cfg.mounts.len();
                cfg.mounts.retain(|m| m != &v);
                if cfg.mounts.len() == before {
                    println!("El montaje '{}' no estaba configurado.", v);
                } else {
                    changed = save_and_report(&cfg, &format!("Montaje retirado: {}", v), &canon, &mut alert_note);
                }
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "clear-mounts" => {
            cfg.mounts.clear();
            changed = save_and_report(&cfg, "Montajes adicionales eliminados", &canon, &mut alert_note);
        }
        "add-docker-arg" => match room_value(args, 0, "add-docker-arg <arg>") {
            Ok(v) => {
                if cfg.docker_args.contains(&v) {
                    println!("El argumento '{}' ya estaba configurado.", v);
                } else {
                    cfg.docker_args.push(v.clone());
                    changed = save_and_report(&cfg, &format!("Argumento de docker run añadido: {}", v), &canon, &mut alert_note);
                }
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "remove-docker-arg" => match room_value(args, 0, "remove-docker-arg <arg>") {
            Ok(v) => {
                let before = cfg.docker_args.len();
                cfg.docker_args.retain(|a| a != &v);
                if cfg.docker_args.len() == before {
                    println!("El argumento '{}' no estaba configurado.", v);
                } else {
                    changed = save_and_report(&cfg, &format!("Argumento de docker run retirado: {}", v), &canon, &mut alert_note);
                }
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                result = 2;
            }
        },
        "clear-docker-args" => {
            cfg.docker_args.clear();
            changed = save_and_report(&cfg, "Argumentos extra de docker run eliminados", &canon, &mut alert_note);
        }
        "reset" => {
            let fresh = RoomConfig::defaults(&canon);
            match fresh.save(&canon) {
                Ok(()) => {
                    println!("{} Room restaurada a la configuración por defecto.", green("[OK]"));
                    println!("  {}", room::room_config_path(&canon).display());
                    alert_note = Some("Room restaurada a la configuración por defecto".to_string());
                    changed = true;
                }
                Err(e) => {
                    eprintln!("[FAIL] {}", e);
                    result = 1;
                }
            }
        }
        "start" | "up" => {
            let _ = cfg.save(&canon);
            match room::start_room(&canon, &cfg) {
                Ok(rt) => {
                    println!(
                        "{} Room '{}' activa · modo solicitado: {} · modo activo: {} · estado: {}",
                        green("[OK]"),
                        rt.name,
                        rt.requested_mode,
                        rt.active_mode,
                        rt.status
                    );
                    if let Some(cid) = &rt.container_id {
                        println!("  Contenedor: {} (id {})", rt.name, cid);
                    }
                    for n in &rt.notes {
                        println!("  Aviso: {}", n);
                    }
                    alert_note = Some(format!("Room '{}' arrancada (modo activo {})", rt.name, rt.active_mode));
                }
                Err(e) => {
                    eprintln!("[FAIL] No se pudo arrancar la room: {}", e);
                    result = 1;
                }
            }
        }
        "stop" | "down" => {
            let mut effective = cfg.clone();
            if effective.mode == "local" {
                effective.mode = "docker".to_string();
            }
            let notes = room::stop_room(&canon, &effective, false);
            if notes.is_empty() {
                println!("No había ningún contenedor de la room en ejecución.");
            } else {
                for n in &notes {
                    println!("- {}", n);
                }
            }
            alert_note = Some(format!("Room '{}' detenida", cfg.name));
        }
        "remove" | "rm" => {
            let mut effective = cfg.clone();
            if effective.mode == "local" {
                effective.mode = "docker".to_string();
            }
            let notes = room::stop_room(&canon, &effective, true);
            if notes.is_empty() {
                println!("No existía ningún contenedor de la room que eliminar.");
            } else {
                for n in &notes {
                    println!("- {}", n);
                }
            }
            alert_note = Some(format!("Contenedor de la room '{}' eliminado", cfg.name));
        }
        "apply" | "recreate" | "rebuild" => {
            let _ = cfg.save(&canon);
            match room::apply_room(&canon, &cfg) {
                Ok(rt) => {
                    println!(
                        "{} Room '{}' recreada · modo activo: {} · estado: {}",
                        green("[OK]"),
                        rt.name,
                        rt.active_mode,
                        rt.status
                    );
                    if let Some(cid) = &rt.container_id {
                        println!("  Contenedor: {} (id {})", rt.name, cid);
                    }
                    for n in &rt.notes {
                        println!("  Aviso: {}", n);
                    }
                    alert_note = Some(format!("Room '{}' recreada con la configuración actual", rt.name));
                    changed = true;
                }
                Err(e) => {
                    eprintln!("[FAIL] No se pudo aplicar la configuración de la room: {}", e);
                    result = 1;
                }
            }
        }
        other => {
            eprintln!("[FAIL] Subcomando de room no reconocido: '{}'.", other);
            room_help();
            result = 2;
        }
    }

    if changed || (alert_note.is_some() && result == 0) {
        if let (Some(ctx), Some(note)) = (agent, alert_note) {
            if let Ok(alert) = crate::ai::create_alert(&canon, &ctx.name, "cambio", &format!("behemoth -room {}: {}", cmd, note), true) {
                crate::ai::print_alert(&alert);
            }
        }
    }
    result
}

