//! Contexto de trazabilidad de cada ejecución de Behemoth.
//!
//! Cada log registra: fecha completa, hora con segundos, usuario/sesión,
//! máquina, IDE o editor de código, room de pruebas (ID + configuración) y
//! proyecto. Los logs se guardan en `<proyecto>/.behemoth/logs/` y además se
//! copian a una carpeta única del equipo: `<Documentos>/Behemoth/logs/`,
//! protegida con permisos restringidos (root/sudo/administrador).
//!
//! El ID de cada log es exacto y no repetible con el formato:
//! `IDcuarto-IDusuario-fecha-hora` (p. ej. `behemoth-room-demo-a1b2c3d4-pc-20261220-153045`).

use crate::room::RoomConfig;
use crate::util::iso8601_now;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Default)]
pub struct LogContext {
    /// Fecha y hora completa en ISO-8601 UTC (`2026-12-20T15:30:45.123Z`).
    pub timestamp: String,
    /// `YYYY-MM-DD`
    pub date: String,
    /// `HH:MM:SS` (UTC)
    pub time: String,
    pub user: String,
    pub user_slug: String,
    pub profile: String,
    pub session: String,
    pub machine: String,
    pub os: String,
    pub ide: String,
    pub ide_evidence: String,
    pub room_id: String,
    pub room_mode_requested: String,
    pub room_mode_active: String,
    pub room_config: String,
    pub project: String,
    pub log_id: String,
    /// Carpeta global de logs del equipo (Documentos/Behemoth/logs).
    pub global_dir: Option<PathBuf>,
    pub protection_notes: Vec<String>,
}

