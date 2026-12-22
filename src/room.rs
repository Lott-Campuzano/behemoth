//! "Room" de Behemoth: entorno de pruebas local y modificable.
//!
//! La configuración vive en `<proyecto>/.behemoth/room.json` y puede editarse
//! de forma granular con `behemoth -room ...`. En modo Docker (por defecto
//! `auto` si el demonio Docker está disponible) Behemoth construye/arranca un
//! contenedor con las herramientas de pruebas ya instaladas y monta el
//! proyecto en `/workspace`; si Docker no está disponible, usa el entorno local.

use crate::json::Json;
use crate::util::{run_command, sha256_hex, tail_chars, CmdOutput, CommandSpec};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct RoomConfig {
    /// auto | docker | local
    pub mode: String,
    pub name: String,
    pub image: String,
    pub base_image: String,
    pub install: Vec<String>,
    pub env: Vec<(String, String)>,
    pub ports: Vec<(u16, u16)>,
    pub base_url: Option<String>,
    pub server_port: Option<u16>,
    pub keep_alive: bool,
    pub workdir: String,
    pub mounts: Vec<String>,
    pub docker_args: Vec<String>,
}

pub fn room_dir(target: &Path) -> PathBuf {
    target.join(".behemoth").join("room")
}

pub fn room_config_path(target: &Path) -> PathBuf {
    target.join(".behemoth").join("room.json")
}

pub fn default_name(target: &Path) -> String {
    let canon = crate::util::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    let hash = sha256_hex(canon.to_string_lossy().as_bytes());
    let base = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "proyecto".to_string());
    let mut slug = String::new();
    for c in base.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_matches('-').chars().take(24).collect();
    let slug = slug.trim_end_matches('-').to_string();
    let slug = if slug.is_empty() { "proyecto".to_string() } else { slug };
    format!("behemoth-room-{}-{}", slug, &hash[..8])
}

impl RoomConfig {
    pub fn defaults(target: &Path) -> RoomConfig {
        RoomConfig {
            mode: "auto".to_string(),
            name: default_name(target),
            image: "behemoth-room:local".to_string(),
            // Imagen completa: ya incluye git, curl, python3, make, g++ y las
            // herramientas de compilación. Añade paquetes con `-room add-package`
            // (por ejemplo `ffmpeg`) para ampliar la room.
            base_image: "node:22-bookworm".to_string(),
            install: Vec::new(),
            env: Vec::new(),
            ports: Vec::new(),
            base_url: None,
            server_port: None,
            keep_alive: false,
            workdir: "/workspace".to_string(),
            mounts: Vec::new(),
            docker_args: Vec::new(),
        }
    }

