//! `behemoth -unbox`: instalación y revisión del entorno de Behemoth.
//!
//! - `behemoth -unbox -nd` (No Docker): instala Docker y todo lo necesario,
//!   crea la room por defecto, descarga/construye su imagen y deja
//!   instrucciones claras de cómo proceder cuando haga falta intervención
//!   manual (reiniciar sesión, abrir Docker Desktop, permisos de administrador).
//! - `behemoth -unbox -hd` (Have Docker): da por hecho que Docker ya existe,
//!   descarga la imagen base, construye la imagen de la room por defecto y
//!   verifica que el contenedor puede crearse y arrancarse.
//! - `behemoth -unbox --status`: muestra el último estado guardado, que se
//!   puede revisar en cualquier momento. El estado y el registro completo se
//!   guardan en `~/.behemoth/unbox.json` y `~/.behemoth/unbox.log`.

use crate::json::Json;
use crate::room::{self, RoomConfig};
use crate::util::{green, red, resolve_program, run_command, CommandSpec, yellow};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn unbox_home() -> PathBuf {
    if let Ok(p) = env::var("BEHEMOTH_HOME") {
        let p = p.trim().to_string();
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let home = env::var("USERPROFILE")
        .or_else(|_| env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".behemoth")
}

pub fn unbox_state_path() -> PathBuf {
    unbox_home().join("unbox.json")
}

pub fn unbox_log_path() -> PathBuf {
    unbox_home().join("unbox.log")
}

#[derive(Clone, Debug)]
struct Step {
    id: String,
    title: String,
    /// ok | aviso | pendiente | error | omitido
    status: String,
    detail: String,
    instructions: Vec<String>,
}

impl Step {
    fn new(id: &str, title: &str) -> Step {
        Step {
            id: id.to_string(),
            title: title.to_string(),
            status: "pendiente".to_string(),
            detail: String::new(),
            instructions: Vec::new(),
        }
    }

    fn ok(mut self, detail: impl Into<String>) -> Step {
        self.status = "ok".to_string();
        self.detail = detail.into();
        self
    }

    fn aviso(mut self, detail: impl Into<String>) -> Step {
        self.status = "aviso".to_string();
        self.detail = detail.into();
        self
    }

    fn pending(mut self, detail: impl Into<String>, instructions: &[&str]) -> Step {
        self.status = "pendiente".to_string();
        self.detail = detail.into();
        self.instructions = instructions.iter().map(|s| s.to_string()).collect();
        self
    }

    fn error(mut self, detail: impl Into<String>, instructions: &[&str]) -> Step {
        self.status = "error".to_string();
        self.detail = detail.into();
        self.instructions = instructions.iter().map(|s| s.to_string()).collect();
        self
    }

    fn skipped(mut self, detail: impl Into<String>) -> Step {
        self.status = "omitido".to_string();
        self.detail = detail.into();
        self
    }

    fn to_json(&self) -> Json {
        Json::obj(vec![
            ("id", Json::s(self.id.clone())),
            ("title", Json::s(self.title.clone())),
            ("status", Json::s(self.status.clone())),
            ("detail", Json::s(self.detail.clone())),
            ("instructions", Json::str_arr(&self.instructions)),
        ])
    }

    fn status_label(&self) -> &'static str {
        match self.status.as_str() {
            "ok" => "[OK]",
            "aviso" => "[AVISO]",
            "omitido" => "[OMITIDO]",
            "error" => "[ERROR]",
            _ => "[PENDIENTE]",
        }
    }
}

pub struct UnboxReport {
    pub mode: String,
    pub timestamp: String,
    pub finished_at: String,
    pub ready: bool,
    pub platform: String,
    pub steps: Vec<Step>,
    pub next_steps: Vec<String>,
    pub dry_run: bool,
}

impl UnboxReport {
    fn to_json(&self) -> Json {
        Json::obj(vec![
            ("mode", Json::s(self.mode.clone())),
            ("timestamp", Json::s(self.timestamp.clone())),
            ("finishedAt", Json::s(self.finished_at.clone())),
            ("ready", Json::Bool(self.ready)),
            ("platform", Json::s(self.platform.clone())),
            ("dryRun", Json::Bool(self.dry_run)),
            ("steps", Json::Arr(self.steps.iter().map(Step::to_json).collect())),
            ("nextSteps", Json::str_arr(&self.next_steps)),
        ])
    }

