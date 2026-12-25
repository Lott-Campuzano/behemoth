//! Estado de ejecución, logs por ejecución e historial local del proyecto.
//!
//! Todo se guarda dentro de `<proyecto>/.behemoth/`. El comando `-history`
//! está confinado al proyecto actual: rechaza raíces de disco, el directorio
//! personal y cualquier carpeta que no sea un proyecto, y nunca sigue rutas
//! fuera de `<proyecto>/.behemoth/logs`.

use crate::context::{self, LogContext};
use crate::json::Json;
use crate::util::{iso8601_now, unix_millis};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub fn behemoth_dir(target: &Path) -> PathBuf {
    target.join(".behemoth")
}

pub fn logs_dir(target: &Path) -> PathBuf {
    behemoth_dir(target).join("logs")
}

pub fn history_path(target: &Path) -> PathBuf {
    logs_dir(target).join("history.json")
}

pub fn state_path(target: &Path) -> PathBuf {
    behemoth_dir(target).join("state.json")
}

pub fn run_path(target: &Path) -> PathBuf {
    behemoth_dir(target).join("run.json")
}

pub fn child_pid_path(target: &Path) -> PathBuf {
    behemoth_dir(target).join("child.pid")
}

pub fn report_path(target: &Path) -> PathBuf {
    behemoth_dir(target).join("report.json")
}

pub fn explore_path(target: &Path) -> PathBuf {
    behemoth_dir(target).join("explore.json")
}

// ---------------------------------------------------------------------------
// LogWriter: escribe a consola y al log del proyecto (sin códigos ANSI)
// ---------------------------------------------------------------------------

pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
                continue;
            }
        }
        out.push(c);
    }
    out
}

pub struct LogWriter {
    pub path: PathBuf,
    /// Copia del log en la carpeta única del equipo (`Documentos/Behemoth/logs`).
    pub global_path: Option<PathBuf>,
    file: Option<File>,
    global_file: Option<File>,
}

impl LogWriter {
    pub fn create(target: &Path, id: &str) -> Result<LogWriter, String> {
        let dir = logs_dir(target);
        fs::create_dir_all(&dir).map_err(|e| format!("no se pudo crear {}: {}", dir.display(), e))?;
        let path = dir.join(format!("{}.log", id));
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("no se pudo abrir el log {}: {}", path.display(), e))?;
        // Copia global en Documentos (protegida con permisos restringidos).
        let mut global_path = None;
        let mut global_file = None;
        if let Some((gdir, _notes)) = context::ensure_global_logs_dir() {
            let gpath = gdir.join(format!("{}.log", id));
            if let Ok(gf) = OpenOptions::new().create(true).append(true).open(&gpath) {
                context::protect_global_file(&gpath);
                global_path = Some(gpath);
                global_file = Some(gf);
            }
        }
        Ok(LogWriter {
            path,
            global_path,
            file: Some(file),
            global_file,
        })
    }

    fn write_file(&mut self, s: &str) {
        let clean = strip_ansi(s);
        if let Some(f) = self.file.as_mut() {
            let _ = f.write_all(clean.as_bytes());
            let _ = f.flush();
        }
        if let Some(f) = self.global_file.as_mut() {
            let _ = f.write_all(clean.as_bytes());
            let _ = f.flush();
        }
    }

    /// Imprime una línea en consola (con color) y la guarda sin ANSI en el log.
    pub fn line(&mut self, s: &str) {
        println!("{}", s);
        let _ = std::io::stdout().flush();
        self.write_file(s);
        self.write_file("\n");
    }

    pub fn empty(&mut self) {
        self.line("");
    }

    /// Imprime texto tal cual (sin salto extra) y lo guarda en el log.
    pub fn raw(&mut self, s: &str) {
        print!("{}", s);
        let _ = std::io::stdout().flush();
        self.write_file(s);
    }

    pub fn flush(&mut self) {
        if let Some(f) = self.file.as_mut() {
            let _ = f.flush();
        }
        if let Some(f) = self.global_file.as_mut() {
            let _ = f.flush();
        }
    }
}

