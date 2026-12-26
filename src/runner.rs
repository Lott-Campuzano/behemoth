//! Motor de ejecución de Behemoth: `-start`, `-restart`, `-stop`, `-fix` y el
//! modo interactivo. Ejecuta el plan de pruebas, aplica fail-fast, guarda
//! estado, logs, historial, reporte JSON y el resumen para GitHub Actions.

use crate::ai::{self, AiContext};
use crate::context::{self, LogContext};
use crate::detect::{detect_project, ProjectInfo};
use crate::env::{start_server, ActiveServer, ServerSetup};
use crate::exec::{playwright_browser_available, DockerExec, ExecOutcome, Executor};
use crate::history::{
    self, child_pid_path, report_path, ActiveRun, HistoryEntry, LogWriter, RunState,
};
use crate::json::Json;
use crate::plan::{build_plan, describe_action, Requirement, TestItem};
use crate::profiles;
use crate::room::{self, RoomConfig};
use crate::util::{
    bold, command_exists, cyan, dim, green, iso8601_now, kill_pid_tree, pid_alive, red, remove_dir_safe,
    tail_chars, work_dir, yellow,
};
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const MAX_PARTIAL_RESTARTS: u32 = 2;

#[derive(Clone, Debug)]
pub struct RunOptions {
    pub target: PathBuf,
    pub full: bool,
    pub base_url: Option<String>,
    pub ci: bool,
    pub no_server: bool,
    pub report_path: Option<PathBuf>,
    pub explicit_agent: bool,
    pub room_mode: Option<String>,
    pub plan_only: bool,
    pub profile: Option<String>,
}

impl RunOptions {
    pub fn new(target: PathBuf) -> RunOptions {
        RunOptions {
            target,
            full: false,
            base_url: None,
            ci: false,
            no_server: false,
            report_path: None,
            explicit_agent: false,
            room_mode: None,
            plan_only: false,
            profile: None,
        }
    }
}

#[derive(Clone, Debug)]
enum ServerStatus {
    Ready,
    Unavailable(String),
    Failed(String),
}

#[derive(Clone, Debug)]
pub enum Readiness {
    Ready,
    Skip(String),
    Fail(String),
}

/// Comprueba si una prueba del plan puede ejecutarse en este entorno.
pub fn check_requirement(
    item: &TestItem,
    info: &ProjectInfo,
    target: &Path,
    full: bool,
    no_server: bool,
    server_status: &ServerStatus,
) -> Readiness {
    if item.requires_full && !full {
        return Readiness::Skip("es una prueba larga o dependiente de red: solo se ejecuta con `behemoth -start --full`".to_string());
    }
    let needs_server = matches!(item.requirement, Requirement::Server | Requirement::ServerAndPlaywright);
    if needs_server {
        if no_server {
            return Readiness::Skip("el servidor está deshabilitado (--no-server) y esta prueba requiere una URL".to_string());
        }
        match server_status {
            ServerStatus::Ready => {}
            ServerStatus::Unavailable(r) => return Readiness::Skip(format!("requiere servidor HTTP y no está disponible: {}", r)),
            ServerStatus::Failed(r) => {
                return Readiness::Fail(format!("no se pudo levantar el servidor de pruebas requerido: {}", r))
            }
        }
    }
    let needs_pw = matches!(item.requirement, Requirement::Playwright | Requirement::ServerAndPlaywright);
    if needs_pw {
        let cli = target
            .join("node_modules")
            .join("@playwright")
            .join("test")
            .join("cli.js");
        if !info.has_playwright || !cli.is_file() {
            return Readiness::Skip(
                "requiere @playwright/test instalado en node_modules del proyecto (no está instalado)".to_string(),
            );
        }
        if !playwright_browser_available() {
            return Readiness::Skip(
                "no hay navegador Chromium/Chrome/Edge disponible para Playwright; instálalo con `npx playwright install chromium` o define PLAYWRIGHT_EXECUTABLE_PATH".to_string(),
            );
        }
    }
    match item.requirement {
        Requirement::NodeModules => {
            if !info.has_node_modules {
                return Readiness::Skip("requiere node_modules instalado en el proyecto (ejecuta npm/pnpm/yarn install)".to_string());
            }
        }
        Requirement::DistDir => {
            if !target.join("dist").is_dir() {
                return Readiness::Skip("requiere la carpeta dist/ compilada del proyecto (no existe)".to_string());
            }
        }
        Requirement::Ffmpeg => {
            if !command_exists("ffmpeg") {
                return Readiness::Skip("requiere ffmpeg disponible en PATH (no se encontró)".to_string());
            }
        }
        _ => {}
    }
    Readiness::Ready
}

#[derive(Clone, Debug)]
pub struct TestResult {
    pub id: String,
    pub name: String,
    pub domain: String,
    pub status: String,
    pub reason: String,
    pub detail: String,
    pub command: String,
    pub cwd: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub signal: Option<String>,
    pub output_tail: String,
    pub duration_ms: u64,
    pub started_at: String,
    pub finished_at: String,
    pub what: String,
    pub how: String,
    pub why: String,
}

impl TestResult {
    fn to_json(&self) -> Json {
        Json::obj(vec![
            ("id", Json::s(self.id.clone())),
            ("name", Json::s(self.name.clone())),
            ("domain", Json::s(self.domain.clone())),
            ("status", Json::s(self.status.clone())),
            ("reason", Json::s(self.reason.clone())),
            ("detail", Json::s(self.detail.clone())),
            ("command", Json::s(self.command.clone())),
            ("cwd", Json::s(self.cwd.clone())),
            ("exitCode", match self.exit_code {
                Some(c) => Json::Int(c as i64),
                None => Json::Null,
            }),
            ("timedOut", Json::Bool(self.timed_out)),
            ("signal", Json::opt_s(self.signal.clone())),
            ("outputTail", Json::s(self.output_tail.clone())),
            ("durationMs", Json::Int(self.duration_ms as i64)),
            ("startedAt", Json::s(self.started_at.clone())),
            ("finishedAt", Json::s(self.finished_at.clone())),
            ("what", Json::s(self.what.clone())),
            ("how", Json::s(self.how.clone())),
            ("why", Json::s(self.why.clone())),
        ])
    }
}

fn status_from_outcome(item: &TestItem, out: &ExecOutcome) -> TestResult {
    TestResult {
        id: item.id.clone(),
        name: item.name.clone(),
        domain: item.domain_name().to_string(),
        status: if out.ok { "PASS".to_string() } else { "FAIL".to_string() },
        reason: out.reason.clone(),
        detail: out.detail.clone(),
        command: out.command.clone(),
        cwd: out.cwd.clone(),
        exit_code: out.exit_code,
        timed_out: out.timed_out,
        signal: out.signal.clone(),
        output_tail: out.output_tail.clone(),
        duration_ms: out.duration_ms,
        started_at: out.started_at.clone(),
        finished_at: out.finished_at.clone(),
        what: item.what.clone(),
        how: item.how.clone(),
        why: item.why.clone(),
    }
}

