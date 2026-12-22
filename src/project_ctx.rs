//! Resolución del contexto de proyecto.
//!
//! Behemoth puede activarse fuera de un proyecto, pero solo los comandos que
//! no inician, detienen o continúan el programa de pruebas pueden funcionar
//! fuera de él (el comando de logs, `-history`, tampoco funciona fuera).
//!
//! Se considera "proyecto" a la carpeta o archivo abierto en un IDE o editor
//! de código, además de toda carpeta con algún marcador de proyecto conocido
//! (package.json, Cargo.toml, .git, index.html, etc.).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ProjectContext {
    /// Carpeta raíz sobre la que opera Behemoth.
    pub root: PathBuf,
    /// `true` si la carpeta (o el archivo indicado) se considera proyecto.
    pub is_project: bool,
    /// `true` si se detectó como carpeta/archivo abierto en un IDE o editor.
    pub opened_in_ide: bool,
    /// Explicación legible de por qué se considera (o no) proyecto.
    pub reason: String,
}

fn marker_of(path: &Path) -> Option<String> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let is_marker = matches!(
        name.as_str(),
        "package.json"
            | "Cargo.toml"
            | "go.mod"
            | "pyproject.toml"
            | "setup.py"
            | "requirements.txt"
            | "composer.json"
            | "pom.xml"
            | "build.gradle"
            | "build.gradle.kts"
            | "index.html"
            | "Gemfile"
            | "Makefile"
            | ".git"
            | ".behemoth"
    ) || name.ends_with(".csproj")
        || name.ends_with(".sln");
    if is_marker {
        Some(name)
    } else {
        None
    }
}

/// Busca un marcador de proyecto directamente en la carpeta indicada.
pub fn find_project_marker(dir: &Path) -> Option<String> {
    let entries = fs::read_dir(dir).ok()?;
    let mut names: Vec<(String, String)> = Vec::new();
    for e in entries.flatten() {
        if let Some(m) = marker_of(&e.path()) {
            names.push((m.clone(), m));
        }
    }
    names.sort();
    names.into_iter().next().map(|(_, n)| n)
}

fn home_dirs() -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = Vec::new();
    for key in ["HOME", "USERPROFILE"] {
        if let Some(h) = env::var_os(key) {
            if let Ok(c) = crate::util::canonicalize(PathBuf::from(h)) {
                if !homes.contains(&c) {
                    homes.push(c);
                }
            }
        }
    }
    homes
}

/// Zonas donde nunca se considera proyecto: raíz de disco o sistema de
/// archivos, directorio personal o cualquier carpeta que lo contenga.
pub fn is_forbidden_root(canon: &Path) -> bool {
    if canon.parent().is_none() {
        return true;
    }
    for home in home_dirs() {
        if canon == home || home.starts_with(canon) {
            return true;
        }
    }
    false
}

/// Variables de entorno en las que los IDE/editor/es terminales integradas
/// publican la carpeta abierta.
const IDE_DIR_VARS: [&str; 12] = [
    "BEHEMOTH_PROJECT_DIR",
    "VSCODE_CWD",
    "IDEA_INITIAL_DIRECTORIES",
    "JETBRAINS_PROJECT_DIR",
    "CLION_PROJECT_DIR",
    "PYCHARM_PROJECT_DIR",
    "WEBSTORM_PROJECT_DIR",
    "RIDER_PROJECT_DIR",
    "STUDIO_PROJECT_DIR",
    "ZED_WORKTREE_ROOT",
    "ZED_PROJECT_DIR",
    "OPENCODE_PROJECT_DIR",
];

fn ide_opened_match(canon: &Path) -> Option<(String, String, PathBuf)> {
    for var in IDE_DIR_VARS {
        let Ok(raw) = env::var(var) else { continue };
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }
        for piece in raw.split([';', '\n', '\r']) {
            let piece = piece.trim().trim_matches('"');
            if piece.is_empty() {
                continue;
            }
            let p = PathBuf::from(piece);
            if !p.is_dir() {
                continue;
            }
            let Ok(pc) = crate::util::canonicalize(p) else { continue };
            let is_forbidden = is_forbidden_root(&pc);
            if !is_forbidden && (canon == pc || canon.starts_with(&pc)) {
                return Some((var.to_string(), piece.to_string(), pc));
            }
        }
    }
    // Variable de archivo abierto (algunos editores la publican).
    for var in ["BEHEMOTH_PROJECT_FILE", "OPENCODE_FILE"] {
        if let Ok(raw) = env::var(var) {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            let p = PathBuf::from(raw);
            if p.is_file() {
                if let Some(parent) = crate::util::canonicalize(&p).ok().and_then(|c| c.parent().map(|x| x.to_path_buf())) {
                    if canon == parent {
                        return Some((var.to_string(), raw.to_string(), parent));
                    }
                }
            }
        }
    }
    None
}

/// `true` si la carpeta coincide con (o está dentro de) la carpeta abierta en
/// un IDE/editor según las variables de entorno detectadas.
pub fn ide_opened_project(canon: &Path) -> bool {
    ide_opened_match(canon).is_some()
}