    pub fn to_json(&self) -> Json {
        let env_pairs: Vec<(String, Json)> = self.env.iter().map(|(k, v)| (k.clone(), Json::s(v.clone()))).collect();
        Json::obj(vec![
            ("mode", Json::s(self.mode.clone())),
            ("name", Json::s(self.name.clone())),
            ("image", Json::s(self.image.clone())),
            ("baseImage", Json::s(self.base_image.clone())),
            ("install", Json::str_arr(&self.install)),
            ("env", Json::Obj(env_pairs)),
            (
                "ports",
                Json::Arr(
                    self.ports
                        .iter()
                        .map(|(h, c)| {
                            Json::obj(vec![
                                ("host", Json::Int(*h as i64)),
                                ("container", Json::Int(*c as i64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("baseUrl", Json::opt_s(self.base_url.clone())),
            (
                "serverPort",
                match self.server_port {
                    Some(p) => Json::Int(p as i64),
                    None => Json::Null,
                },
            ),
            ("keepAlive", Json::Bool(self.keep_alive)),
            ("workdir", Json::s(self.workdir.clone())),
            ("mounts", Json::str_arr(&self.mounts)),
            ("dockerArgs", Json::str_arr(&self.docker_args)),
        ])
    }

    pub fn from_json(value: &Json, target: &Path) -> RoomConfig {
        let mut cfg = RoomConfig::defaults(target);
        if let Some(s) = value.get("mode").and_then(Json::as_str) {
            if matches!(s, "auto" | "docker" | "local") {
                cfg.mode = s.to_string();
            }
        }
        if let Some(s) = value.get("name").and_then(Json::as_str) {
            if is_valid_name(s) {
                cfg.name = s.to_string();
            }
        }
        if let Some(s) = value.get("image").and_then(Json::as_str) {
            if is_valid_image(s) {
                cfg.image = s.to_string();
            }
        }
        if let Some(s) = value.get("baseImage").and_then(Json::as_str) {
            if is_valid_image(s) {
                cfg.base_image = s.to_string();
            }
        }
        if let Some(arr) = value.get("install").and_then(Json::as_array) {
            cfg.install = arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect();
        }
        if let Some(obj) = value.get("env").and_then(Json::as_object) {
            cfg.env = obj
                .iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect();
        }
        if let Some(arr) = value.get("ports").and_then(Json::as_array) {
            cfg.ports = arr
                .iter()
                .filter_map(|p| {
                    let host = p.get("host").and_then(Json::as_i64)?;
                    let cont = p.get("container").and_then(Json::as_i64)?;
                    if (1..=65535).contains(&host) && (1..=65535).contains(&cont) {
                        Some((host as u16, cont as u16))
                    } else {
                        None
                    }
                })
                .collect();
        }
        cfg.base_url = value
            .get("baseUrl")
            .and_then(Json::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        cfg.server_port = value
            .get("serverPort")
            .and_then(Json::as_i64)
            .filter(|p| (1..=65535).contains(p))
            .map(|p| p as u16);
        if let Some(b) = value.get("keepAlive").and_then(Json::as_bool) {
            cfg.keep_alive = b;
        }
        if let Some(s) = value.get("workdir").and_then(Json::as_str) {
            if s.starts_with('/') {
                cfg.workdir = s.to_string();
            }
        }
        if let Some(arr) = value.get("mounts").and_then(Json::as_array) {
            cfg.mounts = arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect();
        }
        if let Some(arr) = value.get("dockerArgs").and_then(Json::as_array) {
            cfg.docker_args = arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect();
        }
        cfg
    }

    pub fn save(&self, target: &Path) -> Result<(), String> {
        let path = room_config_path(target);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("no se pudo crear {}: {}", parent.display(), e))?;
        }
        fs::write(&path, format!("{}\n", self.to_json().to_string_pretty()))
            .map_err(|e| format!("no se pudo guardar {}: {}", path.display(), e))
    }

    pub fn env_map(&self) -> Vec<(String, String)> {
        self.env.clone()
    }
}

pub fn load(target: &Path) -> RoomConfig {
    let path = room_config_path(target);
    let Ok(text) = fs::read_to_string(&path) else { return RoomConfig::defaults(target) };
    match Json::parse(&text) {
        Ok(v) => RoomConfig::from_json(&v, target),
        Err(_) => RoomConfig::defaults(target),
    }
}

pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().next().map(|c| c.is_ascii_alphanumeric()).unwrap_or(false)
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

pub fn is_valid_image(image: &str) -> bool {
    !image.is_empty()
        && image.len() <= 200
        && !image.contains(char::is_whitespace)
        && image
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '/' | ':' | '@'))
}

pub fn is_valid_package(pkg: &str) -> bool {
    !pkg.is_empty()
        && pkg.len() <= 80
        && pkg.chars().next().map(|c| c.is_ascii_alphanumeric()).unwrap_or(false)
        && pkg.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'))
}

pub fn is_valid_env_key(key: &str) -> bool {
    !key.is_empty()
        && key.chars().next().map(|c| c.is_ascii_alphabetic() || c == '_').unwrap_or(false)
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

// ---------------------------------------------------------------------------
// Docker CLI
// ---------------------------------------------------------------------------

fn docker(args: &[String], cwd: &Path, timeout: Duration) -> CmdOutput {
    run_command(&CommandSpec::new("docker", args, cwd).timeout(timeout))
}

pub fn docker_available() -> bool {
    if crate::util::resolve_program("docker").is_none() {
        return false;
    }
    let args = vec!["info".to_string(), "--format".to_string(), "{{.ServerVersion}}".to_string()];
    let cwd = std::env::temp_dir();
    docker(&args, &cwd, Duration::from_secs(8)).ok
}

fn ensure_image(target: &Path, cfg: &RoomConfig, notes: &mut Vec<String>) -> Result<(), String> {
    let inspect_args = vec!["image".to_string(), "inspect".to_string(), cfg.image.clone()];
    let existing = docker(&inspect_args, target, Duration::from_secs(15));
    if existing.ok {
        return Ok(());
    }
    if !is_valid_image(&cfg.image) || !is_valid_image(&cfg.base_image) {
        return Err("nombre de imagen inválido en la configuración de la room".to_string());
    }
    for pkg in &cfg.install {
        if !is_valid_package(pkg) {
            return Err(format!("paquete inválido para la imagen de la room: '{}'", pkg));
        }
    }
    let ctx = room_dir(target).join("docker");
    fs::create_dir_all(&ctx).map_err(|e| format!("no se pudo crear {}: {}", ctx.display(), e))?;
    let packages = cfg.install.join(" ");
    let install_block = if packages.trim().is_empty() {
        String::new()
    } else {
        format!(
            "RUN apt-get update \\\n && apt-get install -y --no-install-recommends {pkgs} \\\n && rm -rf /var/lib/apt/lists/*\n",
            pkgs = packages
        )
    };
    let dockerfile = format!(
        "# Generado por Behemoth para la room de pruebas. Editable con `behemoth -room`.\nFROM {base}\nENV DEBIAN_FRONTEND=noninteractive\n{install_block}WORKDIR {workdir}\nLABEL behemoth.room=\"true\"\nCMD [\"sleep\", \"infinity\"]\n",
        base = cfg.base_image,
        install_block = install_block,
        workdir = cfg.workdir,
    );
    let dockerfile_path = ctx.join("Dockerfile");
    fs::write(&dockerfile_path, dockerfile).map_err(|e| format!("no se pudo escribir {}: {}", dockerfile_path.display(), e))?;
    notes.push(format!(
        "Imagen '{}' no encontrada; construyendo desde '{}' (puede tardar la primera vez)...",
        cfg.image, cfg.base_image
    ));
    let args = vec![
        "build".to_string(),
        "-t".to_string(),
        cfg.image.clone(),
        "-f".to_string(),
        dockerfile_path.to_string_lossy().to_string(),
        ctx.to_string_lossy().to_string(),
    ];
    let build_timeout: u64 = std::env::var("BEHEMOTH_DOCKER_BUILD_TIMEOUT")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|v: &u64| *v >= 30)
        .unwrap_or(1800);
    let out = docker(&args, target, Duration::from_secs(build_timeout));
    if !out.ok {
        return Err(format!(
            "no se pudo construir la imagen Docker '{}': {}\n{}",
            cfg.image,
            out.failure_reason(),
            tail_chars(out.output_tail().trim(), 1500)
        ));
    }
    Ok(())
}

/// Asegura que la imagen de la room exista (la construye si falta) y devuelve
/// las notas del proceso. Lo usa `behemoth -unbox` para preparar la room por
/// defecto sin necesidad de arrancar todavía un contenedor.
pub fn ensure_room_image(target: &Path, cfg: &RoomConfig) -> Result<Vec<String>, String> {
    if !docker_available() {
        return Err("el demonio Docker no responde o el CLI `docker` no está en PATH".to_string());
    }
    let mut notes = Vec::new();
    ensure_image(target, cfg, &mut notes)?;
    Ok(notes)
}

fn container_status(target: &Path, name: &str) -> Option<String> {
    let args = vec![
        "inspect".to_string(),
        "--format".to_string(),
        "{{.State.Status}}".to_string(),
        name.to_string(),
    ];
    let out = docker(&args, target, Duration::from_secs(10));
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

fn run_container(target: &Path, cfg: &RoomConfig) -> Result<String, String> {
    if !is_valid_name(&cfg.name) {
        return Err(format!("nombre de contenedor inválido: '{}'", cfg.name));
    }
    let canon = crate::util::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    let target_hash = sha256_hex(canon.to_string_lossy().as_bytes());
    let mut args: Vec<String> = vec![
        "run".to_string(),
        "-d".to_string(),
        "--name".to_string(),
        cfg.name.clone(),
        "--label".to_string(),
        "behemoth.room=true".to_string(),
        "--label".to_string(),
        format!("behemoth.target={}", target_hash),
        // Permite que el contenedor alcance el servidor de pruebas del host
        // como `host.docker.internal` (Docker Desktop y Docker Engine en Linux).
        "--add-host".to_string(),
        "host.docker.internal:host-gateway".to_string(),
        "-v".to_string(),
        format!("{}:{}", canon.to_string_lossy(), cfg.workdir),
        "-w".to_string(),
        cfg.workdir.clone(),
    ];
    for (k, v) in &cfg.env {
        if !is_valid_env_key(k) {
            return Err(format!("variable de entorno inválida en la room: '{}'", k));
        }
        args.push("-e".to_string());
        args.push(format!("{}={}", k, v));
    }
    for (host, cont) in &cfg.ports {
        args.push("-p".to_string());
        args.push(format!("127.0.0.1:{}:{}", host, cont));
    }
    for mount in &cfg.mounts {
        if !mount.contains(':') {
            return Err(format!("montaje inválido '{}': usa origen:destino[:ro]", mount));
        }
        args.push("-v".to_string());
        args.push(mount.clone());
    }
    for extra in &cfg.docker_args {
        args.push(extra.clone());
    }
    args.push(cfg.image.clone());
    args.push("sleep".to_string());
    args.push("infinity".to_string());
    let out = docker(&args, target, Duration::from_secs(120));
    if !out.ok {
        return Err(format!(
            "docker run falló ({}): {}",
            out.failure_reason(),
            tail_chars(out.output_tail().trim(), 1500)
        ));
    }
    let id = out.stdout.trim().lines().next().unwrap_or("").trim().to_string();
    Ok(if id.len() > 12 { id[..12].to_string() } else { id })
}

#[derive(Clone, Debug)]
pub struct RoomRuntime {
    pub requested_mode: String,
    pub active_mode: String,
    pub config: RoomConfig,
    pub name: String,
    pub container_id: Option<String>,
    pub status: String,
    pub notes: Vec<String>,
}

/// Arranca (o reutiliza) la room de pruebas.
/// - `local`: no usa Docker.
/// - `docker`: exige Docker y devuelve error si no está disponible o falla.
/// - `auto`: intenta Docker y, si falla, continúa en modo local con una nota.
pub fn start_room(target: &Path, cfg: &RoomConfig) -> Result<RoomRuntime, String> {
    let name = cfg.name.clone();
    let name_fallback = name.clone();
    let mut notes: Vec<String> = Vec::new();
    if cfg.mode == "local" {
        return Ok(RoomRuntime {
            requested_mode: cfg.mode.clone(),
            active_mode: "local".to_string(),
            config: cfg.clone(),
            name: name_fallback.clone(),
            container_id: None,
            status: "local".to_string(),
            notes,
        });
    }
    let fallback = |reason: String, notes: Vec<String>| -> Result<RoomRuntime, String> {
        if cfg.mode == "docker" {
            Err(reason)
        } else {
            let mut n = notes;
            n.push(format!("Docker no disponible o con error ({}); se usará el entorno local.", reason));
            Ok(RoomRuntime {
                requested_mode: cfg.mode.clone(),
                active_mode: "local".to_string(),
                config: cfg.clone(),
                name: name_fallback.clone(),
                container_id: None,
                status: "local".to_string(),
                notes: n,
            })
        }
    };
    if !docker_available() {
        return fallback("el demonio Docker no responde o el CLI `docker` no está en PATH".to_string(), notes);
    }
    if let Err(e) = ensure_image(target, cfg, &mut notes) {
        return fallback(e, notes);
    }
    let id = match container_status(target, &cfg.name) {
        Some(status) if status == "running" => {
            notes.push(format!("Contenedor '{}' ya estaba en ejecución; se reutiliza.", cfg.name));
            let inspect = docker(
                &["inspect".to_string(), "--format".to_string(), "{{.Id}}".to_string(), cfg.name.clone()],
                target,
                Duration::from_secs(10),
            );
            let full = inspect.stdout.trim().to_string();
            Some(if full.len() > 12 { full[..12].to_string() } else { full })
        }
        Some(status) => {
            let args = vec!["start".to_string(), cfg.name.clone()];
            let out = docker(&args, target, Duration::from_secs(60));
            if !out.ok {
                return fallback(
                    format!("no se pudo iniciar el contenedor '{}' (estado {}): {}", cfg.name, status, out.output_tail()),
                    notes,
                );
            }
            notes.push(format!("Contenedor '{}' existente iniciado (estado previo: {}).", cfg.name, status));
            Some(String::new())
        }
        None => match run_container(target, cfg) {
            Ok(id) => {
                notes.push(format!("Contenedor '{}' creado y en ejecución ({}).", cfg.name, id));
                Some(id)
            }
            Err(e) => return fallback(e, notes),
        },
    };
    let container_id = id.filter(|s| !s.is_empty());
    Ok(RoomRuntime {
        requested_mode: cfg.mode.clone(),
        active_mode: "docker".to_string(),
        config: cfg.clone(),
        name,
        container_id,
        status: "running".to_string(),
        notes,
    })
}

/// Detiene la room. En modo local no hace nada. Nunca falla por un contenedor ausente.
pub fn stop_room(target: &Path, cfg: &RoomConfig, remove: bool) -> Vec<String> {
    let mut notes = Vec::new();
    if cfg.mode == "local" {
        return notes;
    }
    if !docker_available() {
        return notes;
    }
    if container_status(target, &cfg.name).is_none() {
        return notes;
    }
    let args = if remove {
        vec!["rm".to_string(), "-f".to_string(), cfg.name.clone()]
    } else {
        vec!["stop".to_string(), "-t".to_string(), "5".to_string(), cfg.name.clone()]
    };
    let out = docker(&args, target, Duration::from_secs(30));
    if out.ok {
        notes.push(if remove {
            format!("Contenedor '{}' eliminado.", cfg.name)
        } else {
            format!("Contenedor '{}' detenido.", cfg.name)
        });
    } else {
        notes.push(format!(
            "No se pudo {} el contenedor '{}': {}",
            if remove { "eliminar" } else { "detener" },
            cfg.name,
            out.failure_reason()
        ));
    }
    notes
}

/// Recrea la room con la configuración actual (elimina el contenedor previo y lo vuelve a crear).
pub fn apply_room(target: &Path, cfg: &RoomConfig) -> Result<RoomRuntime, String> {
    if cfg.mode == "local" {
        let mut rt = start_room(target, cfg)?;
        rt.notes.push("Modo local: no hay contenedor Docker que recrear.".to_string());
        return Ok(rt);
    }
    if docker_available() && container_status(target, &cfg.name).is_some() {
        let _ = stop_room(target, cfg, true);
    } else if docker_available() {
        // Si cambió el nombre, elimina también el contenedor por defecto anterior.
        let old_name = default_name(target);
        if old_name != cfg.name && container_status(target, &old_name).is_some() {
            let old_cfg = RoomConfig {
                name: old_name,
                ..cfg.clone()
            };
            let _ = stop_room(target, &old_cfg, true);
        }
    }
    start_room(target, cfg)
}

pub fn room_container_id(target: &Path, cfg: &RoomConfig) -> Option<String> {
    let args = vec![
        "inspect".to_string(),
        "--format".to_string(),
        "{{.Id}}".to_string(),
        cfg.name.clone(),
    ];
    let out = docker(&args, target, Duration::from_secs(8));
    if !out.ok {
        return None;
    }
    let full = out.stdout.trim().to_string();
    if full.is_empty() {
        None
    } else {
        Some(if full.len() > 12 { full[..12].to_string() } else { full })
    }
}

pub fn dockerfile_preview(cfg: &RoomConfig) -> String {
    let packages = cfg.install.join(" ");
    let install_block = if packages.trim().is_empty() {
        String::new()
    } else {
        format!(
            "RUN apt-get update && apt-get install -y --no-install-recommends {}\n",
            packages
        )
    };
    format!(
        "FROM {}\nENV DEBIAN_FRONTEND=noninteractive\n{}WORKDIR {}\nLABEL behemoth.room=\"true\"\nCMD [\"sleep\", \"infinity\"]",
        cfg.base_image, install_block, cfg.workdir
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_room_roundtrip_y_validaciones() {
        let dir = crate::util::make_temp_dir("behemoth-room-").unwrap();
        let mut cfg = RoomConfig::defaults(&dir);
        assert!(cfg.name.starts_with("behemoth-room-"));
        assert_eq!(cfg.mode, "auto");
        cfg.mode = "local".to_string();
        cfg.env.push(("NODE_ENV".to_string(), "test".to_string()));
        cfg.ports.push((3000, 3000));
        cfg.base_url = Some("http://127.0.0.1:3000".to_string());
        cfg.server_port = Some(3100);
        cfg.keep_alive = true;
        cfg.save(&dir).unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.mode, "local");
        assert_eq!(loaded.env, vec![("NODE_ENV".to_string(), "test".to_string())]);
        assert_eq!(loaded.ports, vec![(3000, 3000)]);
        assert_eq!(loaded.base_url.as_deref(), Some("http://127.0.0.1:3000"));
        assert_eq!(loaded.server_port, Some(3100));
        assert!(loaded.keep_alive);
        assert!(is_valid_name("behemoth-room-abc-123"));
        assert!(!is_valid_name("nombre con espacios"));
        assert!(is_valid_image("node:22-bookworm-slim"));
        assert!(!is_valid_image("node;rm -rf /"));
        assert!(is_valid_package("build-essential"));
        assert!(!is_valid_package("paquete con espacios"));
        assert!(is_valid_env_key("ELEVENLABS_API_KEY"));
        assert!(!is_valid_env_key("MAL-KEY"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn modo_local_no_toca_docker() {
        let dir = crate::util::make_temp_dir("behemoth-room-local-").unwrap();
        let mut cfg = RoomConfig::defaults(&dir);
        cfg.mode = "local".to_string();
        let rt = start_room(&dir, &cfg).unwrap();
        assert_eq!(rt.active_mode, "local");
        assert!(rt.container_id.is_none());
        assert!(stop_room(&dir, &cfg, false).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