fn skipped_result(item: &TestItem, reason: String) -> TestResult {
    let ts = iso8601_now();
    TestResult {
        id: item.id.clone(),
        name: item.name.clone(),
        domain: item.domain_name().to_string(),
        status: "OMITIDA".to_string(),
        reason,
        detail: String::new(),
        command: String::new(),
        cwd: String::new(),
        exit_code: None,
        timed_out: false,
        signal: None,
        output_tail: String::new(),
        duration_ms: 0,
        started_at: ts.clone(),
        finished_at: ts,
        what: item.what.clone(),
        how: item.how.clone(),
        why: item.why.clone(),
    }
}

fn failed_readiness_result(item: &TestItem, reason: String) -> TestResult {
    let ts = iso8601_now();
    TestResult {
        id: item.id.clone(),
        name: item.name.clone(),
        domain: item.domain_name().to_string(),
        status: "FAIL".to_string(),
        reason: reason.clone(),
        detail: reason,
        command: describe_action(&item.action),
        cwd: String::new(),
        exit_code: None,
        timed_out: false,
        signal: None,
        output_tail: String::new(),
        duration_ms: 0,
        started_at: ts.clone(),
        finished_at: ts,
        what: item.what.clone(),
        how: item.how.clone(),
        why: item.why.clone(),
    }
}

/// Guarda el servidor y la room para detenerlos ordenadamente al terminar.
struct RunGuard {
    server: Option<ActiveServer>,
    room_to_stop: Option<(PathBuf, RoomConfig)>,
}

impl RunGuard {
    fn finish(&mut self) {
        if let Some(mut srv) = self.server.take() {
            srv.stop();
        }
        if let Some((target, cfg)) = self.room_to_stop.take() {
            let _ = room::stop_room(&target, &cfg, false);
        }
    }
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        self.finish();
    }
}

fn cancel_active(target: &Path) -> (Vec<u32>, Vec<String>) {
    let mut killed: Vec<u32> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let me = std::process::id();
    if let Some(run) = history::load_active(target) {
        if run.pid != 0 && run.pid != me && pid_alive(run.pid) {
            kill_pid_tree(run.pid);
            killed.push(run.pid);
            notes.push(format!("Proceso de pruebas de Behemoth (pid {}) detenido.", run.pid));
        }
        if let Some(sp) = run.server_pid {
            if sp != 0 && sp != me && pid_alive(sp) {
                kill_pid_tree(sp);
                killed.push(sp);
                notes.push(format!("Servidor de pruebas (pid {}) detenido.", sp));
            }
        }
        if let Some(log_id) = &run.log_id {
            notes.push(format!("Log de la ejecución detenida: {}", log_id));
        }
        history::remove_active(target);
    }
    let pid_file = child_pid_path(target);
    if let Ok(text) = fs::read_to_string(&pid_file) {
        if let Ok(pid) = text.trim().parse::<u32>() {
            if pid != 0 && pid != me && pid_alive(pid) {
                kill_pid_tree(pid);
                killed.push(pid);
                notes.push(format!("Proceso hijo de pruebas (pid {}) detenido.", pid));
            }
        }
        let _ = fs::remove_file(&pid_file);
    }
    (killed, notes)
}

fn stop_room_for(target: &Path) -> Vec<String> {
    let cfg = room::load(target);
    if cfg.mode == "local" {
        return Vec::new();
    }
    room::stop_room(target, &cfg, false)
}

/// `behemoth -stop`: parada de emergencia. Solo detiene los procesos de prueba
/// registrados (pid de Behemoth, servidor y comando hijo) y la room; nunca toca
/// el proyecto auditado ni el binario de Behemoth.
pub fn stop_cli(target: &Path, opts: &RunOptions, silent_context: bool) -> i32 {
    let canon = crate::util::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    if let Err(msg) = crate::project_ctx::require_project(&canon, "-stop") {
        eprintln!("{}", msg);
        return 1;
    }
    let ai_ctx = if silent_context { None } else { ai::activate(&canon, opts.explicit_agent) };
    ai::emit_opt(&ai_ctx, "accion", "behemoth -stop: parada de emergencia de los procesos de prueba", false);
    println!("{}", bold("=== BEHEMOTH — PARADA DE EMERGENCIA (-stop) ==="));
    let (killed, mut notes) = cancel_active(&canon);
    notes.extend(stop_room_for(&canon));
    let mut st = history::load_state(&canon);
    if st.status == "running" {
        st.status = "stopped".to_string();
        st.updated_at = iso8601_now();
        st.last_finished_at = Some(iso8601_now());
        let _ = history::save_state(&canon, &st);
        notes.push(format!(
            "Estado guardado como 'stopped'. Para reanudar: behemoth -restart (reinicios parciales usados: {}/{}).",
            st.restarts_used, MAX_PARTIAL_RESTARTS
        ));
    }
    if notes.is_empty() {
        println!("No había procesos de prueba de Behemoth en ejecución para este proyecto.");
    } else {
        for n in &notes {
            println!("- {}", n);
        }
    }
    println!(
        "{} Behemoth sigue operativo y el proyecto auditado no fue modificado (solo se detuvieron procesos de prueba).",
        green("[STOP]")
    );
    if killed.is_empty() && notes.is_empty() {
        0
    } else {
        0
    }
}

#[derive(Clone, Debug)]
enum RunMode {
    Full { kind: String },
    Resume { state: RunState },
}

fn write_json_file(path: &Path, value: &Json) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("no se pudo crear {}: {}", parent.display(), e))?;
    }
    fs::write(path, format!("{}\n", value.to_string_pretty()))
        .map_err(|e| format!("no se pudo escribir {}: {}", path.display(), e))
}

fn append_step_summary(markdown: &str) {
    if let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") {
        let path = path.trim();
        if !path.is_empty() {
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = f.write_all(markdown.as_bytes());
                let _ = f.write_all(b"\n");
            }
        }
    }
}

fn escape_md(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn step_summary_markdown(
    id: &str,
    kind: &str,
    passed: bool,
    statuses: &[(String, String, String, u64)], // (domain, name, status, ms)
    passed_n: usize,
    failed_n: usize,
    skipped_n: usize,
    failure: Option<&TestResult>,
    duration_ms: u64,
    room_mode: &str,
) -> String {
    let mut md = String::new();
    md.push_str(&format!("## Behemoth — resultado de las pruebas\n\n"));
    md.push_str(&format!("- **Log ID:** `{}` (`{}`)\n", id, kind));
    md.push_str(&format!("- **Room:** modo `{}`\n", room_mode));
    md.push_str(&format!("- **Duración total:** {} ms\n", duration_ms));
    md.push_str(&format!(
        "- **Resumen:** {} PASS · {} FAIL · {} OMITIDAS\n\n",
        passed_n, failed_n, skipped_n
    ));
    md.push_str("| # | Dominio | Prueba | Estado | Duración |\n|---|---|---|---|---|\n");
    for (i, (domain, name, status, ms)) in statuses.iter().enumerate() {
        let badge = match status.as_str() {
            "PASS" => "PASS",
            "FAIL" => "FAIL",
            "OMITIDA" => "OMITIDA",
            _ => "PENDIENTE",
        };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} ms |\n",
            i + 1,
            escape_md(domain),
            escape_md(name),
            badge,
            ms
        ));
    }
    md.push('\n');
    if let Some(f) = failure {
        md.push_str(&format!("### Prueba fallida: {}\n\n", escape_md(&f.name)));
        md.push_str(&format!("- **Dónde:** `{}` · comando `{}`\n", escape_md(&f.cwd), escape_md(&f.command)));
        md.push_str(&format!(
            "- **Cuándo:** inicio `{}` · fin `{}` · {} ms\n",
            f.started_at, f.finished_at, f.duration_ms
        ));
        md.push_str(&format!("- **Cómo falló:** {}\n", escape_md(&f.reason)));
        if !f.detail.is_empty() {
            md.push_str(&format!("- **Por qué falló:** {}\n", escape_md(&f.detail)));
        }
        if !f.output_tail.is_empty() {
            md.push_str("\n<details><summary>Salida del comando (últimas líneas)</summary>\n\n```\n");
            md.push_str(&f.output_tail);
            md.push_str("\n```\n\n</details>\n");
        }
        md.push('\n');
    }
    if passed {
        md.push_str("### DICTAMEN FINAL: PASS — Ya puedes realizar tu PR.\n");
    } else {
        md.push_str("### DICTAMEN FINAL: FAIL — Ejecución detenida (fail-fast)\n");
    }
    md
}