    fn from_json(v: &Json) -> Option<UnboxReport> {
        let steps = v
            .get("steps")
            .and_then(Json::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|s| Step {
                        id: s.get("id").and_then(Json::as_str).unwrap_or("").to_string(),
                        title: s.get("title").and_then(Json::as_str).unwrap_or("").to_string(),
                        status: s.get("status").and_then(Json::as_str).unwrap_or("pendiente").to_string(),
                        detail: s.get("detail").and_then(Json::as_str).unwrap_or("").to_string(),
                        instructions: s
                            .get("instructions")
                            .and_then(Json::as_array)
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(|t| t.to_string())).collect())
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(UnboxReport {
            mode: v.get("mode").and_then(Json::as_str).unwrap_or("").to_string(),
            timestamp: v.get("timestamp").and_then(Json::as_str).unwrap_or("").to_string(),
            finished_at: v.get("finishedAt").and_then(Json::as_str).unwrap_or("").to_string(),
            ready: v.get("ready").and_then(Json::as_bool).unwrap_or(false),
            platform: v.get("platform").and_then(Json::as_str).unwrap_or("").to_string(),
            steps,
            next_steps: v
                .get("nextSteps")
                .and_then(Json::as_array)
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|t| t.to_string())).collect())
                .unwrap_or_default(),
            dry_run: v.get("dryRun").and_then(Json::as_bool).unwrap_or(false),
        })
    }

    fn to_log_text(&self) -> String {
        let mut out = String::new();
        out.push_str("=== BEHEMOTH -unbox · REGISTRO DE INSTALACIÓN / REVISIÓN ===\n");
        out.push_str(&format!("Modo: {} · Fecha: {} · Plataforma: {}\n", self.mode, self.timestamp, self.platform));
        for (i, s) in self.steps.iter().enumerate() {
            out.push_str(&format!("{}. {} {} — {}\n", i + 1, s.status_label(), s.title, s.detail));
            for ins in &s.instructions {
                out.push_str(&format!("   -> {}\n", ins));
            }
        }
        out.push_str(&format!("Listo para usar: {}\n", if self.ready { "sí" } else { "no (faltan pasos)" }));
        if !self.next_steps.is_empty() {
            out.push_str("Cómo proceder:\n");
            for n in &self.next_steps {
                out.push_str(&format!("  - {}\n", n));
            }
        }
        out
    }

    fn save(&self) {
        let dir = unbox_home();
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(unbox_state_path(), format!("{}\n", self.to_json().to_string_pretty()));
        let _ = fs::write(unbox_log_path(), self.to_log_text());
    }
}

pub fn load_last_report() -> Option<UnboxReport> {
    let text = fs::read_to_string(unbox_state_path()).ok()?;
    let v = Json::parse(&text).ok()?;
    UnboxReport::from_json(&v)
}

fn platform_label() -> String {
    format!("{} {}", env::consts::OS, env::consts::ARCH)
}

fn run(program: &str, args: &[String], timeout_secs: u64) -> crate::util::CmdOutput {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    run_command(&CommandSpec::new(program, args, &cwd).timeout(Duration::from_secs(timeout_secs)))
}

fn docker_cli_version() -> Option<String> {
    if resolve_program("docker").is_none() {
        return None;
    }
    let out = run("docker", &["--version".to_string()], 15);
    if out.ok {
        let v = out.stdout.trim().to_string();
        Some(if v.is_empty() { "docker".to_string() } else { v })
    } else {
        Some("docker (versión desconocida)".to_string())
    }
}

fn docker_daemon_version() -> Option<String> {
    let args = vec!["info".to_string(), "--format".to_string(), "{{.ServerVersion}}".to_string()];
    let out = run("docker", &args, 12);
    if out.ok {
        let v = out.stdout.trim().to_string();
        return Some(if v.is_empty() { "desconocida".to_string() } else { v });
    }
    None
}