fn env_first(keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Ok(v) = env::var(key) {
            let v = v.trim().to_string();
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

pub fn slugify(value: &str, max_len: usize) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for c in value.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.') {
            out.push(c.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    let mut truncated: String = trimmed.chars().take(max_len).collect();
    while truncated.ends_with('-') || truncated.ends_with('.') {
        truncated.pop();
    }
    if truncated.is_empty() {
        "desconocido".to_string()
    } else {
        truncated
    }
}

fn current_user() -> String {
    env_first(&["USERNAME", "USER", "LOGNAME"]).unwrap_or_else(|| "usuario".to_string())
}

fn current_profile() -> String {
    env_first(&["USERPROFILE", "HOME"]).unwrap_or_else(|| "(perfil desconocido)".to_string())
}

fn current_machine() -> String {
    if let Some(v) = env_first(&["COMPUTERNAME", "HOSTNAME"]) {
        return v;
    }
    if let Ok(v) = fs::read_to_string("/etc/hostname") {
        let v = v.trim().to_string();
        if !v.is_empty() {
            return v;
        }
    }
    if cfg!(windows) {
        if let Ok(v) = env::var("NAME") {
            if !v.trim().is_empty() {
                return v.trim().to_string();
            }
        }
    }
    "equipo-desconocido".to_string()
}

fn current_session() -> String {
    if let Some(v) = env_first(&["BEHEMOTH_SESSION_ID"]) {
        return v;
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some(v) = env_first(&["SESSIONNAME"]) {
        parts.push(v);
    }
    if let Some(v) = env_first(&["SSH_CONNECTION", "SSH_TTY"]) {
        parts.push(format!("ssh={}", v));
    }
    if let Some(v) = env_first(&["TERM_SESSION_ID", "WT_SESSION", "TMUX_PANE"]) {
        let short: String = v.chars().take(24).collect();
        parts.push(format!("terminal={}", short));
    }
    if parts.is_empty() {
        let user = current_user();
        let pid = std::process::id();
        format!("local-{}-pid{}", slugify(&user, 16), pid)
    } else {
        parts.join(" ")
    }
}

/// Detecta el IDE o editor de código que lanzó Behemoth a partir de variables
/// de entorno conocidas (VS Code, Cursor, JetBrains, Zed, Neovim, Emacs,
/// agentes de IA, terminales, etc.).
pub fn detect_ide() -> (String, String) {
    let rules: [(&str, &[&str]); 24] = [
        ("Cursor", &["CURSOR_TRACE_ID", "CURSOR_AGENT", "CURSOR_SESSION_ID", "CURSOR_CLI"]),
        ("Visual Studio Code", &["VSCODE_PID", "VSCODE_IPC_HOOK", "VSCODE_IPC_HOOK_CLI", "VSCODE_CWD", "VSCODE_INJECTION", "VSCODE_GIT_ASKPASS_MAIN"]),
        ("Windsurf", &["WINDSURF_SESSION_ID", "WINDSURF_AGENT", "WINDSURF_CWD"]),
        ("OpenCode", &["OPENCODE_SESSION_ID", "OPENCODE"]),
        ("Claude Code", &["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_SSE_PORT"]),
        ("Codex", &["CODEX_SANDBOX", "CODEX_SESSION_ID", "OPENAI_CODEX"]),
        ("Aider", &["AIDER_MODEL", "AIDER_SESSION"]),
        ("Gemini CLI", &["GEMINI_CLI", "GEMINI_SESSION_ID"]),
        ("Goose", &["GOOSE_SESSION_ID"]),
        ("Devin", &["DEVIN_SESSION_ID"]),
        ("Zed", &["ZED_TERM", "ZED_SESSION_ID", "ZED_AGENT"]),
        ("JetBrains IDE", &["IDEA_INITIAL_DIRECTORIES", "JETBRAINS_IDE", "PYCHARM_HOSTED", "CLION_IDE", "WEBSTORM_HOSTED", "RIDER_HOSTED", "ANDROID_STUDIO"]),
        ("Neovim", &["NVIM", "NVIM_LISTEN_ADDRESS", "NVIM_LOG_FILE"]),
        ("Vim", &["VIMRUNTIME", "VIM"]),
        ("Emacs", &["EMACS", "INSIDE_EMACS"]),
        ("Sublime Text", &["SUBLIME_LINTER_PROJECT", "SUBLIME"]),
        ("Atom", &["ATOM_HOME"]),
        ("Nova", &["NOVA_EDITOR"]),
        ("TextMate", &["TMUX"]),
        ("Android Studio", &["STUDIO_JDK"]),
        ("Xcode", &["XCODE_VERSION_ACTUAL", "XCODE_XCCONFIG_FILE"]),
        ("Eclipse", &["ECLIPSE_HOME"]),
        ("Visual Studio", &["VSAPPIDNAME", "DEVENV_DIR"]),
        ("Delphi / RAD Studio", &["BDS"]),
    ];
    let mut hits: Vec<(String, String)> = Vec::new();
    for (name, keys) in rules {
        for key in keys {
            if let Ok(v) = env::var(key) {
                if !v.trim().is_empty() && v != "0" {
                    hits.push((name.to_string(), format!("{}={}", key, v.chars().take(48).collect::<String>())));
                    break;
                }
            }
        }
    }
    // TERM_PROGRAM permite distinguir VS Code / Cursor / Apple Terminal / WezTerm, etc.
    if let Ok(tp) = env::var("TERM_PROGRAM") {
        let low = tp.to_lowercase();
        let named = if low.contains("vscode") {
            Some("Visual Studio Code")
        } else if low.contains("cursor") {
            Some("Cursor")
        } else if low.contains("windsurf") {
            Some("Windsurf")
        } else if low.contains("zed") {
            Some("Zed")
        } else if low.contains("iterm") {
            Some("iTerm2 (terminal)")
        } else if low.contains("wezterm") {
            Some("WezTerm (terminal)")
        } else if low.contains("ghostty") {
            Some("Ghostty (terminal)")
        } else if low.contains("apple_terminal") {
            Some("Terminal.app (terminal)")
        } else {
            None
        };
        if let Some(n) = named {
            let ev = format!("TERM_PROGRAM={}", tp);
            if !hits.iter().any(|(h, _)| h == n) {
                hits.insert(0, (n.to_string(), ev));
            }
        }
    }
    if let Ok(te) = env::var("TERMINAL_EMULATOR") {
        if te.to_lowercase().contains("jetbrains") && !hits.iter().any(|(h, _)| h == "JetBrains IDE") {
            hits.push(("JetBrains IDE".to_string(), format!("TERMINAL_EMULATOR={}", te)));
        }
    }
    if !hits.is_empty() {
        // Prioriza IDE/editor sobre terminales genéricas.
        let is_terminal = |s: &str| s.contains("(terminal)");
        let chosen = hits
            .iter()
            .find(|(n, _)| !is_terminal(n))
            .or_else(|| hits.first())
            .cloned()
            .unwrap();
        let evidence = hits
            .iter()
            .map(|(n, e)| format!("{} ({})", n, e))
            .collect::<Vec<_>>()
            .join(", ");
        return (chosen.0, evidence);
    }
    if env::var_os("WT_SESSION").is_some() {
        return ("Windows Terminal (terminal)".to_string(), "WT_SESSION definido".to_string());
    }
    if let Ok(tp) = env::var("TERM_PROGRAM") {
        if !tp.trim().is_empty() {
            return (format!("{} (terminal)", tp.trim()), format!("TERM_PROGRAM={}", tp.trim()));
        }
    }
    if let Some(term) = env_first(&["TERM"]) {
        return (format!("Terminal ({})", term), format!("TERM={}", term));
    }
    ("Terminal / consola del sistema".to_string(), "sin variables de IDE/editor; se asume terminal local".to_string())
}

/// Carpeta única de logs del equipo: `<Documentos>/Behemoth/logs`.
pub fn global_logs_dir() -> Option<PathBuf> {
    if let Ok(p) = env::var("BEHEMOTH_GLOBAL_LOGS_DIR") {
        let p = p.trim().to_string();
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    let home = env_first(&["USERPROFILE", "HOME"]).map(PathBuf::from);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(od) = env::var("OneDrive") {
        let od = PathBuf::from(od);
        candidates.push(od.join("Documents"));
        candidates.push(od.join("Documentos"));
    }
    if let Some(h) = &home {
        candidates.push(h.join("OneDrive").join("Documents"));
        candidates.push(h.join("OneDrive").join("Documentos"));
    }
    #[cfg(target_os = "linux")]
    if let Some(h) = &home {
        if let Ok(cfg) = fs::read_to_string(h.join(".config").join("user-dirs.dirs")) {
            for line in cfg.lines() {
                if let Some(rest) = line.trim().strip_prefix("XDG_DOCUMENTS_DIR=") {
                    let val = rest.trim().trim_matches('"').replace("$HOME", &h.to_string_lossy());
                    if !val.is_empty() {
                        candidates.insert(0, PathBuf::from(val));
                    }
                }
            }
        }
    }
    if let Some(h) = &home {
        candidates.push(h.join("Documents"));
        candidates.push(h.join("Documentos"));
    }
    let docs = candidates
        .into_iter()
        .find(|p| p.is_dir())
        .or_else(|| home.map(|h| h.join("Documents")))?;
    Some(docs.join("Behemoth").join("logs"))
}

fn already_hardened(key: &str) -> bool {
    static DONE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let set = DONE.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut guard) = set.lock() {
        if guard.contains(key) {
            return true;
        }
        guard.insert(key.to_string());
    }
    false
}

fn is_elevated_windows() -> bool {
    Command::new("net")
        .args(["session"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Restringe los permisos de la carpeta global de logs:
/// - Unix: 700 en directorios y 600 en archivos (solo propietario/root; si se
///   ejecuta como root, la propiedad pasa a root).
/// - Windows: desactiva la herencia y deja solo SYSTEM, Administradores y (si
///   el proceso no está elevado) el usuario propietario actual.
pub fn protect_global_dir(dir: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    let key = dir.to_string_lossy().to_string();
    if already_hardened(&key) {
        return notes;
    }
    #[cfg(windows)]
    {
        let elevated = is_elevated_windows();
        let mut args: Vec<String> = vec![
            dir.to_string_lossy().to_string(),
            "/inheritance:r".to_string(),
            "/grant:r".to_string(),
            "*S-1-5-18:(OI)(CI)F".to_string(),
            "*S-1-5-32-544:(OI)(CI)F".to_string(),
        ];
        if !elevated {
            let user = env_first(&["USERDOMAIN"]).map(|d| format!("{}\\{}", d, current_user())).unwrap_or_else(current_user);
            args.push("/grant:r".to_string());
            args.push(format!("{}:(OI)(CI)F", user));
        }
        args.extend([
            "/T".to_string(),
            "/C".to_string(),
            "/Q".to_string(),
        ]);
        let out = Command::new("icacls").args(&args).stdin(Stdio::null()).output();
        match out {
            Ok(o) if o.status.success() => {
                notes.push(if elevated {
                    "Permisos globales (Windows): solo SYSTEM y Administradores.".to_string()
                } else {
                    "Permisos globales (Windows): herencia desactivada; solo SYSTEM, Administradores y el usuario propietario actual (se requieren permisos de administrador para cualquier otro acceso).".to_string()
                });
            }
            Ok(o) => notes.push(format!(
                "Aviso: no se pudieron restringir los permisos globales con icacls (código {}).",
                o.status.code().unwrap_or(-1)
            )),
            Err(e) => notes.push(format!("Aviso: icacls no disponible para restringir permisos globales: {}", e)),
        }
    }
    #[cfg(unix)]
    {
        let is_root = Command::new("id")
            .arg("-u")
            .stdin(Stdio::null())
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
            .unwrap_or(false);
        let _ = Command::new("chmod")
            .args(["700", &dir.to_string_lossy()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if is_root {
            // Lectura/escritura exclusiva de root.
            let _ = Command::new("chown")
                .args(["-R", "root:root", &dir.to_string_lossy()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let _ = Command::new("chmod")
                .args(["-R", "go-rwx", &dir.to_string_lossy()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            notes.push("Permisos globales (Unix): carpeta y logs propiedad de root con 700/600; solo root/sudo puede acceder directamente.".to_string());
        } else {
            notes.push("Permisos globales (Unix): 700/600 del propietario; solo el propietario o root/sudo puede acceder.".to_string());
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        notes.push("Permisos globales: sistema no soportado; se aplican solo permisos del sistema de archivos local.".to_string());
    }
    notes
}

/// Asegura la carpeta global de logs y aplica su protección.
pub fn ensure_global_logs_dir() -> Option<(PathBuf, Vec<String>)> {
    let dir = global_logs_dir()?;
    if let Err(e) = fs::create_dir_all(&dir) {
        return Some((dir.clone(), vec![format!("Aviso: no se pudo crear la carpeta global de logs {}: {}", dir.display(), e)]));
    }
    // Protege también la carpeta dedicada `Behemoth` que contiene a `logs`,
    // pero nunca una carpeta genérica (p. ej. Documentos o una ruta temporal).
    if let Some(parent) = dir.parent() {
        let dedicated = parent
            .file_name()
            .map(|n| n.to_string_lossy().eq_ignore_ascii_case("behemoth"))
            .unwrap_or(false);
        if dedicated && parent.exists() {
            let _ = protect_global_dir(parent);
        }
    }
    let notes = protect_global_dir(&dir);
    Some((dir, notes))
}

/// Aplica permisos restrictivos a un archivo dentro de la carpeta global.
pub fn protect_global_file(file: &Path) {
    #[cfg(unix)]
    {
        if let Ok(uid) = Command::new("id").arg("-u").stdin(Stdio::null()).output() {
            let is_root = String::from_utf8_lossy(&uid.stdout).trim() == "0";
            if is_root {
                let _ = Command::new("chown").args(["root:root", &file.to_string_lossy()]).status();
            }
        }
        let _ = Command::new("chmod")
            .args(["600", &file.to_string_lossy()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(unix))]
    {
        let _ = file;
    }
}

impl LogContext {
    /// Construye el contexto actual (sin log_id ni carpeta global todavía).
    pub fn detect(target: &Path, room: &RoomConfig, active_mode: &str) -> LogContext {
        let iso = iso8601_now();
        let date = iso.chars().take(10).collect::<String>();
        let time = iso.chars().skip(11).take(8).collect::<String>();
        let user = current_user();
        let (ide, evidence) = detect_ide();
        let room_id = room.name.clone();
        LogContext {
            timestamp: iso,
            date,
            time,
            user_slug: slugify(&user, 24),
            user,
            profile: current_profile(),
            session: current_session(),
            machine: current_machine(),
            os: format!("{} {} ({})", env::consts::OS, env::consts::ARCH, env::consts::FAMILY),
            ide,
            ide_evidence: evidence,
            room_id,
            room_mode_requested: room.mode.clone(),
            room_mode_active: active_mode.to_string(),
            room_config: room.to_json().to_string_compact(),
            project: crate::util::canonicalize(target).unwrap_or_else(|_| target.to_path_buf()).to_string_lossy().to_string(),
            log_id: String::new(),
            global_dir: None,
            protection_notes: Vec::new(),
        }
    }

    /// Fecha y hora compactas para el ID: `YYYYMMDD` y `HHMMSS`.
    pub fn compact_parts(&self) -> (String, String) {
        let digits: String = self.timestamp.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() >= 14 {
            (digits[0..8].to_string(), digits[8..14].to_string())
        } else {
            ("00000000".to_string(), "000000".to_string())
        }
    }

    pub fn header_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        lines.push("=== BEHEMOTH — REGISTRO DE EJECUCIÓN (TRAZABILIDAD) ===".to_string());
        lines.push(format!("ID de log: {}", self.log_id));
        lines.push(format!("Fecha completa: {} (UTC) · {} {}", self.timestamp, self.date, self.time));
        lines.push(format!("Hora (con segundos): {} UTC", self.time));
        lines.push(format!("Usuario / perfil: {} · perfil: {}", self.user, self.profile));
        lines.push(format!("Sesión: {}", self.session));
        lines.push(format!("Máquina: {} · Sistema: {}", self.machine, self.os));
        lines.push(format!("IDE o editor de código: {} (evidencia: {})", self.ide, self.ide_evidence));
        lines.push(format!(
            "Room de pruebas: {} · modo solicitado: {} · modo activo: {}",
            self.room_id, self.room_mode_requested, self.room_mode_active
        ));
        lines.push(format!("Configuración de la room: {}", self.room_config));
        lines.push(format!("Proyecto evaluado: {}", self.project));
        if let Some(g) = &self.global_dir {
            lines.push(format!("Carpeta global de logs (protegida): {}", g.display()));
        }
        for n in &self.protection_notes {
            lines.push(n.clone());
        }
        lines
    }

    /// Línea de contexto que acompaña a cada prueba para trazabilidad plena.
    pub fn per_test_context(&self, index: usize, total: usize, ts_iso: &str) -> String {
        format!(
            "[Prueba {}/{} · {} · usuario={} · sesión={} · máquina={} · IDE={} · room={} · config_room={}]",
            index,
            total,
            ts_iso,
            self.user,
            self.session,
            self.machine,
            self.ide,
            self.room_id,
            self.room_config
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_y_contexto_basico() {
        assert_eq!(slugify("Lott Campuzano / PC", 40), "lott-campuzano-pc");
        assert_eq!(slugify("***", 10), "desconocido");
        let dir = crate::util::make_temp_dir("behemoth-ctx-").unwrap();
        let room = RoomConfig::defaults(&dir);
        let ctx = LogContext::detect(&dir, &room, "local");
        assert_eq!(ctx.date.len(), 10);
        assert_eq!(ctx.time.len(), 8);
        assert!(!ctx.user.is_empty());
        assert!(!ctx.machine.is_empty());
        assert!(!ctx.ide.is_empty());
        assert_eq!(ctx.room_id, room.name);
        assert!(ctx.room_config.contains("\"mode\":\"auto\""));
        let (d, t) = ctx.compact_parts();
        assert_eq!(d.len(), 8);
        assert_eq!(t.len(), 6);
        let _ = fs::remove_dir_all(&dir);
    }
}