fn ctx_to_json(ctx: &LogContext) -> Json {
    Json::obj(vec![
        ("id", Json::s(ctx.log_id.clone())),
        ("timestamp", Json::s(ctx.timestamp.clone())),
        ("date", Json::s(ctx.date.clone())),
        ("time", Json::s(ctx.time.clone())),
        ("user", Json::s(ctx.user.clone())),
        ("profile", Json::s(ctx.profile.clone())),
        ("session", Json::s(ctx.session.clone())),
        ("machine", Json::s(ctx.machine.clone())),
        ("os", Json::s(ctx.os.clone())),
        ("ide", Json::s(ctx.ide.clone())),
        ("ideEvidence", Json::s(ctx.ide_evidence.clone())),
        ("roomId", Json::s(ctx.room_id.clone())),
        ("roomModeRequested", Json::s(ctx.room_mode_requested.clone())),
        ("roomModeActive", Json::s(ctx.room_mode_active.clone())),
        ("roomConfig", Json::s(ctx.room_config.clone())),
        ("project", Json::s(ctx.project.clone())),
        ("globalLogDir", Json::opt_s(ctx.global_dir.as_ref().map(|g| g.to_string_lossy().to_string()))),
        ("protectionNotes", Json::str_arr(&ctx.protection_notes)),
    ])
}