impl Drop for LogWriter {
    fn drop(&mut self) {
        self.flush();
    }
}

// ---------------------------------------------------------------------------
// Historial de logs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct HistoryEntry {
    pub id: String,
    pub kind: String,
    pub timestamp: String,
    pub finished_at: Option<String>,
    pub status: String,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    pub duration_ms: u64,
    pub failed_test: Option<String>,
    pub failed_reason: Option<String>,
    pub log_file: String,
    pub tests: Vec<(String, String)>,
    pub restarts_used: u32,
    pub user: String,
    pub machine: String,
    pub ide: String,
    pub session: String,
    pub room_id: String,
    pub room_config: String,
    pub project: String,
}

impl HistoryEntry {
    pub fn to_json(&self) -> Json {
        let tests: Vec<Json> = self
            .tests
            .iter()
            .map(|(name, status)| Json::obj(vec![("name", Json::s(name.clone())), ("status", Json::s(status.clone()))]))
            .collect();
        Json::obj(vec![
            ("id", Json::s(self.id.clone())),
            ("kind", Json::s(self.kind.clone())),
            ("timestamp", Json::s(self.timestamp.clone())),
            ("finishedAt", Json::opt_s(self.finished_at.clone())),
            ("status", Json::s(self.status.clone())),
            ("total", Json::Int(self.total as i64)),
            ("passed", Json::Int(self.passed as i64)),
            ("failed", Json::Int(self.failed as i64)),
            ("skipped", Json::Int(self.skipped as i64)),
            ("durationMs", Json::Int(self.duration_ms as i64)),
            ("failedTest", Json::opt_s(self.failed_test.clone())),
            ("failedReason", Json::opt_s(self.failed_reason.clone())),
            ("logFile", Json::s(self.log_file.clone())),
            ("tests", Json::Arr(tests)),
            ("restartsUsed", Json::Int(self.restarts_used as i64)),
            ("user", Json::s(self.user.clone())),
            ("machine", Json::s(self.machine.clone())),
            ("ide", Json::s(self.ide.clone())),
            ("session", Json::s(self.session.clone())),
            ("roomId", Json::s(self.room_id.clone())),
            ("roomConfig", Json::s(self.room_config.clone())),
            ("project", Json::s(self.project.clone())),
        ])
    }

