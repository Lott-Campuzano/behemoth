//! Ejecución de las acciones del plan de pruebas.
//!
//! Las pruebas nativas corren dentro del proceso Rust; los scripts Node,
//! Playwright y comandos de proyecto se ejecutan como procesos externos
//! (en el host o dentro de la room Docker cuando está activa y la herramienta
//! existe en el contenedor).

use crate::history::child_pid_path;
use crate::packs::{get_pack, materialize_pack};
use crate::plan::{playwright_config_js, Action, CwdMode, TestItem};
use crate::util::{
    iso8601_now, run_command, run_command_tracked, work_dir, CmdOutput, CommandSpec,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Datos para ejecutar comandos dentro del contenedor de la room.
#[derive(Clone, Debug)]
pub struct DockerExec {
    pub container: String,
    pub host_target: PathBuf,
    pub workdir: String,
}

impl DockerExec {
    /// Traduce una ruta del host dentro del proyecto a su ruta en el contenedor.
    pub fn map_path(&self, p: &Path) -> String {
        if let Ok(rel) = p.strip_prefix(&self.host_target) {
            let rel = rel.to_string_lossy().replace('\\', "/");
            let base = self.workdir.trim_end_matches('/');
            return if rel.is_empty() {
                base.to_string()
            } else {
                format!("{}/{}", base, rel)
            };
        }
        p.to_string_lossy().replace('\\', "/")
    }

    /// Traduce una cadena (argumento o valor de entorno) que sea una ruta del proyecto.
    pub fn map_string(&self, value: &str) -> String {
        let host = self.host_target.to_string_lossy().to_string();
        let host_slash = host.replace('\\', "/");
        let base = self.workdir.trim_end_matches('/').to_string();
        if let Some(rest) = value.strip_prefix(&host) {
            let rest = rest.replace('\\', "/");
            return if rest.is_empty() {
                base
            } else if rest.starts_with('/') {
                format!("{}{}", base, rest)
            } else {
                format!("{}/{}", base, rest)
            };
        }
        if let Some(rest) = value.strip_prefix(&host_slash) {
            return format!("{}{}", base, rest);
        }
        value.to_string()
    }
}

/// Resultado de ejecutar una acción del plan.
#[derive(Clone, Debug)]
pub struct ExecOutcome {
    pub ok: bool,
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
}

pub struct Executor {
    pub target: PathBuf,
    pub base_url: Option<String>,
    pub docker: Option<DockerExec>,
    pub docker_enabled: bool,
    pub extra_env: Vec<(String, String)>,
    pub pid_file: PathBuf,
    tool_cache: HashMap<String, bool>,
    materialized: HashMap<String, PathBuf>,
}

fn set_env(list: &mut Vec<(String, String)>, key: &str, value: &str) {
    list.retain(|(k, _)| k != key);
    list.push((key.to_string(), value.to_string()));
}

fn describe(program: &str, args: &[String]) -> String {
    let mut parts = vec![program.to_string()];
    for a in args {
        if a.contains(' ') || a.contains('"') {
            parts.push(format!("\"{}\"", a.replace('"', "\\\"")));
        } else {
            parts.push(a.clone());
        }
    }
    parts.join(" ")
}

fn sanitize_name(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

impl Executor {
    pub fn new(
        target: &Path,
        base_url: Option<String>,
        docker: Option<DockerExec>,
        docker_enabled: bool,
        extra_env: Vec<(String, String)>,
    ) -> Executor {
        Executor {
            target: target.to_path_buf(),
            base_url,
            docker,
            docker_enabled,
            extra_env,
            pid_file: child_pid_path(target),
            tool_cache: HashMap::new(),
            materialized: HashMap::new(),
        }
    }

    pub fn docker_active(&self) -> bool {
        self.docker.is_some() && self.docker_enabled
    }

    fn container_base_url(&self) -> Option<String> {
        self.base_url.as_ref().map(|u| {
            let u = u.replace("127.0.0.1", "host.docker.internal");
            if let Some(rest) = u.strip_prefix("http://localhost") {
                format!("http://host.docker.internal{}", rest)
            } else {
                u
            }
        })
    }

    fn tool_in_container(&mut self, program: &str) -> bool {
        if let Some(v) = self.tool_cache.get(program) {
            return *v;
        }
        let Some(docker) = self.docker.clone() else { return false };
        if program.contains('/')
            || program.contains('\\')
            || program.ends_with(".bat")
            || program.ends_with(".cmd")
        {
            self.tool_cache.insert(program.to_string(), false);
            return false;
        }
        let probe = format!("command -v {} >/dev/null 2>&1", program);
        let args = vec![
            "exec".to_string(),
            docker.container.clone(),
            "sh".to_string(),
            "-lc".to_string(),
            probe,
        ];
        let out = run_command(&CommandSpec::new("docker", &args, &self.target).timeout(Duration::from_secs(20)));
        let ok = out.ok;
        self.tool_cache.insert(program.to_string(), ok);
        ok
    }

    fn use_docker_for(&mut self, program: &str) -> bool {
        if !self.docker_active() {
            return false;
        }
        self.tool_in_container(program)
    }

    fn materialize(&mut self, id: &str) -> Result<PathBuf, String> {
        if let Some(p) = self.materialized.get(id) {
            if p.is_dir() {
                return Ok(p.clone());
            }
        }
        let Some(pack) = get_pack(id) else {
            return Err(format!("el pack '{}' no está incrustado en Behemoth", id));
        };
        let ws = materialize_pack(pack, &self.target)?;
        self.materialized.insert(id.to_string(), ws.clone());
        Ok(ws)
    }

    /// Ejecuta un programa (en la room Docker si aplica) con timeout y captura.
    fn run_program(
        &mut self,
        program: &str,
        args: &[String],
        cwd: &Path,
        extra_env: &[(String, String)],
        timeout_secs: u64,
    ) -> CmdOutput {
        let timeout = Duration::from_secs(timeout_secs.max(1));
        let use_docker = self.use_docker_for(program);
        let mut env: Vec<(String, String)> = Vec::new();
        for (k, v) in &self.extra_env {
            set_env(&mut env, k, v);
        }
        for (k, v) in extra_env {
            set_env(&mut env, k, v);
        }
        if use_docker {
            if let Some(docker) = self.docker.clone() {
                let url = self.container_base_url();
                if let Some(u) = &url {
                    for key in ["BEHEMOTH_BASE_URL", "BASE_URL", "FLMX_BASE_URL"] {
                        set_env(&mut env, key, u);
                    }
                }
                set_env(&mut env, "BEHEMOTH_TARGET", &docker.workdir);
                let mut dargs: Vec<String> = vec![
                    "exec".to_string(),
                    "-w".to_string(),
                    docker.map_path(cwd),
                ];
                for (k, v) in &env {
                    dargs.push("-e".to_string());
                    dargs.push(format!("{}={}", k, docker.map_string(v)));
                }
                for key in [
                    "CI",
                    "GITHUB_ACTIONS",
                    "GITHUB_REF_NAME",
                    "GITHUB_HEAD_REF",
                    "GITLAB_CI",
                    "BITBUCKET_BUILD_NUMBER",
                    "ELEVENLABS_API_KEY",
                    "GH_TOKEN",
                    "GITHUB_TOKEN",
                    "PLAYWRIGHT_EXECUTABLE_PATH",
                ] {
                    if let Ok(v) = std::env::var(key) {
                        if !v.is_empty() {
                            dargs.push("-e".to_string());
                            dargs.push(format!("{}={}", key, v));
                        }
                    }
                }
                dargs.push(docker.container.clone());
                dargs.push(program.to_string());
                for a in args {
                    dargs.push(docker.map_string(a));
                }
                return run_command_tracked(
                    &CommandSpec::new("docker", &dargs, &self.target).timeout(timeout),
                    Some(&self.pid_file),
                );
            }
        }
        if let Some(u) = &self.base_url {
            for key in ["BEHEMOTH_BASE_URL", "BASE_URL", "FLMX_BASE_URL"] {
                set_env(&mut env, key, u);
            }
        }
        set_env(&mut env, "BEHEMOTH_TARGET", &self.target.to_string_lossy());
        run_command_tracked(
            &CommandSpec::new(program, args, cwd).envs(&env).timeout(timeout),
            Some(&self.pid_file),
        )
    }

    fn run_external(
        &mut self,
        program: &str,
        args: &[String],
        cwd: &Path,
        extra_env: &[(String, String)],
        timeout_secs: u64,
    ) -> ExecOutcome {
        let started_at = iso8601_now();
        let via_docker = self.use_docker_for(program);
        let command = describe(program, args);
        let cwd_display = cwd.to_string_lossy().to_string();
        let cmd = self.run_program(program, args, cwd, extra_env, timeout_secs);
        let mut out = ExecOutcome {
            ok: cmd.ok,
            reason: if cmd.ok { String::new() } else { cmd.failure_reason() },
            detail: if via_docker {
                format!(
                    "Ejecutado dentro de la room Docker '{}'.",
                    self.docker.as_ref().map(|d| d.container.as_str()).unwrap_or("")
                )
            } else {
                String::new()
            },
            command,
            cwd: cwd_display,
            exit_code: cmd.exit_code,
            timed_out: cmd.timed_out,
            signal: cmd.signal.clone(),
            output_tail: cmd.output_tail(),
            duration_ms: cmd.duration_ms,
            started_at,
            finished_at: iso8601_now(),
        };
        if cmd.ok && out.output_tail.is_empty() {
            out.output_tail = String::new();
        }
        out
    }

    fn failure_outcome(&self, reason: String, command: String, started_at: String) -> ExecOutcome {
        ExecOutcome {
            ok: false,
            reason,
            detail: String::new(),
            command,
            cwd: self.target.to_string_lossy().to_string(),
            exit_code: None,
            timed_out: false,
            signal: None,
            output_tail: String::new(),
            duration_ms: 0,
            started_at,
            finished_at: iso8601_now(),
        }
    }

    fn native_findings(&self, command: &str, findings: Vec<String>, label: &str) -> ExecOutcome {
        let started_at = iso8601_now();
        let ok = findings.is_empty();
        ExecOutcome {
            ok,
            reason: if ok {
                String::new()
            } else {
                format!("{} {}", findings.len(), label)
            },
            detail: if ok {
                "Sin hallazgos.".to_string()
            } else {
                findings.join("\n")
            },
            command: command.to_string(),
            cwd: self.target.to_string_lossy().to_string(),
            exit_code: None,
            timed_out: false,
            signal: None,
            output_tail: String::new(),
            duration_ms: 1,
            started_at: started_at.clone(),
            finished_at: iso8601_now(),
        }
    }

    pub fn execute(&mut self, item: &TestItem) -> ExecOutcome {
        match &item.action {
            Action::NativeSupply => {
                let findings = crate::scanner::scan_project_supply_chain(&self.target);
                self.native_findings(
                    "behemoth: escaneo nativo anti-malware / supply-chain",
                    findings,
                    "hallazgo(s) de supply-chain o anti-malware",
                )
            }
            Action::NativeSecrets => {
                let mut findings = crate::secrets::scan_secrets(&self.target);
                findings.extend(crate::secrets::scan_sensitive_files(&self.target));
                self.native_findings(
                    "behemoth: escaneo nativo de secretos y archivos sensibles",
                    findings,
                    "hallazgo(s) de secretos o archivos sensibles",
                )
            }
            Action::NativeHtmlAudit => {
                let findings = crate::html_audit::audit_html_files(&self.target);
                self.native_findings(
                    "behemoth: auditoría HTML nativa (accesibilidad y seguridad)",
                    findings,
                    "hallazgo(s) de accesibilidad o seguridad en HTML",
                )
            }
            Action::NativeLocalLinks => {
                let findings = crate::html_audit::audit_local_links(&self.target);
                self.native_findings(
                    "behemoth: comprobación nativa de enlaces y recursos locales",
                    findings,
                    "referencia(s) local(es) rota(s) en HTML",
                )
            }
            Action::NodeScript { rel, pack, cwd } => {
                let started_at = iso8601_now();
                let ws = match pack {
                    Some(id) => match self.materialize(id) {
                        Ok(ws) => Some(ws),
                        Err(e) => {
                            return self.failure_outcome(
                                format!("no se pudo preparar el workspace del pack: {}", e),
                                format!("behemoth: node {}", rel),
                                started_at,
                            )
                        }
                    },
                    None => None,
                };
                let own = self.target.join(rel);
                let (script, run_cwd) = if own.is_file() {
                    (own, self.target.clone())
                } else if let Some(ws) = &ws {
                    let embedded = ws.join(rel);
                    if !embedded.is_file() {
                        return self.failure_outcome(
                            format!("no se encontró el script `{}` en el proyecto ni en el pack", rel),
                            format!("behemoth: node {}", rel),
                            started_at,
                        );
                    }
                    let cwd2 = match cwd {
                        CwdMode::Target => self.target.clone(),
                        CwdMode::Workspace => ws.clone(),
                    };
                    (embedded, cwd2)
                } else {
                    return self.failure_outcome(
                        format!("no se encontró el script `{}` en el proyecto", rel),
                        format!("behemoth: node {}", rel),
                        started_at,
                    );
                };
                let mut args = vec![script.to_string_lossy().to_string()];
                if rel == "tools/validate.mjs" {
                    args.push("--quiet".to_string());
                }
                self.run_external("node", &args, &run_cwd, &[], item.timeout_secs)
            }
            Action::NodeTest { files, pack } => {
                let started_at = iso8601_now();
                let start_instant = Instant::now();
                let ws = match pack {
                    Some(id) => match self.materialize(id) {
                        Ok(ws) => Some(ws),
                        Err(e) => {
                            return self.failure_outcome(
                                format!("no se pudo preparar el workspace del pack: {}", e),
                                format!("behemoth: node --test {}", files.join(" ")),
                                started_at,
                            )
                        }
                    },
                    None => None,
                };
                let mut all_ok = true;
                let mut reason = String::new();
                let mut command = String::new();
                let mut cwd_display = self.target.to_string_lossy().to_string();
                let mut stdout_all = String::new();
                let mut stderr_all = String::new();
                let mut exit_code = None;
                let mut timed_out = false;
                let mut signal = None;
                let mut via_docker = false;
                for file in files {
                    let own = self.target.join(file);
                    let (script, run_cwd) = if own.is_file() {
                        (own, self.target.clone())
                    } else if let Some(ws) = &ws {
                        (ws.join(file), ws.clone())
                    } else {
                        (own, self.target.clone())
                    };
                    if !script.is_file() {
                        all_ok = false;
                        reason = format!("no se encontró el archivo de prueba `{}`", file);
                        break;
                    }
                    let args = vec![script.to_string_lossy().to_string()];
                    command = describe("node", &args);
                    cwd_display = run_cwd.to_string_lossy().to_string();
                    via_docker = self.use_docker_for("node");
                    let cmd = self.run_program("node", &args, &run_cwd, &[], item.timeout_secs);
                    stdout_all.push_str(&cmd.stdout);
                    stderr_all.push_str(&cmd.stderr);
                    exit_code = cmd.exit_code;
                    timed_out = cmd.timed_out;
                    signal = cmd.signal.clone();
                    if !cmd.ok {
                        all_ok = false;
                        reason = cmd.failure_reason();
                        break;
                    }
                }
                let combined = format!("{}\n{}", stdout_all, stderr_all);
                ExecOutcome {
                    ok: all_ok,
                    reason,
                    detail: if via_docker {
                        format!(
                            "Ejecutado dentro de la room Docker '{}'.",
                            self.docker.as_ref().map(|d| d.container.as_str()).unwrap_or("")
                        )
                    } else {
                        String::new()
                    },
                    command,
                    cwd: cwd_display,
                    exit_code,
                    timed_out,
                    signal,
                    output_tail: crate::util::tail_chars(combined.trim(), crate::util::OUTPUT_TAIL_LIMIT),
                    duration_ms: start_instant.elapsed().as_millis() as u64,
                    started_at,
                    finished_at: iso8601_now(),
                }
            }
            Action::PlaywrightPack { pack, test_dir_rel, specs } => {
                let started_at = iso8601_now();
                let ws = match self.materialize(pack) {
                    Ok(ws) => ws,
                    Err(e) => {
                        return self.failure_outcome(
                            format!("no se pudo preparar el workspace del pack: {}", e),
                            "behemoth: playwright".to_string(),
                            started_at,
                        )
                    }
                };
                let cli = self
                    .target
                    .join("node_modules")
                    .join("@playwright")
                    .join("test")
                    .join("cli.js");
                if !cli.is_file() {
                    return self.failure_outcome(
                        "no está instalado @playwright/test en node_modules del proyecto".to_string(),
                        "behemoth: playwright".to_string(),
                        started_at,
                    );
                }
                let test_dir = ws.join(test_dir_rel);
                let tag = sanitize_name(&format!("{}-{}", pack, specs.join("-")));
                let output_dir = work_dir(&self.target).join("playwright-output").join(&tag);
                let _ = crate::packs::remove_dir_safe(&output_dir);
                let config_path = work_dir(&self.target).join(format!("playwright.behemoth.{}.cjs", tag));
                if let Some(parent) = config_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Err(e) = fs::write(&config_path, playwright_config_js(&test_dir, &output_dir)) {
                    return self.failure_outcome(
                        format!("no se pudo escribir la configuración de Playwright: {}", e),
                        "behemoth: playwright".to_string(),
                        started_at,
                    );
                }
                let mut args = vec![
                    cli.to_string_lossy().to_string(),
                    "test".to_string(),
                    "--config".to_string(),
                    config_path.to_string_lossy().to_string(),
                ];
                for spec in specs {
                    let p = test_dir.join(spec);
                    if !p.is_file() {
                        return self.failure_outcome(
                            format!("no se encontró el spec `{}` en el pack {}", spec, pack),
                            format!("behemoth: playwright {}", spec),
                            started_at,
                        );
                    }
                    args.push(p.to_string_lossy().to_string());
                }
                let tgt = self.target.clone(); self.run_external("node", &args, &tgt, &[], item.timeout_secs)
            }
            Action::PlaywrightOwn => {
                let started_at = iso8601_now();
                let cli = self
                    .target
                    .join("node_modules")
                    .join("@playwright")
                    .join("test")
                    .join("cli.js");
                if !cli.is_file() {
                    return self.failure_outcome(
                        "no está instalado @playwright/test en node_modules del proyecto".to_string(),
                        "behemoth: playwright".to_string(),
                        started_at,
                    );
                }
                let args = vec![cli.to_string_lossy().to_string(), "test".to_string()];
                let tgt = self.target.clone(); self.run_external("node", &args, &tgt, &[], item.timeout_secs)
            }
            Action::ProjectCommand { program, args } => {
                let tgt = self.target.clone(); self.run_external(program, args, &tgt, &[], item.timeout_secs)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Detección de navegador para Playwright
// ---------------------------------------------------------------------------

fn dir_contains_browser(dir: &Path, depth: usize) -> bool {
    if depth == 0 {
        return false;
    }
    let Ok(entries) = fs::read_dir(dir) else { return false };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.is_dir() {
            if dir_contains_browser(&path, depth - 1) {
                return true;
            }
        } else if meta.is_file()
            && matches!(
                name.as_str(),
                "chrome" | "chrome.exe" | "headless_shell" | "headless_shell.exe" | "Chromium" | "msedge" | "msedge.exe"
            )
        {
            return true;
        }
    }
    false
}

fn playwright_cache_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PLAYWRIGHT_BROWSERS_PATH") {
        if !p.is_empty() && p != "0" {
            return Some(PathBuf::from(p));
        }
    }
    #[cfg(windows)]
    {
        let local = std::env::var_os("LOCALAPPDATA")?;
        return Some(PathBuf::from(local).join("ms-playwright"));
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        return Some(PathBuf::from(home).join("Library").join("Caches").join("ms-playwright"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let home = std::env::var_os("HOME")?;
        return Some(PathBuf::from(home).join(".cache").join("ms-playwright"));
    }
    #[allow(unreachable_code)]
    None
}

/// Comprueba si hay algún navegador Chromium/Chrome/Edge disponible para Playwright.
pub fn playwright_browser_available() -> bool {
    if let Ok(p) = std::env::var("PLAYWRIGHT_EXECUTABLE_PATH") {
        if Path::new(&p).is_file() {
            return true;
        }
    }
    if let Ok(p) = std::env::var("CHROME_PATH") {
        if Path::new(&p).is_file() {
            return true;
        }
    }
    let candidates = [
        "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
        "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
        "C:/Program Files/Google/Chrome/Application/chrome.exe",
        "C:/Program Files (x86)/Google/Chrome/Application/chrome.exe",
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/microsoft-edge",
        "/usr/bin/microsoft-edge-stable",
        "/snap/bin/chromium",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ];
    if candidates.iter().any(|c| Path::new(c).is_file()) {
        return true;
    }
    if let Some(cache) = playwright_cache_dir() {
        if let Ok(entries) = fs::read_dir(&cache) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if (name.starts_with("chromium") || name.starts_with("ffmpeg"))
                    && entry.path().is_dir()
                    && name.starts_with("chromium")
                    && dir_contains_browser(&entry.path(), 6)
                {
                    return true;
                }
            }
        }
    }
    false
}