fn execute_run(opts: &RunOptions, mode: RunMode, ai_ctx: &Option<AiContext>) -> i32 {
    let target = match crate::util::canonicalize(&opts.target) {
        Ok(t) if t.is_dir() => t,
        Ok(t) => {
            eprintln!("[FAIL] {} no es una carpeta válida.", t.display());
            return 2;
        }
        Err(e) => {
            eprintln!("[FAIL] No se pudo abrir la carpeta del proyecto {}: {}", opts.target.display(), e);
            return 2;
        }
    };

    // Perfil de pruebas seleccionado (generic por defecto).
    let profile = match &opts.profile {
        Some(raw) => match profiles::find_profile(raw) {
            Ok(Some(p)) => p,
            Ok(None) => {
                eprintln!(
                    "[FAIL] No existe el perfil de pruebas '{}'. Lista los disponibles con `behemoth -program profile list`.",
                    raw
                );
                return 2;
            }
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                return 1;
            }
        },
        None => profiles::generic_profile(),
    };
    let info = detect_project(&target);
    if !profile.applies_to(&info.kind) {
        eprintln!(
            "[FAIL] El perfil '{}' aplica a {} y el proyecto se detectó como '{}' ({}). Usa `--profile generic` o edita los tipos con `behemoth -program profile edit {} --kind <tipos>`.",
            profile.id,
            profile.kinds_label(),
            info.kind,
            info.label,
            profile.id
        );
        return 2;
    }

    // Si hay otra ejecución activa, no se lanza una segunda.
    if let Some(run) = history::load_active(&target) {
        if run.pid != 0 && run.pid != std::process::id() && pid_alive(run.pid) {
            eprintln!(
                "[FAIL] Ya hay una ejecución de Behemoth en curso en este proyecto (pid {}). Usa `behemoth -stop` para detenerla o `behemoth -fix` para reiniciar forzadamente.",
                run.pid
            );
            return 1;
        }
    }

    let started_all = Instant::now();
    let started_iso = iso8601_now();

    // 1. Room de pruebas (local o Docker según configuración / override).
    let mut cfg = room::load(&target);
    let override_mode = opts
        .room_mode
        .clone()
        .or_else(|| std::env::var("BEHEMOTH_ROOM_MODE").ok())
        .map(|s| s.trim().to_lowercase())
        .filter(|s| matches!(s.as_str(), "auto" | "docker" | "local"));
    if let Some(m) = override_mode {
        cfg.mode = m;
    }
    let runtime = match room::start_room(&target, &cfg) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[FAIL] No se pudo preparar la room de pruebas: {}", e);
            return 1;
        }
    };
    let mut guard = RunGuard {
        server: None,
        room_to_stop: if runtime.active_mode == "docker" && !cfg.keep_alive {
            Some((target.clone(), runtime.config.clone()))
        } else {
            None
        },
    };

    // 2. Plan de pruebas: detección genérica del stack + comandos del perfil seleccionado.
    let mut plan = build_plan(&target, &info, opts.full);
    profiles::apply_profile(&mut plan, &profile);
    let total = plan.len();

    // 3. Contexto de trazabilidad, ID exacto de log y archivo de log.
    let mut ctx = LogContext::detect(&target, &runtime.config, &runtime.active_mode);
    if let Some((gdir, mut notes)) = context::ensure_global_logs_dir() {
        ctx.global_dir = Some(gdir);
        ctx.protection_notes.append(&mut notes);
    }
    let id = history::new_log_id(&target, &ctx);
    ctx.log_id = id.clone();
    let mut log = match LogWriter::create(&target, &id) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[FAIL] No se pudo crear el log de la ejecución: {}", e);
            guard.finish();
            return 1;
        }
    };

    // 4. Estado inicial según el modo (ejecución completa o reanudación parcial).
    let ts_start = iso8601_now();
    let (kind, mut state, mut start_index, carried_passed, mut resume_note): (String, RunState, usize, Vec<String>, Option<String>) =
        match mode {
            RunMode::Full { kind } => {
                let st = RunState {
                    status: "running".to_string(),
                    restarts_used: 0,
                    profile_id: Some(profile.id.clone()),
                    current_log_id: Some(id.clone()),
                    last_started_at: Some(ts_start.clone()),
                    ..RunState::default()
                };
                (kind, st, 0usize, Vec::new(), None)
            }
            RunMode::Resume { state: prev } => {
                let mut st = prev;
                st.status = "running".to_string();
                st.profile_id = Some(profile.id.clone());
                st.current_log_id = Some(id.clone());
                st.last_started_at = Some(ts_start.clone());
                let idx = st.resume_index.min(total);
                let passed = st.passed.clone();
                let note = Some(format!(
                    "Reanudación parcial: reinicio {}/{}; se retoma desde la prueba #{}.",
                    st.restarts_used,
                    MAX_PARTIAL_RESTARTS,
                    idx + 1
                ));
                ("restart".to_string(), st, idx, passed, note)
            }
        };

    // Si el plan cambió y el índice de reanudación quedó fuera, se ejecuta todo desde cero.
    if start_index >= total && total > 0 && kind == "restart" {
        resume_note = Some(format!(
            "El plan de pruebas cambió ({} pruebas); se reanuda re-ejecutando el programa completo desde el inicio.",
            total
        ));
        start_index = 0;
        state.resume_index = 0;
        state.passed.clear();
    }
    state.total = total;
    state.current_log_id = Some(id.clone());
    state.updated_at = iso8601_now();

    // 5. Cabecera del log (trazabilidad completa).
    log.line(&format!("{}", bold("══════════════════════════════════════════════════════════════════════════")));
    for l in ctx.header_lines() {
        log.line(&l);
    }
    log.line(&format!("Inicio de ejecución: {} · tipo: {} · versión de Behemoth: {}", started_iso, kind, env!("CARGO_PKG_VERSION")));
    log.line(&format!("{}", bold("══════════════════════════════════════════════════════════════════════════")));
    log.empty();
    log.line(&format!("{}", cyan("── Proyecto y stack detectado ──")));
    log.line(&format!("  Proyecto: {} · tipo: {} ({})", target.display(), info.kind, info.label));
    log.line(&format!("  Stack: {}", info.stack_line()));
    if !info.frameworks.is_empty() {
        log.line(&format!("  Frameworks: {}", info.frameworks.join(", ")));
    }
    if !info.dependencies.is_empty() {
        log.line(&format!("  Dependencias declaradas: {}", info.dependencies.join(", ")));
    }
    log.line(&format!(
        "  Perfil de pruebas: {} ({}) · tipos: {} · {} comando(s) propio(s)",
        profile.id,
        profile.source_label(),
        profile.kinds_label(),
        profile.commands.len()
    ));
    log.line(&format!(
        "  node_modules: {} · @playwright/test: {} · package.json: {}",
        if info.has_node_modules { "sí" } else { "no" },
        if info.has_playwright { "sí" } else { "no" },
        if info.has_package_json { "sí" } else { "no" }
    ));
    log.empty();
    log.line(&format!("{}", cyan("── Room de pruebas ──")));
    log.line(&format!(
        "  Room '{}' · modo solicitado: {} · modo activo: {} · estado: {}",
        runtime.name, runtime.requested_mode, runtime.active_mode, runtime.status
    ));
    if let Some(cid) = &runtime.container_id {
        log.line(&format!("  Contenedor Docker: {} (id {}) · imagen: {} · workdir: {}", runtime.name, cid, runtime.config.image, runtime.config.workdir));
    }
    log.line(&format!("  Configuración de la room: {}", runtime.config.to_json().to_string_compact()));
    for n in &runtime.notes {
        log.line(&format!("  Aviso de room: {}", n));
    }
    log.empty();
    log.line(&format!(
        "{} {} prueba(s) en el plan · modo: {} · full: {} · fail-fast: activado",
        bold("Plan de pruebas:"),
        total,
        kind,
        if opts.full { "sí" } else { "no" }
    ));
    if let Some(note) = &resume_note {
        log.line(&format!("  {}", yellow(&format!("[RESTART] {}", note))));
    }
    for (i, item) in plan.iter().enumerate() {
        let marca = if i < start_index {
            if carried_passed.iter().any(|n| n == &item.name) { "PASS previo" } else { "omitida previa" }
        } else {
            "pendiente"
        };
        log.line(&format!("  {:>2}. [{}] {} · {}", i + 1, marca, item.name, item.domain_name()));
    }
    log.empty();

    if opts.plan_only {
        log.line(&format!("{}", green("[PLAN] Solo se mostró el plan (--plan); no se ejecutó ninguna prueba.")));
        guard.finish();
        history::remove_active(&target);
        return 0;
    }

    // 6. Servidor de pruebas (si aplica).
    let external_url = opts
        .base_url
        .clone()
        .or_else(|| runtime.config.base_url.clone())
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty());
    let docker_exec = if runtime.active_mode == "docker" && !cfg!(windows) && !info.has_node_modules {
        Some(DockerExec {
            container: runtime.name.clone(),
            host_target: target.clone(),
            workdir: runtime.config.workdir.clone(),
        })
    } else {
        None
    };
    let docker_active = docker_exec.is_some();
    if runtime.active_mode == "docker" && docker_exec.is_none() {
        log.line(&format!(
            "  {}",
            yellow(
                "[ROOM] La room Docker está activa, pero las pruebas Node se ejecutan en el host con el entorno de la room (node_modules del host o plataforma Windows)."
            )
        ));
    }
    let (base_url, server_status, server_desc): (Option<String>, ServerStatus, String) = if let Some(u) = external_url {
        (Some(u.clone()), ServerStatus::Ready, format!("URL externa indicada: {}", u))
    } else if opts.no_server {
        (None, ServerStatus::Unavailable("servidor deshabilitado con --no-server".to_string()), "deshabilitado (--no-server)".to_string())
    } else {
        match start_server(
            &target,
            &info,
            &runtime.config.env_map(),
            runtime.config.server_port,
            docker_active,
        ) {
            ServerSetup::Ready(srv) => {
                let url = srv.base_url.clone();
                let kind_srv = srv.kind.clone();
                guard.server = Some(srv);
                (Some(url), ServerStatus::Ready, kind_srv)
            }
            ServerSetup::Unavailable(r) => {
                (None, ServerStatus::Unavailable(r.clone()), format!("no disponible: {}", r))
            }
            ServerSetup::Failed(r) => (None, ServerStatus::Failed(r.clone()), format!("falló: {}", r)),
        }
    };
    log.line(&format!("{} {}", cyan("── Entorno de pruebas ──"), dim(&format!("(servidor: {})", server_desc))));
    match &base_url {
        Some(u) => log.line(&format!("  URL base: {}", u)),
        None => log.line("  URL base: (ninguna)"),
    }
    if matches!(server_status, ServerStatus::Failed(_)) {
        log.line(&format!("  {}", red("[AVISO] El servidor de pruebas no pudo levantarse; las pruebas que lo requieren fallarán.")));
    }
    if let Some(pid) = guard.server.as_ref().and_then(|s| s.pid) {
        log.line(&format!("  Servidor de pruebas pid: {}", pid));
    }
    if let Some(d) = &docker_exec {
        log.line(&format!("  Ejecución de comandos Node dentro de la room Docker '{}' (workdir {})", d.container, d.workdir));
    }
    log.line(&format!("  Entorno de la room aplicado a las pruebas: {} variable(s)", runtime.config.env.len()));
    log.empty();
    log.line(&format!(
        "Inicio de las pruebas: {} · log: {}",
        iso8601_now(),
        format!(".behemoth/logs/{}.log", id)
    ));
    guard_dummy();

    // 7. Ejecución de las pruebas.
    let mut executor = Executor::new(
        &target,
        base_url.clone(),
        docker_exec,
        true,
        runtime.config.env_map(),
    );
    let mut run = ActiveRun {
        pid: std::process::id(),
        target: target.to_string_lossy().to_string(),
        started_at: started_iso.clone(),
        server_pid: guard.server.as_ref().and_then(|s| s.pid),
        base_url: base_url.clone(),
        log_id: Some(id.clone()),
        current_test: None,
        room_name: Some(runtime.name.clone()),
    };
    let _ = history::save_active(&target, &run);
    let _ = history::save_state(&target, &state);

    let mut states: Vec<String> = vec!["PENDIENTE".to_string(); total];
    for (i, item) in plan.iter().enumerate() {
        if i < start_index {
            if carried_passed.iter().any(|n| n == &item.name) {
                states[i] = "PASS".to_string();
            } else {
                states[i] = "OMITIDA".to_string();
            }
        }
    }
    let mut results: Vec<TestResult> = Vec::new();
    let mut failure_info: Option<TestResult> = None;
    let mut prev_passed: HashSet<String> = state.passed.iter().cloned().collect();

    for i in start_index..total {
        let item = &plan[i];
        let test_ts = iso8601_now();
        log.empty();
        log.line(&format!("{}", bold(&format!("── Prueba {}/{} · {} ──", i + 1, total, item.name))));
        log.line(&format!("  {}", dim(&format!("Trazabilidad: {}", ctx.per_test_context(i + 1, total, &test_ts)))));
        log.line(&format!("  Dominio: {}", item.domain_name()));
        log.line(&format!("  Qué es: {}", item.what));
        log.line(&format!("  Cómo se evalúa: {}", item.how));
        log.line(&format!("  Por qué se evalúa: {}", item.why));
        log.line(&format!("  Cuándo se evalúa: {}", item.when_label()));
        log.line(&format!("  Requisitos: {}", item.requirement_label()));
        log.line(&format!("  Acción: {}", describe_action(&item.action)));

        let readiness = check_requirement(item, &info, &target, opts.full, opts.no_server, &server_status);
        if let Readiness::Skip(reason) = readiness {
            log.line(&format!("  {} {} — {}", yellow("[OMITIDA]"), item.name, reason));
            log.line(&format!("  Fecha y hora: {} · Fin: {}", test_ts, iso8601_now()));
            states[i] = "OMITIDA".to_string();
            if !state.skipped.contains(&item.name) {
                state.skipped.push(item.name.clone());
            }
            results.push(skipped_result(item, reason));
            state.updated_at = iso8601_now();
            let _ = history::save_state(&target, &state);
            continue;
        }

        let res = match readiness {
            Readiness::Fail(reason) => failed_readiness_result(item, reason),
            _ => {
                run.current_test = Some(item.name.clone());
                let _ = history::save_active(&target, &run);
                std::thread::sleep(Duration::from_millis(25));
                let out = executor.execute(item);
                status_from_outcome(item, &out)
            }
        };

        if res.status == "PASS" {
            states[i] = "PASS".to_string();
            log.line(&format!("  {} {} · {} ms", green("[PASS]"), item.name, res.duration_ms));
            if !res.detail.trim().is_empty() && res.detail.trim() != "Sin hallazgos." {
                for l in res.detail.lines().take(12) {
                    log.line(&format!("    {}", l));
                }
            }
            log.line(&format!(
                "  Inicio: {} · Fin: {} · Duración: {} ms",
                res.started_at, res.finished_at, res.duration_ms
            ));
            if prev_passed.insert(item.name.clone()) {
                state.passed.push(item.name.clone());
            }
            state.failed_id = None;
            state.failed_index = None;
            state.resume_index = i + 1;
            state.updated_at = iso8601_now();
            let _ = history::save_state(&target, &state);
            results.push(res);
        } else {
            states[i] = "FAIL".to_string();
            state.status = "failed".to_string();
            state.failed_id = Some(item.id.clone());
            state.failed_index = Some(i);
            state.resume_index = i;
            state.updated_at = iso8601_now();
            state.last_finished_at = Some(iso8601_now());
            let _ = history::save_state(&target, &state);
            log.line(&format!("  {}", red(&format!("[FAIL] {}", res.name))));
            log.line(&format!("  Dónde falló: {}", if res.cwd.is_empty() { "(sin directorio)" } else { &res.cwd }));
            log.line(&format!("  Comando: {}", if res.command.is_empty() { "(acción nativa)" } else { &res.command }));
            log.line(&format!(
                "  Cuándo falló: inicio {} · fin {} · duración {} ms",
                res.started_at, res.finished_at, res.duration_ms
            ));
            let mut como = res.reason.clone();
            if let Some(code) = res.exit_code {
                como.push_str(&format!(" (exit code {})", code));
            }
            if res.timed_out {
                como.push_str(" (tiempo de espera agotado)");
            }
            if let Some(sig) = &res.signal {
                como.push_str(&format!(" (señal {})", sig));
            }
            log.line(&format!("  Cómo falló: {}", como));
            if !res.detail.trim().is_empty() {
                log.line("  Por qué falló (evidencia):");
                for l in tail_chars(res.detail.trim(), 4000).lines().take(60) {
                    log.line(&format!("    {}", l));
                }
            }
            if !res.output_tail.trim().is_empty() {
                log.line("  Salida (últimas líneas):");
                for l in res.output_tail.trim().lines().rev().take(40).collect::<Vec<_>>().into_iter().rev() {
                    log.line(&format!("    | {}", l));
                }
            }
            failure_info = Some(res.clone());
            results.push(res);
            run.current_test = None;
            let _ = history::save_active(&target, &run);
            break;
        }
    }

    // 8. Cierre: estado, resumen, reporte, historial y step summary.
    let duration_ms = started_all.elapsed().as_millis() as u64;
    let finished_iso = iso8601_now();
    let passed_n = states.iter().filter(|s| s.as_str() == "PASS").count();
    let failed_n = states.iter().filter(|s| s.as_str() == "FAIL").count();
    let skipped_n = states.iter().filter(|s| s.as_str() == "OMITIDA").count();
    let pending_n = states.iter().filter(|s| s.as_str() == "PENDIENTE").count();
    let passed = failed_n == 0 && pending_n == 0;

    if passed {
        state.status = "passed".to_string();
        state.failed_id = None;
        state.failed_index = None;
        state.resume_index = 0;
        state.restarts_used = 0;
    } else if state.status != "failed" {
        state.status = "failed".to_string();
    }
    state.updated_at = finished_iso.clone();
    state.last_finished_at = Some(finished_iso.clone());
    let _ = history::save_state(&target, &state);

    log.empty();
    if let Some(f) = &failure_info {
        let bar = "═".repeat(74);
        log.line(&format!("{}", red(&format!("╔{}╗", bar))));
        log.line(&format!("{}", red("  REPORTE DE FALLO — ejecución detenida (fail-fast)")));
        log.line(&format!("{}", red(&format!("╚{}╝", bar))));
        log.line(&format!("  Prueba fallida: {} ({})", f.name, f.id));
        log.line(&format!("  Dominio: {}", f.domain));
        log.line(&format!("  Dónde falló: {} · comando: {}", if f.cwd.is_empty() { "(sin directorio)" } else { &f.cwd }, if f.command.is_empty() { "(acción nativa)" } else { &f.command }));
        log.line(&format!("  Cuándo falló: inicio {} · fin {} · duración {} ms", f.started_at, f.finished_at, f.duration_ms));
        log.line(&format!("  Cómo falló: {}", f.reason));
        if !f.detail.trim().is_empty() {
            log.line(&format!("  Por qué falló: {}", tail_chars(f.detail.trim(), 1500).replace('\n', " | ")));
        }
        log.line(&format!("  Por qué se evalúa esta prueba: {}", f.why));
        log.line(&format!(
            "  Pruebas posteriores: no ejecutadas (fail-fast). Para reintentar solo desde la prueba fallida: behemoth -restart."
        ));
        log.empty();
    }

    log.line(&format!("{}", bold("══════════════════════════════════════════════════════════════════════════")));
    log.line(&format!("{}", bold(&format!("RESUMEN DE LA EJECUCIÓN — {}", id))));
    log.line(&format!("{}", bold("══════════════════════════════════════════════════════════════════════════")));
    log.line("Pruebas evaluadas en este log:");
    for (i, item) in plan.iter().enumerate() {
        let etiqueta = match states[i].as_str() {
            "PASS" => green("[PASS]"),
            "FAIL" => red("[FAIL]"),
            "OMITIDA" => yellow("[OMITIDA]"),
            _ => dim("[PENDIENTE]"),
        };
        let sufijo = results
            .iter()
            .find(|r| r.id == item.id && r.status == states[i])
            .map(|r| r.reason.clone())
            .filter(|s| !s.is_empty());
        match sufijo {
            Some(r) => log.line(&format!("  {} {} — {}", etiqueta, item.name, r)),
            None => log.line(&format!("  {} {}", etiqueta, item.name)),
        }
    }
    log.line(&format!(
        "Totales: {} planificadas · {} PASS · {} FAIL · {} OMITIDAS · {} PENDIENTES · {} ms",
        total, passed_n, failed_n, skipped_n, pending_n, duration_ms
    ));
    log.line(&format!(
        "Reinicios parciales usados: {}/{} · Tipo de ejecución: {}",
        state.restarts_used, MAX_PARTIAL_RESTARTS, kind
    ));
    log.empty();
    if passed {
        log.line(&format!("{}", green(&format!("DICTAMEN FINAL: [PASS] — {} de {} pruebas aprobadas.", passed_n, total))));
        log.line(&format!("{}", green("Ya puedes realizar tu PR.")));
    } else {
        log.line(&format!(
            "{}",
            red(&format!(
                "DICTAMEN FINAL: [FAIL] — {} prueba(s) fallida(s); la ejecución se detuvo en la primera falla.",
                failed_n.max(1)
            ))
        ));
        log.line("No puedes realizar tu PR todavía. Corrige el fallo y vuelve a intentarlo:");
        if state.restarts_used >= MAX_PARTIAL_RESTARTS {
            log.line(&format!(
                "  - Se alcanzó el límite de {} reinicios parciales: el próximo `behemoth -restart` reiniciará TODO el programa desde cero y reiniciará el contador.",
                MAX_PARTIAL_RESTARTS
            ));
        } else {
            log.line(&format!(
                "  - `behemoth -restart` reanuda solo desde la prueba fallida (reinicios parciales usados: {}/{}).",
                state.restarts_used, MAX_PARTIAL_RESTARTS
            ));
        }
        log.line("  - `behemoth -fix` reinicia el entorno y ejecuta todo el programa de nuevo.");
        log.line("  - `behemoth -stop` detiene cualquier proceso de prueba en curso.");
    }
    log.empty();

    // Reporte JSON
    let report_file = opts.report_path.clone().unwrap_or_else(|| report_path(&target));
    let totals_json = Json::obj(vec![
        ("total", Json::Int(total as i64)),
        ("passed", Json::Int(passed_n as i64)),
        ("failed", Json::Int(failed_n as i64)),
        ("skipped", Json::Int(skipped_n as i64)),
        ("pending", Json::Int(pending_n as i64)),
    ]);
    let failed_json = match &failure_info {
        Some(f) => Json::obj(vec![
            ("index", Json::Int(state.failed_index.unwrap_or(0) as i64)),
            ("id", Json::s(f.id.clone())),
            ("name", Json::s(f.name.clone())),
            ("domain", Json::s(f.domain.clone())),
            ("reason", Json::s(f.reason.clone())),
            ("detail", Json::s(f.detail.clone())),
            ("command", Json::s(f.command.clone())),
            ("cwd", Json::s(f.cwd.clone())),
            ("exitCode", match f.exit_code { Some(c) => Json::Int(c as i64), None => Json::Null }),
            ("timedOut", Json::Bool(f.timed_out)),
            ("startedAt", Json::s(f.started_at.clone())),
            ("finishedAt", Json::s(f.finished_at.clone())),
            ("outputTail", Json::s(f.output_tail.clone())),
        ]),
        None => Json::Null,
    };
    let report = Json::obj(vec![
        ("tool", Json::s("behemoth")),
        ("version", Json::s(env!("CARGO_PKG_VERSION"))),
        ("id", Json::s(id.clone())),
        ("kind", Json::s(kind.clone())),
        ("status", Json::s(if passed { "passed" } else { "failed" })),
        ("target", Json::s(target.to_string_lossy().to_string())),
        ("startedAt", Json::s(started_iso.clone())),
        ("finishedAt", Json::s(finished_iso.clone())),
        ("durationMs", Json::Int(duration_ms as i64)),
        (
            "profile",
            Json::obj(vec![
                ("id", Json::s(profile.id.clone())),
                ("name", Json::s(profile.effective_name())),
                ("kinds", Json::str_arr(&profile.kinds)),
                ("builtin", Json::Bool(profile.builtin)),
                ("commands", Json::Int(profile.commands.len() as i64)),
            ]),
        ),
        ("stack", info.to_json()),
        ("context", ctx_to_json(&ctx)),
        ("room", Json::obj(vec![
            ("requestedMode", Json::s(runtime.requested_mode.clone())),
            ("activeMode", Json::s(runtime.active_mode.clone())),
            ("name", Json::s(runtime.name.clone())),
            ("containerId", Json::opt_s(runtime.container_id.clone())),
            ("status", Json::s(runtime.status.clone())),
            ("notes", Json::str_arr(&runtime.notes)),
            ("config", runtime.config.to_json()),
        ])),
        ("baseUrl", Json::opt_s(base_url.clone())),
        ("restartsUsed", Json::Int(state.restarts_used as i64)),
        ("maxPartialRestarts", Json::Int(MAX_PARTIAL_RESTARTS as i64)),
        ("totals", totals_json),
        ("failed", failed_json),
        ("tests", Json::Arr(results.iter().map(TestResult::to_json).collect())),
        ("finalStates", Json::Str(states.join("|"))),
        ("logFile", Json::s(format!(".behemoth/logs/{}.log", id))),
        (
            "globalLogFile",
            Json::opt_s(ctx.global_dir.as_ref().map(|g| g.join(format!("{}.log", id)).to_string_lossy().to_string())),
        ),
    ]);
    match write_json_file(&report_file, &report) {
        Ok(()) => log.line(&format!("Reporte JSON: {}", report_file.display())),
        Err(e) => log.line(&format!("{} {}", yellow("[AVISO]"), e)),
    }

    // Log e historial
    let local_log = log.path.clone();
    let global_log = log.global_path.clone();
    log.line(&format!("Log de esta ejecución: {}", local_log.display()));
    if let Some(g) = &global_log {
        log.line(&format!("Copia global (protegida, solo root/sudo/administrador): {}", g.display()));
    }
    log.line(&format!(
        "Historial del proyecto: behemoth -history · Ver este log: behemoth -history show {}",
        id
    ));
    let entry = HistoryEntry {
        id: id.clone(),
        kind: kind.clone(),
        timestamp: started_iso.clone(),
        finished_at: Some(finished_iso.clone()),
        status: if passed { "passed".to_string() } else { "failed".to_string() },
        total,
        passed: passed_n,
        failed: failed_n,
        skipped: skipped_n,
        duration_ms,
        failed_test: failure_info.as_ref().map(|f| f.name.clone()),
        failed_reason: failure_info.as_ref().map(|f| format!("{} — {}", f.reason, tail_chars(f.detail.trim(), 300)).trim_end_matches(" — ").to_string()),
        log_file: format!(".behemoth/logs/{}.log", id),
        tests: plan
            .iter()
            .enumerate()
            .map(|(i, item)| (item.name.clone(), states[i].clone()))
            .collect(),
        restarts_used: state.restarts_used,
        user: ctx.user.clone(),
        machine: ctx.machine.clone(),
        ide: ctx.ide.clone(),
        session: ctx.session.clone(),
        room_id: ctx.room_id.clone(),
        room_config: ctx.room_config.clone(),
        project: ctx.project.clone(),
    };
    history::upsert_history(&target, &entry);
    log.flush();
    drop(log);

    history::remove_active(&target);
    let _ = fs::remove_file(child_pid_path(&target));
    run.current_test = None;
    let _ = run.target.len();
    guard.finish();

    // Step summary para GitHub Actions (siempre que exista GITHUB_STEP_SUMMARY o --ci).
    if opts.ci || std::env::var("GITHUB_STEP_SUMMARY").map(|v| !v.trim().is_empty()).unwrap_or(false) {
        let rows: Vec<(String, String, String, u64)> = plan
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let ms = results.iter().find(|r| r.id == item.id).map(|r| r.duration_ms).unwrap_or(0);
                (item.domain_name().to_string(), item.name.clone(), states[i].clone(), ms)
            })
            .collect();
        let md = step_summary_markdown(
            &id,
            &kind,
            passed,
            &rows,
            passed_n,
            failed_n,
            skipped_n,
            failure_info.as_ref(),
            duration_ms,
            &runtime.active_mode,
        );
        append_step_summary(&md);
    }

    // Alerta automática de IA al finalizar.
    let msg = if passed {
        format!("behemoth -start finalizó: {} pruebas PASS (log {}). Ya puedes revisar y crear el PR.", passed_n, id)
    } else {
        format!(
            "behemoth -start falló en '{}' ({}); ejecución detenida. Log {}.",
            failure_info.as_ref().map(|f| f.name.as_str()).unwrap_or("?"),
            failure_info.as_ref().map(|f| f.reason.as_str()).unwrap_or(""),
            id
        )
    };
    ai::emit_opt(ai_ctx, if passed { "aviso" } else { "cambio" }, &msg, !passed);

    if passed {
        0
    } else {
        1
    }
}