/// Resuelve si `input` (carpeta o archivo) es un proyecto y cuál es su raíz.
pub fn resolve_project_context(input: &Path) -> ProjectContext {
    let raw = crate::util::canonicalize(input).unwrap_or_else(|_| input.to_path_buf());
    if raw.is_file() {
        let parent = raw.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| raw.clone());
        let forbidden = is_forbidden_root(&parent);
        return ProjectContext {
            root: parent,
            is_project: !forbidden,
            opened_in_ide: !forbidden,
            reason: if forbidden {
                "el archivo está en una carpeta protegida (raíz o directorio personal)".to_string()
            } else {
                format!("archivo abierto en el IDE/editor ({})", raw.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
            },
        };
    }
    if !raw.is_dir() {
        return ProjectContext {
            root: raw,
            is_project: false,
            opened_in_ide: false,
            reason: "la ruta no existe o no es una carpeta".to_string(),
        };
    }
    if is_forbidden_root(&raw) {
        return ProjectContext {
            root: raw,
            is_project: false,
            opened_in_ide: false,
            reason: "es la raíz de un disco o el directorio personal (o una carpeta que lo contiene)".to_string(),
        };
    }
    if let Some(m) = find_project_marker(&raw) {
        return ProjectContext {
            root: raw,
            is_project: true,
            opened_in_ide: false,
            reason: format!("marcador de proyecto encontrado: {}", m),
        };
    }
    if let Some((var, value, _opened)) = ide_opened_match(&raw) {
        return ProjectContext {
            root: raw,
            is_project: true,
            opened_in_ide: true,
            reason: format!("carpeta abierta en el IDE/editor ({}={})", var, value),
        };
    }
    ProjectContext {
        root: raw,
        is_project: false,
        opened_in_ide: false,
        reason: "no contiene marcadores de proyecto y no está abierta en un IDE/editor conocido".to_string(),
    }
}

/// Comandos que exigen estar dentro de un proyecto (inician, detienen o
/// continúan el programa de pruebas, o consultan sus logs).
pub const PROJECT_ONLY_COMMANDS: [&str; 5] = ["-start", "-restart", "-stop", "-fix", "-history"];

pub const OUTSIDE_PROJECT_COMMANDS: &str =
    "-help, --version, -program, -explore, -room, -unbox, -alert/-alerts/-approve/-deny/-edit, qa, scan, bench, contrast";

pub fn outside_project_message(command: &str, ctx: &ProjectContext) -> String {
    format!(
        "[FAIL] `behemoth {}` solo puede ejecutarse dentro de un proyecto: se considera proyecto la carpeta o archivo abierto en un IDE o editor de código, o una carpeta con package.json, Cargo.toml, .git, index.html u otro marcador. {} no lo es ({}).\nComandos disponibles fuera de un proyecto: {}.",
        command,
        ctx.root.display(),
        ctx.reason,
        OUTSIDE_PROJECT_COMMANDS
    )
}

/// Verifica que la ruta sea proyecto para los comandos que lo requieren.
pub fn require_project(input: &Path, command: &str) -> Result<PathBuf, String> {
    let ctx = resolve_project_context(input);
    if ctx.is_project {
        Ok(ctx.root)
    } else {
        Err(outside_project_message(command, &ctx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Serializa las pruebas que modifican BEHEMOTH_PROJECT_DIR.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn carpeta_vacia_no_es_proyecto_y_con_marcador_si() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = crate::util::make_temp_dir("behemoth-ctx-empty-").unwrap();
        let _ = env::remove_var("BEHEMOTH_PROJECT_DIR");
        let ctx = resolve_project_context(&dir);
        assert!(!ctx.is_project, "una carpeta vacía no es proyecto: {}", ctx.reason);
        fs::write(dir.join("index.html"), "<h1>x</h1>").unwrap();
        let ctx = resolve_project_context(&dir);
        assert!(ctx.is_project);
        assert!(ctx.reason.contains("index.html"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn carpeta_abierta_en_ide_cuenta_como_proyecto() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = crate::util::make_temp_dir("behemoth-ctx-ide-").unwrap();
        env::set_var("BEHEMOTH_PROJECT_DIR", &dir);
        let ctx = resolve_project_context(&dir);
        assert!(ctx.is_project, "la carpeta abierta en el IDE debe ser proyecto");
        assert!(ctx.opened_in_ide);
        assert!(ctx.reason.contains("BEHEMOTH_PROJECT_DIR"));
        env::remove_var("BEHEMOTH_PROJECT_DIR");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn archivo_abierto_en_ide_cuenta_como_proyecto() {
        let dir = crate::util::make_temp_dir("behemoth-ctx-file-").unwrap();
        let file = dir.join("notas.txt");
        fs::write(&file, "hola").unwrap();
        let ctx = resolve_project_context(&file);
        assert!(ctx.is_project);
        assert_eq!(ctx.root, crate::util::canonicalize(&dir).unwrap());
        assert!(ctx.reason.contains("archivo"));
        let _ = fs::remove_dir_all(&dir);
    }
}