    pub fn from_json(v: &Json) -> Option<HistoryEntry> {
        let tests = v
            .get("tests")
            .and_then(Json::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| {
                        Some((
                            t.get("name").and_then(Json::as_str)?.to_string(),
                            t.get("status").and_then(Json::as_str).unwrap_or("").to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(HistoryEntry {
            id: v.get("id").and_then(Json::as_str)?.to_string(),
            kind: v.get("kind").and_then(Json::as_str).unwrap_or("start").to_string(),
            timestamp: v.get("timestamp").and_then(Json::as_str).unwrap_or("").to_string(),
            finished_at: v.get("finishedAt").and_then(Json::as_str).map(|s| s.to_string()),
            status: v.get("status").and_then(Json::as_str).unwrap_or("").to_string(),
            total: v.get("total").and_then(Json::as_i64).unwrap_or(0) as usize,
            passed: v.get("passed").and_then(Json::as_i64).unwrap_or(0) as usize,
            failed: v.get("failed").and_then(Json::as_i64).unwrap_or(0) as usize,
            skipped: v.get("skipped").and_then(Json::as_i64).unwrap_or(0) as usize,
            duration_ms: v.get("durationMs").and_then(Json::as_i64).unwrap_or(0) as u64,
            failed_test: v.get("failedTest").and_then(Json::as_str).map(|s| s.to_string()),
            failed_reason: v.get("failedReason").and_then(Json::as_str).map(|s| s.to_string()),
            log_file: v.get("logFile").and_then(Json::as_str).unwrap_or("").to_string(),
            tests,
            restarts_used: v.get("restartsUsed").and_then(Json::as_i64).unwrap_or(0) as u32,
            user: v.get("user").and_then(Json::as_str).unwrap_or("").to_string(),
            machine: v.get("machine").and_then(Json::as_str).unwrap_or("").to_string(),
            ide: v.get("ide").and_then(Json::as_str).unwrap_or("").to_string(),
            session: v.get("session").and_then(Json::as_str).unwrap_or("").to_string(),
            room_id: v.get("roomId").and_then(Json::as_str).unwrap_or("").to_string(),
            room_config: v.get("roomConfig").and_then(Json::as_str).unwrap_or("").to_string(),
            project: v.get("project").and_then(Json::as_str).unwrap_or("").to_string(),
        })
    }
}

pub fn load_history(target: &Path) -> Vec<HistoryEntry> {
    let Ok(text) = fs::read_to_string(history_path(target)) else { return Vec::new() };
    let Ok(v) = Json::parse(&text) else { return Vec::new() };
    v.as_array()
        .map(|arr| arr.iter().filter_map(HistoryEntry::from_json).collect())
        .unwrap_or_default()
}

pub fn save_history(target: &Path, entries: &[HistoryEntry]) -> Result<(), String> {
    let dir = logs_dir(target);
    fs::create_dir_all(&dir).map_err(|e| format!("no se pudo crear {}: {}", dir.display(), e))?;
    let json = Json::Arr(entries.iter().map(HistoryEntry::to_json).collect());
    fs::write(history_path(target), format!("{}\n", json.to_string_pretty()))
        .map_err(|e| format!("no se pudo guardar {}: {}", history_path(target).display(), e))
}

pub fn upsert_history(target: &Path, entry: &HistoryEntry) {
    let mut entries = load_history(target);
    if let Some(existing) = entries.iter_mut().find(|e| e.id == entry.id) {
        *existing = entry.clone();
    } else {
        entries.push(entry.clone());
    }
    let _ = save_history(target, &entries);
}

/// Genera el ID exacto y no repetible del log con el formato
/// `IDcuarto-IDusuario-fecha-hora` (fecha `YYYYMMDD`, hora `HHMMSS` UTC).
/// Si coincidiera con un log existente (misma room, usuario y segundo), añade
/// un sufijo numérico secuencial para garantizar que nunca se repita.
pub fn new_log_id(target: &Path, ctx: &LogContext) -> String {
    let (date, time) = ctx.compact_parts();
    let room = context::slugify(&ctx.room_id, 64);
    let user = if ctx.user_slug.is_empty() {
        "usuario".to_string()
    } else {
        ctx.user_slug.clone()
    };
    let base = format!("{}-{}-{}-{}", room, user, date, time);
    let global = context::global_logs_dir();
    // Registro en memoria: dos IDs pedidos en el mismo segundo (aunque el
    // primero todavía no se haya escrito a disco) nunca pueden coincidir.
    static ISSUED: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    let issued = ISSUED.get_or_init(|| Mutex::new(std::collections::HashSet::new()));
    let exists = |id: &str| {
        logs_dir(target).join(format!("{}.log", id)).exists()
            || global
                .as_ref()
                .map(|g| g.join(format!("{}.log", id)).exists())
                .unwrap_or(false)
            || issued.lock().map(|set| set.contains(id)).unwrap_or(false)
    };
    if !exists(&base) {
        if let Ok(mut set) = issued.lock() {
            set.insert(base.clone());
        }
        return base;
    }
    for attempt in 2..100_000u32 {
        let candidate = format!("{}-{}", base, attempt);
        if !exists(&candidate) {
            if let Ok(mut set) = issued.lock() {
                set.insert(candidate.clone());
            }
            return candidate;
        }
    }
    let _ = unix_millis();
    format!("{}-{}", base, std::process::id())
}

/// Valida que `target` sea la raíz de un proyecto y no una carpeta prohibida.
/// Se considera proyecto a la carpeta o archivo abierto en un IDE/editor de
/// código, o a toda carpeta con un marcador de proyecto conocido.
pub fn validate_project_context(target: &Path) -> Result<PathBuf, String> {
    let canon = crate::util::canonicalize(target)
        .map_err(|e| format!("no se pudo resolver la carpeta actual {}: {}", target.display(), e))?;
    if !canon.is_dir() {
        return Err(format!("{} no es una carpeta válida", canon.display()));
    }
    if canon.parent().is_none() {
        return Err("behemoth -history no puede ejecutarse en la raíz de un disco o sistema de archivos".to_string());
    }
    let home_keys = ["HOME", "USERPROFILE"];
    for key in home_keys {
        if let Some(home) = env::var_os(key) {
            if let Ok(home_canon) = crate::util::canonicalize(PathBuf::from(home)) {
                if canon == home_canon || home_canon.starts_with(&canon) {
                    return Err(
                        "behemoth -history no puede ejecutarse en el directorio personal ni en una carpeta superior"
                            .to_string(),
                    );
                }
            }
        }
    }
    if crate::project_ctx::find_project_marker(&canon).is_none() && !crate::project_ctx::ide_opened_project(&canon) {
        return Err(format!(
            "behemoth -history solo está disponible dentro de un proyecto: se considera proyecto la carpeta o archivo abierto en un IDE/editor de código, o una carpeta con package.json, Cargo.toml, index.html, .git u otro marcador ({} no lo es)",
            canon.display()
        ));
    }
    Ok(canon)
}

fn valid_log_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 120
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !id.contains("..")
}

/// Resuelve un log dentro de `.behemoth/logs` sin permitir escapes del proyecto.
pub fn resolve_log_path(project_canon: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_log_id(id) {
        return Err(format!("identificador de log inválido: '{}'", id));
    }
    let allowed_dir = crate::util::canonicalize(project_canon.join(".behemoth").join("logs"))
        .map_err(|e| format!("no se pudo abrir .behemoth/logs del proyecto: {}", e))?;
    let file = allowed_dir.join(format!("{}.log", id));
    let canon = crate::util::canonicalize(file)
        .map_err(|_| format!("el log '{}' no existe en este proyecto", id))?;
    if !canon.starts_with(&allowed_dir) || !canon.is_file() {
        return Err("acceso denegado: el log solicitado está fuera del proyecto".to_string());
    }
    Ok(canon)
}

/// Implementación de `behemoth -history [show <id|latest>|--json]`.
pub fn history_cli(cwd: &Path, args: &[String]) -> i32 {
    let canon = match validate_project_context(cwd) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[FAIL] {}", e);
            return 1;
        }
    };
    let entries = load_history(&canon);
    let json_mode = args.iter().any(|a| a == "--json");
    let show_idx = args.iter().position(|a| a == "show" || a == "--show" || a == "ver");
    if let Some(idx) = show_idx {
        let selector = args.get(idx + 1).map(|s| s.as_str()).unwrap_or("latest");
        let entry = if selector == "latest" || selector == "last" || selector == "ultimo" || selector == "último" {
            entries.last()
        } else {
            entries.iter().find(|e| e.id == selector)
        };
        let Some(entry) = entry else {
            eprintln!("[FAIL] No se encontró el log '{}' en este proyecto.", selector);
            return 1;
        };
        let path = match resolve_log_path(&canon, &entry.id) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[FAIL] {}", e);
                return 1;
            }
        };
        match fs::read_to_string(&path) {
            Ok(content) => {
                print!("{}", content);
                if !content.ends_with('\n') {
                    println!();
                }
                0
            }
            Err(e) => {
                eprintln!("[FAIL] No se pudo leer {}: {}", path.display(), e);
                1
            }
        }
    } else if json_mode {
        let arr = Json::Arr(entries.iter().map(HistoryEntry::to_json).collect());
        println!("{}", arr.to_string_pretty());
        0
    } else {
        println!("=== BEHEMOTH — HISTORIAL DE LOGS DEL PROYECTO ===");
        println!("Proyecto: {}\n", canon.display());
        if entries.is_empty() {
            println!("No hay logs registrados todavía en este proyecto. Ejecuta `behemoth -start` para crear el primero.");
            return 0;
        }
        for (i, e) in entries.iter().enumerate().rev() {
            let status_label = match e.status.as_str() {
                "passed" => "APROBADO",
                "failed" => "FALLIDO",
                "stopped" => "DETENIDO",
                "running" => "EN EJECUCIÓN",
                other => other,
            };
            println!(
                "[{}] {} · {} · {} · {}/{} PASS · {} FAIL · {} OMITIDAS · {} ms",
                i + 1,
                e.id,
                e.timestamp,
                status_label,
                e.passed,
                e.total,
                e.failed,
                e.skipped,
                e.duration_ms
            );
            println!("    Tipo: {} · Reinicios parciales usados: {}/2", e.kind, e.restarts_used);
            if !e.user.is_empty() || !e.machine.is_empty() || !e.ide.is_empty() {
                println!(
                    "    Usuario: {} · Sesión: {} · Máquina: {} · IDE/Editor: {}",
                    e.user, e.session, e.machine, e.ide
                );
            }
            if !e.room_id.is_empty() {
                println!("    Room: {} · Config room: {}", e.room_id, e.room_config);
            }
            println!("    Log: {}", e.log_file);
            if let Some(ft) = &e.failed_test {
                println!("    Prueba fallida: {}", ft);
            }
            if let Some(fr) = &e.failed_reason {
                println!("    Motivo: {}", fr);
            }
            if !e.tests.is_empty() {
                println!("    Pruebas evaluadas en este log:");
                for (name, status) in &e.tests {
                    println!("      [{}] {}", status, name);
                }
            }
            println!();
        }
        println!(
            "Total: {} log(s). Para ver un log completo: behemoth -history show <id|latest>",
            entries.len()
        );
        0
    }
}