fn guard_dummy() {}

/// `behemoth -start`
pub fn start_cli(opts: &RunOptions) -> i32 {
    let target = match crate::project_ctx::require_project(&opts.target, "-start") {
        Ok(t) => t,
        Err(msg) => {
            eprintln!("{}", msg);
            return 1;
        }
    };
    let ai_ctx = ai::activate(&target, opts.explicit_agent);
    ai::emit_opt(&ai_ctx, "accion", "behemoth -start: iniciar el programa de pruebas", false);
    let mut o = opts.clone();
    o.target = target;
    execute_run(&o, RunMode::Full { kind: "start".to_string() }, &ai_ctx)
}

/// `behemoth -restart`: reanuda desde la prueba fallida (máximo 2 reinicios
/// parciales). El tercero reinicia todo el programa desde cero y el contador.
pub fn restart_cli(opts: &RunOptions) -> i32 {
    let target = match crate::project_ctx::require_project(&opts.target, "-restart") {
        Ok(t) => t,
        Err(msg) => {
            eprintln!("{}", msg);
            return 1;
        }
    };
    if let Some(run) = history::load_active(&target) {
        if run.pid != 0 && run.pid != std::process::id() && pid_alive(run.pid) {
            eprintln!(
                "[FAIL] Hay una ejecución en curso (pid {}). Detenla con `behemoth -stop` antes de reiniciar.",
                run.pid
            );
            return 1;
        }
    }
    let ai_ctx = ai::activate(&target, opts.explicit_agent);
    let mut state = history::load_state(&target);
    match state.status.as_str() {
        "failed" | "stopped" | "running" => {}
        "passed" => {
            println!("{}", green("[INFO] La última ejecución fue aprobada; no hay pruebas fallidas que reanudar. Usa `behemoth -start` para una nueva ejecución."));
            return 0;
        }
        _ => {
            eprintln!("[FAIL] No hay una ejecución previa que reanudar en este proyecto. Usa `behemoth -start` primero.");
            return 1;
        }
    }
    let mut o = opts.clone();
    o.target = target.clone();
    if o.profile.is_none() {
        o.profile = state.profile_id.clone();
    }
    if state.restarts_used >= MAX_PARTIAL_RESTARTS {
        println!(
            "{}",
            yellow(&format!(
                "[RESTART] Ya se usaron los {} reinicios parciales permitidos: se reiniciará TODO el programa de pruebas desde cero y el contador volverá a 0.",
                MAX_PARTIAL_RESTARTS
            ))
        );
        ai::emit_opt(&ai_ctx, "accion", "behemoth -restart (3.er reinicio): reinicio completo del programa desde cero", false);
        state.restarts_used = 0;
        state.passed.clear();
        state.skipped.clear();
        state.failed_id = None;
        state.failed_index = None;
        state.resume_index = 0;
        state.status = "idle".to_string();
        state.updated_at = iso8601_now();
        let _ = history::save_state(&target, &state);
        return execute_run(&o, RunMode::Full { kind: "restart-completo".to_string() }, &ai_ctx);
    }
    state.restarts_used += 1;
    state.updated_at = iso8601_now();
    let _ = history::save_state(&target, &state);
    println!(
        "{}",
        cyan(&format!(
            "[RESTART] Reinicio parcial {}/{}: se reanuda desde la prueba #{} (solo se repetirá la fallida y las siguientes).",
            state.restarts_used,
            MAX_PARTIAL_RESTARTS,
            state.resume_index + 1
        ))
    );
    ai::emit_opt(
        &ai_ctx,
        "accion",
        &format!(
            "behemoth -restart: reinicio parcial {}/{} desde la prueba #{}",
            state.restarts_used,
            MAX_PARTIAL_RESTARTS,
            state.resume_index + 1
        ),
        false,
    );
    execute_run(&o, RunMode::Resume { state }, &ai_ctx)
}