fn is_root_unix() -> bool {
    #[cfg(unix)]
    {
        run("id", &["-u".to_string()], 5).stdout.trim() == "0"
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn sudo_non_interactive() -> bool {
    #[cfg(unix)]
    {
        run("sudo", &["-n".to_string(), "true".to_string()], 8).ok
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn daemon_pending_step(reason: &str) -> Step {
    let base = Step::new("docker-daemon", "Demonio de Docker en ejecución");
    if cfg!(windows) {
        base.pending(
            format!("El CLI de Docker existe pero el demonio no responde ({}).", reason),
            &[
                "Abre Docker Desktop desde el menú Inicio y espera a que el motor aparezca en ejecución (estado verde).",
                "Si Docker Desktop pide instalar o actualizar WSL 2, acepta y reinicia Windows cuando lo solicite.",
                "Vuelve a ejecutar: behemoth -unbox -hd",
                "Revisa el estado cuando quieras con: behemoth -unbox --status",
            ],
        )
    } else if cfg!(target_os = "macos") {
        base.pending(
            format!("El CLI de Docker existe pero el demonio no responde ({}).", reason),
            &[
                "Abre Docker.app desde Aplicaciones y espera a que el motor esté en ejecución.",
                "Autoriza el servicio si macOS lo pide; si no tienes Docker instalado: brew install --cask docker",
                "Vuelve a ejecutar: behemoth -unbox -hd",
                "Revisa el estado cuando quieras con: behemoth -unbox --status",
            ],
        )
    } else {
        base.pending(
            format!("El CLI de Docker existe pero el demonio no responde ({}).", reason),
            &[
                "Inicia el servicio: sudo systemctl enable --now docker",
                "Si tu usuario no es root, añádete al grupo docker: sudo usermod -aG docker $USER y vuelve a iniciar sesión.",
                "Vuelve a ejecutar: behemoth -unbox -hd",
                "Revisa el estado cuando quieras con: behemoth -unbox --status",
            ],
        )
    }
}

/// Paso 1-2: comprobar o instalar Docker y su demonio.
fn step_docker(report_mode_nd: bool, dry_run: bool, log: &mut Vec<String>) -> (Step, Step) {
    let cli_step;
    let daemon_step;
    let cli = docker_cli_version();
    if let Some(v) = cli {
        log.push(format!("Docker CLI detectado: {}", v));
        cli_step = Step::new("docker-cli", "Docker instalado").ok(format!("{} (ya estaba instalado; no se reinstaló)", v));
    } else if !report_mode_nd {
        log.push("Docker CLI no encontrado en PATH (modo -hd).".to_string());
        cli_step = Step::new("docker-cli", "Docker instalado").pending(
            "No se encontró el comando `docker` en PATH.",
            &[
                "Instálalo con: behemoth -unbox -nd (instala Docker automáticamente) o instala Docker Desktop / Docker Engine a mano.",
                "Después ejecuta: behemoth -unbox -hd",
            ],
        );
        daemon_step = Step::new("docker-daemon", "Demonio de Docker en ejecución")
            .skipped("Se omite hasta que el CLI de Docker esté instalado.");
        return (cli_step, daemon_step);
    } else if dry_run {
        cli_step = Step::new("docker-cli", "Docker instalado")
            .pending("Se instalaría Docker con el método indicado para esta plataforma (simulación --dry-run).", &[]);
        daemon_step = Step::new("docker-daemon", "Demonio de Docker en ejecución")
            .pending("Se iniciaría el demonio después de instalar Docker (simulación --dry-run).", &[]);
        return (cli_step, daemon_step);
    } else {
        log.push("Docker no encontrado; instalando Docker...".to_string());
        #[cfg(windows)]
        {
            if resolve_program("winget").is_some() {
                let args: Vec<String> = vec![
                    "install".to_string(),
                    "--id".to_string(),
                    "Docker.DockerDesktop".to_string(),
                    "-e".to_string(),
                    "--accept-source-agreements".to_string(),
                    "--accept-package-agreements".to_string(),
                    "--silent".to_string(),
                ];
                let out = run("winget", &args, 2400);
                if out.ok {
                    cli_step = Step::new("docker-cli", "Docker instalado").ok(
                        "Docker Desktop instalado con winget. Puede requerir reiniciar Windows o abrir Docker Desktop una vez.",
                    );
                } else {
                    cli_step = Step::new("docker-cli", "Docker instalado").pending(
                        format!("winget no pudo completar la instalación ({}).", out.failure_reason()),
                        &[
                            "Instala Docker Desktop manualmente desde https://www.docker.com/products/docker-desktop/",
                            "Activa WSL 2 si el instalador lo solicita y reinicia Windows.",
                            "Abre Docker Desktop, espera a que el motor esté en ejecución y ejecuta: behemoth -unbox -hd",
                        ],
                    );
                }
            } else {
                cli_step = Step::new("docker-cli", "Docker instalado").pending(
                    "No se encontró winget para instalar Docker automáticamente.",
                    &[
                        "Instala Docker Desktop desde https://www.docker.com/products/docker-desktop/",
                        "Activa WSL 2 si el instalador lo solicita y reinicia Windows.",
                        "Abre Docker Desktop, espera a que el motor esté en ejecución y ejecuta: behemoth -unbox -hd",
                    ],
                );
            }
        }
        #[cfg(target_os = "macos")]
        {
            if resolve_program("brew").is_some() {
                let args: Vec<String> = vec!["install".to_string(), "--cask".to_string(), "docker".to_string()];
                let out = run("brew", &args, 3600);
                if out.ok {
                    cli_step = Step::new("docker-cli", "Docker instalado").ok("Docker Desktop instalado con Homebrew.");
                } else {
                    cli_step = Step::new("docker-cli", "Docker instalado").pending(
                        format!("Homebrew no pudo instalar Docker ({}).", out.failure_reason()),
                        &[
                            "Instala Docker Desktop manualmente desde https://www.docker.com/products/docker-desktop/",
                            "Abre Docker.app y espera a que el motor esté en ejecución.",
                            "Ejecuta: behemoth -unbox -hd",
                        ],
                    );
                }
            } else {
                cli_step = Step::new("docker-cli", "Docker instalado").pending(
                    "No se encontró Homebrew para instalar Docker automáticamente.",
                    &[
                        "Instala Docker Desktop para Mac desde https://www.docker.com/products/docker-desktop/",
                        "Abre Docker.app y espera a que el motor esté en ejecución.",
                        "Ejecuta: behemoth -unbox -hd",
                    ],
                );
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let script = "curl -fsSL https://get.docker.com | sh";
            let has_curl = resolve_program("curl").is_some();
            if !has_curl {
                cli_step = Step::new("docker-cli", "Docker instalado").pending(
                    "No se encontró `curl` para descargar el instalador oficial de Docker.",
                    &[
                        "Instala curl con el gestor de paquetes de tu distribución (apt install curl, dnf install curl o pacman -S curl).",
                        "Ejecuta: curl -fsSL https://get.docker.com | sh",
                        "Si tu usuario no es root: sudo usermod -aG docker $USER y vuelve a iniciar sesión.",
                        "Ejecuta: behemoth -unbox -hd",
                    ],
                );
            } else if is_root_unix() {
                let args: Vec<String> = vec!["-c".to_string(), script.to_string()];
                let out = run("sh", &args, 2400);
                if out.ok {
                    cli_step = Step::new("docker-cli", "Docker instalado").ok("Docker Engine instalado con el script oficial (get.docker.com).");
                } else {
                    cli_step = Step::new("docker-cli", "Docker instalado").pending(
                        format!("El instalador oficial falló ({}).", out.failure_reason()),
                        &[
                            "Revisa la salida anterior o instala Docker con el gestor de paquetes de tu distribución (docker.io / docker-ce).",
                            "Ejecuta: behemoth -unbox -nd para volver a intentarlo.",
                        ],
                    );
                }
            } else if sudo_non_interactive() {
                let args: Vec<String> = vec!["-n".to_string(), "sh".to_string(), "-c".to_string(), script.to_string()];
                let out = run("sudo", &args, 2400);
                if out.ok {
                    cli_step = Step::new("docker-cli", "Docker instalado").ok("Docker Engine instalado con sudo y el script oficial (get.docker.com).");
                } else {
                    cli_step = Step::new("docker-cli", "Docker instalado").pending(
                        format!("La instalación con sudo falló ({}).", out.failure_reason()),
                        &[
                            "Ejecuta manualmente en una terminal: curl -fsSL https://get.docker.com | sudo sh",
                            "Añade tu usuario al grupo docker: sudo usermod -aG docker $USER",
                            "Cierra sesión, vuelve a entrar y ejecuta: behemoth -unbox -hd",
                        ],
                    );
                }
            } else {
                cli_step = Step::new("docker-cli", "Docker instalado").pending(
                    "Se necesita permiso de administrador (root o sudo sin contraseña) para instalar Docker automáticamente.",
                    &[
                        "Ejecuta en una terminal: curl -fsSL https://get.docker.com | sudo sh",
                        "Añade tu usuario al grupo docker: sudo usermod -aG docker $USER",
                        "Cierra sesión, vuelve a entrar y ejecuta: behemoth -unbox -hd",
                        "También puedes repetir este paso con: sudo behemoth -unbox -nd",
                    ],
                );
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            cli_step = Step::new("docker-cli", "Docker instalado").pending(
                "Plataforma no soportada para instalar Docker automáticamente.",
                &["Instala Docker manualmente y ejecuta: behemoth -unbox -hd"],
            );
        }
    }

    // Demonio
    if cli_step.status != "ok" {
        daemon_step = Step::new("docker-daemon", "Demonio de Docker en ejecución")
            .skipped("Se completa cuando Docker esté instalado y disponible.");
        return (cli_step, daemon_step);
    }
    if let Some(v) = docker_daemon_version() {
        log.push(format!("Demonio Docker operativo (versión {}).", v));
        daemon_step = Step::new("docker-daemon", "Demonio de Docker en ejecución").ok(format!("versión {}", v));
        return (cli_step, daemon_step);
    }
    // Intentar arrancar el servicio en Linux cuando se tienen permisos.
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if is_root_unix() || sudo_non_interactive() {
            let args: Vec<String> = vec!["systemctl".to_string(), "enable".to_string(), "--now".to_string(), "docker".to_string()];
            let _ = if is_root_unix() { run("systemctl", &args, 60) } else { let mut a = vec!["-n".to_string()]; a.extend(args); run("sudo", &a, 60) };
            if let Some(v) = docker_daemon_version() {
                return (
                    cli_step,
                    Step::new("docker-daemon", "Demonio de Docker en ejecución").ok(format!("versión {} (servicio iniciado)", v)),
                );
            }
        }
    }
    let reason = "sin respuesta de `docker info`".to_string();
    (cli_step, daemon_pending_step(&reason))
}

/// Pasos 3-6: room por defecto, imagen base, imagen de la room y verificación.
fn steps_room(target: &Path, docker_ok: bool, dry_run: bool, log: &mut Vec<String>) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let mut cfg = room::load(target);
    let existed = room::room_config_path(target).is_file();
    let mut cfg_changed = false;
    if !existed {
        cfg = RoomConfig::defaults(target);
        cfg_changed = true;
    }
    if existed && cfg.mode == "local" {
        log.push("La room estaba configurada en modo local; -unbox la pasa a modo Docker.".to_string());
        cfg.mode = "docker".to_string();
        cfg_changed = true;
    }
    if !existed {
        log.push(format!("Creando room por defecto en {}", room::room_config_path(target).display()));
    }
    if dry_run {
        steps.push(Step::new("default-room", "Room por defecto configurada").pending(
            format!(
                "Se crearía {} con room '{}' (imagen {}, workdir {}, modo docker).",
                room::room_config_path(target).display(),
                cfg.name,
                cfg.image,
                cfg.workdir
            ),
            &[],
        ));
        steps.push(Step::new("base-image", "Imagen base descargada").pending(format!("Se descargaría '{}' con docker pull.", cfg.base_image), &[]));
        steps.push(Step::new("room-image", "Imagen de la room construida").pending(format!("Se construiría '{}' a partir de '{}'.", cfg.image, cfg.base_image), &[]));
        steps.push(Step::new("room-check", "Room verificada").pending("Se crearía, arrancaría y detendría el contenedor de la room para verificar que funciona.", &[]));
        return steps;
    }
    if cfg_changed {
        if let Err(e) = cfg.save(target) {
            steps.push(Step::new("default-room", "Room por defecto configurada").error(
                format!("No se pudo guardar la configuración de la room: {}", e),
                &["Revisa los permisos de la carpeta .behemoth del proyecto y vuelve a ejecutar: behemoth -unbox -hd"],
            ));
            return steps;
        }
    }
    steps.push(
        Step::new("default-room", "Room por defecto configurada").ok(format!(
            "{} · room '{}' · imagen {} · imagen base {} · workdir {} · modo {}",
            if existed { "configuración existente conservada" } else { "configuración por defecto creada" },
            cfg.name,
            cfg.image,
            cfg.base_image,
            cfg.workdir,
            cfg.mode
        )),
    );

    let rest_pending = |mut steps: Vec<Step>, why: &str| -> Vec<Step> {
        steps.push(Step::new("base-image", "Imagen base descargada").skipped(why.to_string()));
        steps.push(Step::new("room-image", "Imagen de la room construida").skipped(why.to_string()));
        steps.push(Step::new("room-check", "Room verificada").skipped(why.to_string()));
        steps
    };
    if !docker_ok {
        return rest_pending(
            steps,
            "Pendiente de Docker: cuando el demonio esté en ejecución vuelve a ejecutar behemoth -unbox -hd y se completará automáticamente.",
        );
    }

    // Imagen base
    let inspect_base: Vec<String> = vec!["image".to_string(), "inspect".to_string(), cfg.base_image.clone()];
    let base_present = run("docker", &inspect_base, 20).ok;
    if base_present {
        log.push(format!("Imagen base '{}' ya presente.", cfg.base_image));
        steps.push(Step::new("base-image", "Imagen base descargada").ok(format!("'{}' ya estaba descargada en este equipo.", cfg.base_image)));
    } else {
        log.push(format!("Descargando imagen base '{}'...", cfg.base_image));
        let args: Vec<String> = vec!["pull".to_string(), cfg.base_image.clone()];
        let out = run("docker", &args, 2400);
        if out.ok {
            steps.push(Step::new("base-image", "Imagen base descargada").ok(format!("'{}' descargada con docker pull.", cfg.base_image)));
        } else {
            steps.push(Step::new("base-image", "Imagen base descargada").error(
                format!("No se pudo descargar '{}': {} — {}", cfg.base_image, out.failure_reason(), crate::util::tail_chars(out.output_tail().trim(), 400)),
                &[
                    "Comprueba la conexión a Internet y que Docker Desktop o el demonio estén en ejecución.",
                    "Vuelve a ejecutar: behemoth -unbox -hd",
                    "Si estás detrás de un proxy, configura el proxy en Docker y reintenta.",
                ],
            ));
            return rest_pending(steps, "No se pudo preparar la imagen de la room porque falló la imagen base.");
        }
    }

    // Imagen de la room
    let inspect_room: Vec<String> = vec!["image".to_string(), "inspect".to_string(), cfg.image.clone()];
    let room_present = run("docker", &inspect_room, 20).ok;
    if room_present {
        log.push(format!("Imagen de la room '{}' ya presente.", cfg.image));
        steps.push(Step::new("room-image", "Imagen de la room construida").ok(format!("'{}' ya existía.", cfg.image)));
    } else {
        log.push(format!("Construyendo imagen de la room '{}'...", cfg.image));
        match room::ensure_room_image(target, &cfg) {
            Ok(notes) => {
                let detail = if notes.is_empty() {
                    format!("'{}' construida a partir de '{}' con Dockerfile generado por Behemoth.", cfg.image, cfg.base_image)
                } else {
                    notes.join(" ")
                };
                steps.push(Step::new("room-image", "Imagen de la room construida").ok(detail));
            }
            Err(e) => {
                steps.push(Step::new("room-image", "Imagen de la room construida").error(
                    format!("No se pudo construir '{}': {}", cfg.image, e),
                    &[
                        "Revisa que Docker tenga acceso a Internet para descargar paquetes si añadiste paquetes con `behemoth -room add-package`.",
                        "Revisa la configuración con `behemoth -room` y vuelve a ejecutar: behemoth -unbox -hd",
                    ],
                ));
                return rest_pending(steps, "No se verificó la room porque falló la construcción de su imagen.");
            }
        }
    }

    // Verificación: crear, arrancar y detener el contenedor.
    match room::apply_room(target, &cfg) {
        Ok(rt) => {
            let detail = format!(
                "Contenedor '{}' creado y arrancado correctamente (modo activo: {}). Se detiene tras la verificación; Behemoth lo arrancará de nuevo en cada ejecución.",
                rt.name, rt.active_mode
            );
            let _ = room::stop_room(target, &cfg, false);
            steps.push(Step::new("room-check", "Room verificada").ok(detail));
        }
        Err(e) => {
            steps.push(Step::new("room-check", "Room verificada").error(
                format!("No se pudo crear/arrancar el contenedor de la room: {}", e),
                &[
                    "Comprueba que Docker Desktop o el demonio estén en ejecución.",
                    "Si el contenedor tenía un nombre en uso, cámbialo con: behemoth -room set-name <nuevo-nombre>",
                    "Vuelve a ejecutar: behemoth -unbox -hd",
                ],
            ));
        }
    }
    steps
}

fn next_steps_for(report: &UnboxReport) -> Vec<String> {
    if report.ready {
        vec![
            "Entra en la carpeta de tu proyecto y ejecuta: behemoth -start".to_string(),
            "Behemoth detectará el stack, arrancará la room por defecto y ejecutará las pruebas aplicables.".to_string(),
            "Si una prueba falla: corrige y usa behemoth -restart (máx. 2 reinicios parciales) o behemoth -fix para reiniciar todo.".to_string(),
            "Para ver o editar la room: behemoth -room · para revisar este estado: behemoth -unbox --status".to_string(),
        ]
    } else {
        let mut v: Vec<String> = Vec::new();
        for s in &report.steps {
            for ins in &s.instructions {
                if !v.contains(ins) {
                    v.push(ins.clone());
                }
            }
        }
        v.push("Revisa el estado completo cuando quieras con: behemoth -unbox --status".to_string());
        v
    }
}

fn unbox_command_steps(target: &Path, mode: &str, dry_run: bool, log: &mut Vec<String>) -> Vec<Step> {
    if mode == "nd" {
        let (cli, daemon) = step_docker(true, dry_run, log);
        let docker_ok = cli.status == "ok" && daemon.status == "ok";
        let mut steps = vec![cli, daemon];
        steps.extend(steps_room(target, docker_ok, dry_run, log));
        steps
    } else {
        let (cli, daemon) = step_docker(false, dry_run, log);
        let docker_ok = cli.status == "ok" && daemon.status == "ok";
        let mut steps = vec![cli, daemon];
        steps.extend(steps_room(target, docker_ok, dry_run, log));
        steps
    }
}

fn print_report(report: &UnboxReport) {
    println!("=== BEHEMOTH -unbox — ENTORNO DE PRUEBAS ===");
    println!("Modo: {} · Plataforma: {} · Fecha: {}", report.mode, report.platform, report.timestamp);
    if report.dry_run {
        println!("{}", yellow("Simulación (--dry-run): no se ejecutó ningún cambio."));
    }
    println!();
    for (i, s) in report.steps.iter().enumerate() {
        let label = match s.status.as_str() {
            "ok" => green(s.status_label()),
            "aviso" => yellow(s.status_label()),
            "omitido" => s.status_label().to_string(),
            "error" => red(s.status_label()),
            _ => yellow(s.status_label()),
        };
        println!("{:>2}. {} {} — {}", i + 1, label, s.title, s.detail);
        for ins in &s.instructions {
            println!("      -> {}", ins);
        }
    }
    println!();
    if report.ready {
        println!("{}", green("Entorno listo: Docker, room por defecto e imagen preparados."));
    } else {
        println!("{}", yellow("Entorno aún no listo: sigue las indicaciones anteriores y repite el paso."));
    }
    if !report.next_steps.is_empty() {
        println!("{}", crate::util::bold("Cómo proceder:"));
        for n in &report.next_steps {
            println!("  - {}", n);
        }
    }
    println!();
    if report.dry_run {
        println!("Simulación: no se guardó estado ni se escribió en el registro.");
    } else {
        println!("Estado guardado en: {}", unbox_state_path().display());
        println!("Registro completo en: {}", unbox_log_path().display());
    }
}

fn status_cli(as_json: bool) -> i32 {
    let Some(last) = load_last_report() else {
        if as_json {
            println!("{}", Json::obj(vec![("installed", Json::Bool(false))]).to_string_pretty());
        } else {
            println!("Todavía no se ha ejecutado `behemoth -unbox` en este equipo.");
            println!("Usa `behemoth -unbox -nd` si no tienes Docker o `behemoth -unbox -hd` si ya lo tienes.");
        }
        return 0;
    };
    if as_json {
        let mut base = last.to_json();
        base.set("installed", Json::Bool(true));
        base.set("dockerAvailableNow", Json::Bool(room::docker_available()));
        base.set("checkedAt", Json::s(crate::util::iso8601_now()));
        println!("{}", base.to_string_pretty());
        return 0;
    }
    println!("=== BEHEMOTH -unbox — ÚLTIMO ESTADO GUARDADO ===");
    println!(
        "Última ejecución: {} · modo: {} · listo: {} · Docker disponible ahora: {}",
        last.timestamp,
        last.mode,
        if last.ready { "sí" } else { "no" },
        if room::docker_available() { "sí" } else { "no" }
    );
    println!();
    print_report(&last);
    if !last.ready {
        println!("Para completar la instalación: behemoth -unbox -hd (o -nd si aún no tienes Docker).");
    }
    0
}

/// Implementación de `behemoth -unbox [-nd|-hd] [--status] [--dry-run] [--json]`.
pub fn unbox_cli(target: &Path, args: &[String], explicit_agent: bool) -> i32 {
    let canon = crate::util::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    let ai_ctx = crate::ai::activate(&canon, explicit_agent);
    let has_nd = args.iter().any(|a| a == "-nd" || a == "--no-docker" || a == "--nd");
    let has_hd = args.iter().any(|a| a == "-hd" || a == "--have-docker" || a == "--hd");
    let as_json = args.iter().any(|a| a == "--json");
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let status = args.iter().any(|a| a == "--status" || a == "-status");
    if status || (!has_nd && !has_hd) {
        if !status && !has_nd && !has_hd {
            let docker_here = room::docker_available();
            println!(
                "Uso: behemoth -unbox -nd   (no tienes Docker: se instala Docker, la room por defecto y todo lo necesario)"
            );
            println!("     behemoth -unbox -hd   (ya tienes Docker: se descarga la imagen y se prepara la room por defecto)");
            println!("     behemoth -unbox --status [--json]   (revisar el último estado guardado)");
            println!(
                "Detección actual: Docker {}.",
                if docker_here { "disponible (usa -hd)" } else { "no disponible (usa -nd)" }
            );
            println!();
        }
        return status_cli(as_json);
    }
    let mode = if has_nd && has_hd {
        eprintln!("[FAIL] Usa solo un modo: -nd (No Docker) o -hd (Have Docker).");
        return 2;
    } else if has_nd {
        "nd"
    } else {
        "hd"
    };
    let label = if mode == "nd" { "No Docker (-nd): instalar Docker si falta y preparar la room por defecto" } else { "Have Docker (-hd): descargar imagen y preparar la room por defecto" };
    crate::ai::emit_opt(&ai_ctx, "cambio", &format!("behemoth -unbox -{}: {}", mode, label), !dry_run);
    println!("{}", crate::util::bold(&format!("=== BEHEMOTH -unbox — {} ===", label)));
    println!("Proyecto: {}", canon.display());
    println!();
    let mut log: Vec<String> = Vec::new();
    log.push(format!("Inicio de -unbox -{} en {} ({})", mode, canon.display(), platform_label()));
    let started = crate::util::iso8601_now();
    let steps = unbox_command_steps(&canon, mode, dry_run, &mut log);
    let ready = !dry_run && steps.iter().all(|s| s.status == "ok" || s.status == "omitido" || s.status == "aviso")
        && steps.iter().any(|s| s.id == "room-check" && s.status == "ok");
    let mut report = UnboxReport {
        mode: mode.to_string(),
        timestamp: started,
        finished_at: crate::util::iso8601_now(),
        ready,
        platform: platform_label(),
        steps,
        next_steps: Vec::new(),
        dry_run,
    };
    report.next_steps = next_steps_for(&report);
    if !dry_run {
        report.save();
    }
    print_report(&report);
    if as_json {
        println!("{}", report.to_json().to_string_pretty());
    }
    if dry_run {
        0
    } else if report.ready {
        0
    } else if report.steps.iter().any(|s| s.status == "error") {
        1
    } else {
        2
    }
}