// ---------------------------------------------------------------------------
// Estado de ejecución y ejecución activa
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct RunState {
    pub status: String,
    pub updated_at: String,
    pub total: usize,
    pub passed: Vec<String>,
    pub failed_id: Option<String>,
    pub failed_index: Option<usize>,
    pub resume_index: usize,
    pub skipped: Vec<String>,
    pub restarts_used: u32,
    /// Identificador del perfil de pruebas usado en la ejecución (se conserva
    /// para que `-restart` y `-fix` reanuden con el mismo perfil).
    pub profile_id: Option<String>,
    pub current_log_id: Option<String>,
    pub last_started_at: Option<String>,
    pub last_finished_at: Option<String>,
}

impl Default for RunState {
    fn default() -> Self {
        RunState {
            status: "idle".to_string(),
            updated_at: iso8601_now(),
            total: 0,
            passed: Vec::new(),
            failed_id: None,
            failed_index: None,
            resume_index: 0,
            skipped: Vec::new(),
            restarts_used: 0,
            profile_id: None,
            current_log_id: None,
            last_started_at: None,
            last_finished_at: None,
        }
    }
}

impl RunState {
    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("status", Json::s(self.status.clone())),
            ("updatedAt", Json::s(self.updated_at.clone())),
            ("total", Json::Int(self.total as i64)),
            ("passed", Json::str_arr(&self.passed)),
            ("failedId", Json::opt_s(self.failed_id.clone())),
            (
                "failedIndex",
                match self.failed_index {
                    Some(i) => Json::Int(i as i64),
                    None => Json::Null,
                },
            ),
            ("resumeIndex", Json::Int(self.resume_index as i64)),
            ("skipped", Json::str_arr(&self.skipped)),
            ("restartsUsed", Json::Int(self.restarts_used as i64)),
            ("profile", Json::opt_s(self.profile_id.clone())),
            ("currentLogId", Json::opt_s(self.current_log_id.clone())),
            ("lastStartedAt", Json::opt_s(self.last_started_at.clone())),
            ("lastFinishedAt", Json::opt_s(self.last_finished_at.clone())),
        ])
    }

    pub fn from_json(v: &Json) -> RunState {
        let mut st = RunState::default();
        if let Some(s) = v.get("status").and_then(Json::as_str) {
            st.status = s.to_string();
        }
        if let Some(s) = v.get("updatedAt").and_then(Json::as_str) {
            st.updated_at = s.to_string();
        }
        st.total = v.get("total").and_then(Json::as_i64).unwrap_or(0) as usize;
        st.passed = v
            .get("passed")
            .and_then(Json::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        st.failed_id = v.get("failedId").and_then(Json::as_str).map(|s| s.to_string());
        st.failed_index = v.get("failedIndex").and_then(Json::as_i64).map(|i| i as usize);
        st.resume_index = v.get("resumeIndex").and_then(Json::as_i64).unwrap_or(0) as usize;
        st.skipped = v
            .get("skipped")
            .and_then(Json::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        st.restarts_used = v.get("restartsUsed").and_then(Json::as_i64).unwrap_or(0) as u32;
        st.profile_id = v.get("profile").and_then(Json::as_str).map(|s| s.to_string());
        st.current_log_id = v.get("currentLogId").and_then(Json::as_str).map(|s| s.to_string());
        st.last_started_at = v.get("lastStartedAt").and_then(Json::as_str).map(|s| s.to_string());
        st.last_finished_at = v.get("lastFinishedAt").and_then(Json::as_str).map(|s| s.to_string());
        st
    }
}

pub fn load_state(target: &Path) -> RunState {
    let Ok(text) = fs::read_to_string(state_path(target)) else { return RunState::default() };
    match Json::parse(&text) {
        Ok(v) => RunState::from_json(&v),
        Err(_) => RunState::default(),
    }
}

pub fn save_state(target: &Path, state: &RunState) -> Result<(), String> {
    let dir = behemoth_dir(target);
    fs::create_dir_all(&dir).map_err(|e| format!("no se pudo crear {}: {}", dir.display(), e))?;
    fs::write(state_path(target), format!("{}\n", state.to_json().to_string_pretty()))
        .map_err(|e| format!("no se pudo guardar {}: {}", state_path(target).display(), e))
}

#[derive(Clone, Debug, Default)]
pub struct ActiveRun {
    pub pid: u32,
    pub target: String,
    pub started_at: String,
    pub server_pid: Option<u32>,
    pub base_url: Option<String>,
    pub log_id: Option<String>,
    pub current_test: Option<String>,
    pub room_name: Option<String>,
}

impl ActiveRun {
    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("pid", Json::Int(self.pid as i64)),
            ("target", Json::s(self.target.clone())),
            ("startedAt", Json::s(self.started_at.clone())),
            (
                "serverPid",
                match self.server_pid {
                    Some(p) => Json::Int(p as i64),
                    None => Json::Null,
                },
            ),
            ("baseUrl", Json::opt_s(self.base_url.clone())),
            ("logId", Json::opt_s(self.log_id.clone())),
            ("currentTest", Json::opt_s(self.current_test.clone())),
            ("roomName", Json::opt_s(self.room_name.clone())),
        ])
    }

    pub fn from_json(v: &Json) -> Option<ActiveRun> {
        Some(ActiveRun {
            pid: v.get("pid").and_then(Json::as_i64).unwrap_or(0) as u32,
            target: v.get("target").and_then(Json::as_str).unwrap_or("").to_string(),
            started_at: v.get("startedAt").and_then(Json::as_str).unwrap_or("").to_string(),
            server_pid: v.get("serverPid").and_then(Json::as_i64).map(|p| p as u32),
            base_url: v.get("baseUrl").and_then(Json::as_str).map(|s| s.to_string()),
            log_id: v.get("logId").and_then(Json::as_str).map(|s| s.to_string()),
            current_test: v.get("currentTest").and_then(Json::as_str).map(|s| s.to_string()),
            room_name: v.get("roomName").and_then(Json::as_str).map(|s| s.to_string()),
        })
    }
}