/// `behemoth -fix`: detiene procesos, limpia el workspace de pruebas, reinicia
/// el estado y ejecuta todo el programa desde cero.
pub fn fix_cli(opts: &RunOptions) -> i32 {
    let target = match crate::project_ctx::require_project(&opts.target, "-fix") {
        Ok(t) => t,
        Err(msg) => {
            eprintln!("{}", msg);
            return 1;
        }
    };
    let ai_ctx = ai::activate(&target, opts.explicit_agent);
    ai::emit_opt(
        &ai_ctx,
        "cambio",
        "behemoth -fix: reinicio forzado (detener procesos, limpiar .behemoth/work y reiniciar estado)",
        opts.explicit_agent,
    );
    println!("{}", bold("=== BEHEMOTH — REINICIO FORZADO (-fix) ==="));
    let (_killed, notes) = cancel_active(&target);
    for n in &notes {
        println!("- {}", n);
    }
    let work = work_dir(&target);
    match remove_dir_safe(&work) {
        Ok(()) => println!("- Workspace de pruebas limpiado: {}", work.display()),
        Err(e) => println!("- Aviso al limpiar {}: {}", work.display(), e),
    }
    let prev_profile = if opts.profile.is_none() {
        history::load_state(&target).profile_id
    } else {
        None
    };
    let _ = fs::remove_file(report_path(&target));
    let _ = fs::remove_file(history::state_path(&target));
    println!("- Estado de pruebas reiniciado (contador de reinicios parciales en 0).");
    let mut o = opts.clone();
    o.target = target;
    if o.profile.is_none() {
        o.profile = prev_profile;
    }
    execute_run(&o, RunMode::Full { kind: "fix".to_string() }, &ai_ctx)
}

fn print_banner() {
    let version = env!("CARGO_PKG_VERSION");
    println!("{}", bold(&format!("Behemoth {} — suite de pruebas y calidad multiplataforma", version)));
    println!("{}", dim("Escribe un número del menú o un comando (por ejemplo -start, -restart, -stop, -fix, -explore, -program, -history, -room, -exit)."));
}

/// Modo interactivo (cuando `behemoth` se ejecuta sin argumentos).
pub fn interactive_cli(base: &RunOptions) -> i32 {
    let target = crate::util::canonicalize(&base.target).unwrap_or_else(|_| base.target.clone());
    let mut opts = base.clone();
    opts.target = target.clone();
    let pctx = crate::project_ctx::resolve_project_context(&target);
    print_banner();
    if !pctx.is_project {
        println!(
            "{}",
            yellow(&format!(
                "Fuera de un proyecto ({}). Solo funcionan los comandos que no inician, detienen o continúan el programa de pruebas: {}.",
                pctx.reason, crate::project_ctx::OUTSIDE_PROJECT_COMMANDS
            ))
        );
    } else {
        println!("{}", dim(&format!("Proyecto detectado: {} ({})", pctx.root.display(), pctx.reason)));
    }
    print_menu(&target, pctx.is_project);
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    loop {
        print!("{}", cyan("behemoth> "));
        let _ = std::io::stdout().flush();
        let Some(Ok(raw)) = lines.next() else {
            println!();
            println!("Saliendo (entrada estándar cerrada).");
            return 0;
        };
        let line = raw.trim().to_string();
        if line.is_empty() {
            continue;
        }
        let first = line.split_whitespace().next().unwrap_or("").to_lowercase();
        match first.as_str() {
            "0" | "-exit" | "exit" | "salir" | "q" | "-salir" => {
                println!("{}", green("Hasta luego. Behemoth no modificó el proyecto."));
                return 0;
            }
            "1" | "-start" | "start" => {
                if !pctx.is_project {
                    eprintln!("{}", crate::project_ctx::outside_project_message("-start", &pctx));
                } else {
                    let _ = start_cli(&opts);
                }
            }
            "2" | "-restart" | "restart" => {
                if !pctx.is_project {
                    eprintln!("{}", crate::project_ctx::outside_project_message("-restart", &pctx));
                } else {
                    let _ = restart_cli(&opts);
                }
            }
            "3" | "-stop" | "stop" => {
                if !pctx.is_project {
                    eprintln!("{}", crate::project_ctx::outside_project_message("-stop", &pctx));
                } else {
                    let _ = stop_cli(&target, &opts, false);
                }
            }
            "4" | "-fix" | "fix" => {
                if !pctx.is_project {
                    eprintln!("{}", crate::project_ctx::outside_project_message("-fix", &pctx));
                } else {
                    let _ = fix_cli(&opts);
                }
            }
            "5" | "-explore" | "explore" => {
                let _ = crate::extra::explore_cli(&target);
            }
            "6" | "-program" | "program" => {
                let toks: Vec<String> = line.split_whitespace().skip(1).map(|s| s.to_string()).collect();
                crate::extra::program_cli(&toks);
            }
            "7" | "-history" | "history" => {
                if !pctx.is_project {
                    eprintln!("{}", crate::project_ctx::outside_project_message("-history", &pctx));
                } else {
                    let _ = history::history_cli(&target, &[]);
                }
            }
            "8" | "-room" | "room" => {
                let _ = crate::extra::room_cli(&target, &[], &opts);
            }
            "9" | "-help" | "help" | "ayuda" => {
                crate::print_help();
            }
            _ => {
                println!("Opción no reconocida: '{}'. Escribe un número del menú o -exit.", line);
            }
        }
        println!();
        print_menu(&target, pctx.is_project);
    }
}