pub fn save_active(target: &Path, run: &ActiveRun) -> Result<(), String> {
    let dir = behemoth_dir(target);
    fs::create_dir_all(&dir).map_err(|e| format!("no se pudo crear {}: {}", dir.display(), e))?;
    fs::write(run_path(target), format!("{}\n", run.to_json().to_string_pretty()))
        .map_err(|e| format!("no se pudo guardar {}: {}", run_path(target).display(), e))
}

pub fn load_active(target: &Path) -> Option<ActiveRun> {
    let text = fs::read_to_string(run_path(target)).ok()?;
    let v = Json::parse(&text).ok()?;
    ActiveRun::from_json(&v)
}

pub fn remove_active(target: &Path) {
    let _ = fs::remove_file(run_path(target));
    let _ = fs::remove_file(child_pid_path(target));
}

/// Comprueba que una ruta permanezca dentro de `root` (sin componentes `..`).
pub fn path_within(root: &Path, candidate: &Path) -> bool {
    let Ok(root_canon) = crate::util::canonicalize(root) else { return false };
    let Ok(cand_canon) = crate::util::canonicalize(candidate) else { return false };
    if !cand_canon.starts_with(&root_canon) {
        return false;
    }
    !candidate.components().any(|c| matches!(c, Component::ParentDir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Serializa las pruebas que modifican BEHEMOTH_GLOBAL_LOGS_DIR.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn temp_project() -> PathBuf {
        let dir = crate::util::make_temp_dir("behemoth-history-").unwrap();
        fs::write(dir.join("index.html"), "<!doctype html><html lang=\"es\"><title>x</title></html>").unwrap();
        dir
    }

    #[test]
    fn log_id_y_historial_se_guardan_en_el_proyecto() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = temp_project();
        // Aislar la copia global en una carpeta temporal para la prueba.
        let global = crate::util::make_temp_dir("behemoth-global-").unwrap();
        env::set_var("BEHEMOTH_GLOBAL_LOGS_DIR", global.join("logs"));
        let room = crate::room::RoomConfig::defaults(&dir);
        let ctx = LogContext::detect(&dir, &room, "local");
        let id = new_log_id(&dir, &ctx);
        assert!(id.starts_with(&room.name), "el ID debe iniciar con el ID de la room: {}", id);
        assert!(id.contains(&ctx.user_slug), "el ID debe incluir el usuario: {}", id);
        let parts: Vec<&str> = id.rsplitn(3, '-').collect();
        assert_eq!(parts[0].len(), 6, "hora HHMMSS: {}", id);
        assert_eq!(parts[1].len(), 8, "fecha YYYYMMDD: {}", id);
        // Dos IDs en el mismo segundo nunca se repiten.
        let id2 = new_log_id(&dir, &ctx);
        assert_ne!(id, id2);
        let mut log = LogWriter::create(&dir, &id).unwrap();
        log.line("\x1b[32m[PASS]\x1b[0m prueba");
        drop(log);
        let content = fs::read_to_string(logs_dir(&dir).join(format!("{}.log", id))).unwrap();
        assert!(content.contains("[PASS] prueba"));
        assert!(!content.contains('\x1b'));
        // La copia global también existe y tiene el mismo contenido.
        let global_copy = global.join("logs").join(format!("{}.log", id));
        assert!(global_copy.is_file(), "debe existir la copia global {}", global_copy.display());
        assert!(fs::read_to_string(&global_copy).unwrap().contains("[PASS] prueba"));
        let entry = HistoryEntry {
            id: id.clone(),
            kind: "start".to_string(),
            timestamp: iso8601_now(),
            finished_at: Some(iso8601_now()),
            status: "failed".to_string(),
            total: 3,
            passed: 2,
            failed: 1,
            skipped: 0,
            duration_ms: 120,
            failed_test: Some("Prueba X".to_string()),
            failed_reason: Some("exit code 1".to_string()),
            log_file: format!(".behemoth/logs/{}.log", id),
            tests: vec![
                ("Prueba A".to_string(), "PASS".to_string()),
                ("Prueba X".to_string(), "FAIL".to_string()),
            ],
            restarts_used: 0,
            user: ctx.user.clone(),
            machine: ctx.machine.clone(),
            ide: ctx.ide.clone(),
            session: ctx.session.clone(),
            room_id: ctx.room_id.clone(),
            room_config: ctx.room_config.clone(),
            project: ctx.project.clone(),
        };
        upsert_history(&dir, &entry);
        let loaded = load_history(&dir);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].failed_test.as_deref(), Some("Prueba X"));
        assert_eq!(loaded[0].tests.len(), 2);
        assert_eq!(loaded[0].ide, ctx.ide);
        assert_eq!(loaded[0].room_config, ctx.room_config);
        env::remove_var("BEHEMOTH_GLOBAL_LOGS_DIR");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&global);
    }

    #[test]
    fn history_rechaza_carpetas_que_no_son_proyecto_y_escapes() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = crate::util::make_temp_dir("behemoth-noproject-").unwrap();
        let res = validate_project_context(&dir);
        assert!(res.is_err(), "una carpeta vacía no debe ser contexto válido de -history");
        let _ = fs::remove_dir_all(&dir);

        let proj = temp_project();
        fs::create_dir_all(logs_dir(&proj)).unwrap();
        let global = crate::util::make_temp_dir("behemoth-global2-").unwrap();
        env::set_var("BEHEMOTH_GLOBAL_LOGS_DIR", global.join("logs"));
        let room = crate::room::RoomConfig::defaults(&proj);
        let ctx = LogContext::detect(&proj, &room, "local");
        let sid = new_log_id(&proj, &ctx);
        let _ = LogWriter::create(&proj, &sid).unwrap();
        env::remove_var("BEHEMOTH_GLOBAL_LOGS_DIR");
        let _ = fs::remove_dir_all(&global);
        let canon = validate_project_context(&proj).unwrap();
        assert!(resolve_log_path(&canon, &sid).is_ok());
        assert!(resolve_log_path(&canon, "../state").is_err());
        assert!(resolve_log_path(&canon, "..\\state").is_err());
        assert!(resolve_log_path(&canon, "no-existe").is_err());
        let _ = fs::remove_dir_all(&proj);
    }

    #[test]
    fn estado_conserva_el_perfil_de_pruebas() {
        let mut st = RunState::default();
        st.status = "failed".to_string();
        st.profile_id = Some("mi-sitio".to_string());
        let restored = RunState::from_json(&st.to_json());
        assert_eq!(restored.profile_id.as_deref(), Some("mi-sitio"));
        assert_eq!(RunState::from_json(&Json::obj(vec![])).profile_id, None);
    }

    #[test]
    fn path_within_evita_escapes() {
        let dir = temp_project();
        let inside = dir.join("index.html");
        assert!(path_within(&dir, &inside));
        let outside = dir.parent().unwrap().join("Cargo.toml");
        assert!(!path_within(&dir, &outside));
        let _ = fs::remove_dir_all(&dir);
    }
}