fn print_menu(target: &Path, is_project: bool) {
    println!();
    if is_project {
        let st = history::load_state(target);
        let room_cfg = room::load(target);
        println!(
            "{}",
            dim(&format!(
                "Proyecto: {} · último estado: {} · reinicios parciales usados: {}/{} · room: {} (modo {})",
                target.display(),
                st.status,
                st.restarts_used,
                MAX_PARTIAL_RESTARTS,
                room_cfg.name,
                room_cfg.mode
            ))
        );
        println!("  1) -start     Iniciar el programa de pruebas (fail-fast)");
        println!("  2) -restart   Reanudar desde la prueba fallida (máx. 2 parciales; el 3.º reinicia todo)");
        println!("  3) -stop      Parada de emergencia");
        println!("  4) -fix       Reinicio forzado: limpia errores y ejecuta todo de nuevo");
        println!("  5) -explore   Exploración completa: stack, dependencias, herramientas y pruebas ejecutables");
        println!("  6) -program   Programa completo de pruebas por dominios y perfiles");
        println!("  7) -history   Historial de logs del proyecto");
        println!("  8) -room      Información y edición de la room de pruebas");
        println!("  9) -help      Ayuda");
        println!("  0) -exit      Salir");
    } else {
        println!("{}", dim(&format!("Carpeta actual: {} (fuera de un proyecto)", target.display())));
        println!("  5) -explore   Exploración completa de la carpeta actual");
        println!("  6) -program   Programa completo de pruebas por dominios y perfiles");
        println!("  8) -room      Información y edición de la room de pruebas");
        println!("  9) -help      Ayuda");
        println!("  0) -exit      Salir");
    }
}

