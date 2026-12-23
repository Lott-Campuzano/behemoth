//! Entorno de pruebas: servidor estático interno (sin dependencias) y
//! levantamiento del servidor de desarrollo del proyecto Node.

use crate::detect::ProjectInfo;
use crate::plan::detect_package_manager;
use crate::util::{find_free_port, http_probe, kill_pid_tree, resolve_program, tail_chars, work_dir};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub enum ServerSetup {
    Ready(ActiveServer),
    /// No se pudo preparar el entorno por falta de prerrequisitos (se omiten las pruebas que lo requieren).
    Unavailable(String),
    /// Se intentó levantar el entorno y falló (se reporta como fallo de la prueba).
    Failed(String),
}

pub struct ActiveServer {
    pub base_url: String,
    pub kind: String,
    pub pid: Option<u32>,
    pub log_path: PathBuf,
    child: Option<Child>,
    static_srv: Option<StaticServer>,
    stopped: bool,
}

impl ActiveServer {
    pub fn stop(&mut self) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        if let Some(mut child) = self.child.take() {
            let pid = child.id();
            kill_pid_tree(pid);
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(mut srv) = self.static_srv.take() {
            srv.stop();
        }
    }
}

impl Drop for ActiveServer {
    fn drop(&mut self) {
        self.stop();
    }
}

// ---------------------------------------------------------------------------
// Servidor estático interno
// ---------------------------------------------------------------------------

pub struct StaticServer {
    pub port: u16,
    pub url: String,
    shutdown: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl StaticServer {
    pub fn start(root: &Path, preferred_port: Option<u16>) -> Result<StaticServer, String> {
        StaticServer::start_with_bind(root, preferred_port, false)
    }

    /// Como `start`, pero con `bind_all = true` escucha en `0.0.0.0` para que
    /// un contenedor Docker de la room pueda alcanzar el servidor del host.
    pub fn start_with_bind(root: &Path, preferred_port: Option<u16>, bind_all: bool) -> Result<StaticServer, String> {
        let host: &str = if bind_all { "0.0.0.0" } else { "127.0.0.1" };
        let listener = match preferred_port {
            Some(p) => TcpListener::bind((host, p)).or_else(|_| TcpListener::bind((host, 0))),
            None => TcpListener::bind((host, 0)),
        }
        .map_err(|e| format!("no se pudo abrir puerto local: {}", e))?;
        let port = listener.local_addr().map_err(|e| format!("no se pudo leer puerto local: {}", e))?.port();
        listener.set_nonblocking(true).map_err(|e| format!("no se pudo configurar el socket: {}", e))?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = shutdown.clone();
        let root = root.to_path_buf();
        let handle = thread::spawn(move || serve_static(listener, root, flag));
        Ok(StaticServer {
            port,
            url: format!("http://127.0.0.1:{}/", port),
            shutdown,
            handle: Some(handle),
        })
    }

    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for StaticServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn serve_static(listener: TcpListener, root: PathBuf, shutdown: Arc<AtomicBool>) {
    let canonical_root = crate::util::canonicalize(&root).unwrap_or(root);
    while !shutdown.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                // En macOS el socket aceptado hereda el modo no bloqueante del listener;
                // hay que volver a bloqueante antes de leer la petición HTTP.
                let _ = stream.set_nonblocking(false);
                let _ = handle_static_client(stream, &canonical_root);
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn content_type_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "txt" | "md" => "text/plain; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn write_http(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8], head_only: bool) {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        status,
        ctype,
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if !head_only {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn handle_static_client(mut stream: TcpStream, root: &Path) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(3000)));
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 16_384 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    if buf.is_empty() {
        return Ok(());
    }
    let head = String::from_utf8_lossy(&buf);
    let first = head.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let head_only = method == "HEAD";
    if method != "GET" && !head_only {
        write_http(&mut stream, "405 Method Not Allowed", "text/plain; charset=utf-8", b"405 Method Not Allowed", false);
        return Ok(());
    }
    if !target.starts_with('/') {
        write_http(&mut stream, "400 Bad Request", "text/plain; charset=utf-8", b"400 Bad Request", head_only);
        return Ok(());
    }
    let raw_path = target.split(['?', '#']).next().unwrap_or("/");
    let decoded = percent_decode(raw_path);
    let mut rel = PathBuf::new();
    for seg in decoded.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains('\0') || seg.contains('\\') || seg.contains(':') {
            write_http(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", b"403 Forbidden", head_only);
            return Ok(());
        }
        rel.push(seg);
    }
    let mut candidate = root.join(&rel);
    if candidate.is_dir() || decoded.ends_with('/') {
        candidate = candidate.join("index.html");
    }
    let resolved = match crate::util::canonicalize(candidate) {
        Ok(p) => p,
        Err(_) => {
            write_http(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"404 Not Found", head_only);
            return Ok(());
        }
    };
    if !resolved.starts_with(root) {
        write_http(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", b"403 Forbidden", head_only);
        return Ok(());
    }
    match fs::read(&resolved) {
        Ok(body) => {
            write_http(&mut stream, "200 OK", content_type_for(&resolved), &body, head_only);
        }
        Err(_) => {
            write_http(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"404 Not Found", head_only);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Levantamiento del entorno
// ---------------------------------------------------------------------------

fn is_behemoth_like_library(info: &ProjectInfo) -> bool {
    info.package_name.as_deref() == Some("@lott-campuzano/behemoth")
}

fn filmix_base_path(target: &Path) -> Option<String> {
    if let Ok(bp) = std::env::var("BASE_PATH") {
        let bp = bp.trim().to_string();
        if bp.starts_with('/') {
            return Some(if bp.ends_with('/') { bp } else { format!("{}/", bp) });
        }
    }
    for cfg in ["astro.config.mjs", "astro.config.ts", "astro.config.js"] {
        if let Ok(text) = fs::read_to_string(target.join(cfg)) {
            if text.contains("\"/filmix\"") || text.contains("'/filmix'") {
                return Some("/filmix/".to_string());
            }
        }
    }
    None
}

/// Levanta el entorno de pruebas para el proyecto:
/// - usa el servidor estático interno para sitios HTML sin framework;
/// - usa `npm/pnpm/yarn run <dev|start|preview>` para proyectos Node con dependencias;
/// - nunca usa Docker.
pub fn start_server(
    target: &Path,
    info: &ProjectInfo,
    filmix: bool,
    room_env: &[(String, String)],
    preferred_port: Option<u16>,
    bind_all: bool,
) -> ServerSetup {
    let server_host: &str = if bind_all { "0.0.0.0" } else { "127.0.0.1" };
    // Sitio estático puro (sin package.json o con HTML estático sin scripts de servidor).
    let node_script = ["dev", "start", "preview"]
        .iter()
        .find(|s| info.has_script(s))
        .map(|s| s.to_string());
    let static_root = if target.join("index.html").is_file() {
        Some(target.to_path_buf())
    } else if target.join("public").join("index.html").is_file() {
        Some(target.join("public"))
    } else {
        None
    };

    if info.kind == "static" || (!info.has_package_json && static_root.is_some()) {
        if let Some(root) = static_root {
            return match StaticServer::start_with_bind(&root, preferred_port, bind_all) {
                Ok(srv) => {
                    let url = srv.url.clone();
                    ServerSetup::Ready(ActiveServer {
                        base_url: url,
                        kind: "servidor estático interno de Behemoth".to_string(),
                        pid: None,
                        log_path: PathBuf::new(),
                        child: None,
                        static_srv: Some(srv),
                        stopped: false,
                    })
                }
                Err(e) => ServerSetup::Failed(format!("no se pudo iniciar el servidor estático interno: {}", e)),
            };
        }
    }

    if let Some(qa) = node_script {
        if is_behemoth_like_library(info) && !info.has_script("dev") {
            return ServerSetup::Unavailable(
                "el proyecto es una librería sin servidor de desarrollo; las pruebas que requieren URL se omiten".to_string(),
            );
        }
        if !info.has_node_modules {
            return ServerSetup::Unavailable(
                "node_modules no está instalado en el proyecto; instala dependencias para levantar el servidor de pruebas"
                    .to_string(),
            );
        }
        let pm = detect_package_manager(target);
        let Some(pm_path) = resolve_program(pm) else {
            return ServerSetup::Unavailable(format!("no se encontró el gestor de paquetes '{}' en PATH", pm));
        };
        let port = match find_free_port(Some(preferred_port.unwrap_or(3000))) {
            Some(p) => p,
            None => return ServerSetup::Failed("no se encontró un puerto libre en 127.0.0.1".to_string()),
        };
        let framework = |name: &str| info.frameworks.iter().any(|f| f == name);
        let extra: Vec<String> = if framework("Next.js") {
            vec!["-p".to_string(), port.to_string()]
        } else if framework("Astro")
            || framework("Vite")
            || framework("Nuxt")
            || framework("Svelte")
            || framework("Angular")
        {
            vec![
                "--host".to_string(),
                server_host.to_string(),
                "--port".to_string(),
                port.to_string(),
            ]
        } else {
            Vec::new()
        };
        let args = crate::plan::pm_run_args(pm, &qa, &extra);

        let logs_dir = work_dir(target).join("logs");
        let _ = fs::create_dir_all(&logs_dir);
        let log_path = logs_dir.join("server.log");
        let log_file = File::create(&log_path).ok();
        let err_file = log_file.as_ref().and_then(|f| f.try_clone().ok());

        let mut cmd = build_spawn_command(&pm_path, &args);
        cmd.current_dir(target)
            .stdin(Stdio::null())
            .stdout(log_file.map(Stdio::from).unwrap_or_else(Stdio::null))
            .stderr(err_file.map(Stdio::from).unwrap_or_else(Stdio::null))
            .env("PORT", port.to_string())
            .env("HOST", server_host)
            .env("HOSTNAME", server_host)
            .env("BROWSER", "none")
            .env("NO_COLOR", "1")
            .env("FORCE_COLOR", "0");
        for (k, v) in room_env {
            if !k.is_empty() && !v.contains('\0') {
                cmd.env(k, v);
            }
        }
        isolate_background(&mut cmd);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                return ServerSetup::Failed(format!(
                    "no se pudo iniciar el servidor de desarrollo `{} {}`: {}",
                    pm,
                    args.join(" "),
                    e
                ))
            }
        };
        let pid = child.id();
        let base_path = if filmix { filmix_base_path(target).unwrap_or_else(|| "/".to_string()) } else { "/".to_string() };
        let probe_url = format!("http://127.0.0.1:{}{}", port, base_path);
        let timeout_secs: u64 = std::env::var("BEHEMOTH_SERVER_TIMEOUT")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v >= 5 && *v <= 1800)
            .unwrap_or(180);
        let deadline = Instant::now() + Duration::from_secs(timeout_secs);
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                let tail = read_tail(&log_path, 3000);
                let mut server = ActiveServer {
                    base_url: probe_url.clone(),
                    kind: format!("servidor de desarrollo ({} run {})", pm, qa),
                    pid: Some(pid),
                    log_path: log_path.clone(),
                    child: Some(child),
                    static_srv: None,
                    stopped: true,
                };
                server.stop();
                return ServerSetup::Failed(format!(
                    "el servidor de desarrollo terminó antes de estar listo ({}). Salida del servidor:\n{}",
                    status,
                    if tail.is_empty() { "(sin salida)" } else { &tail }
                ));
            }
            if http_probe(&probe_url, Duration::from_millis(1500)) {
                let kind = format!("servidor de desarrollo ({} run {})", pm, qa);
                return ServerSetup::Ready(ActiveServer {
                    base_url: probe_url,
                    kind,
                    pid: Some(pid),
                    log_path,
                    child: Some(child),
                    static_srv: None,
                    stopped: false,
                });
            }
            if Instant::now() >= deadline {
                let mut server = ActiveServer {
                    base_url: probe_url.clone(),
                    kind: format!("servidor de desarrollo ({} run {})", pm, qa),
                    pid: Some(pid),
                    log_path: log_path.clone(),
                    child: Some(child),
                    static_srv: None,
                    stopped: false,
                };
                server.stop();
                let tail = read_tail(&log_path, 3000);
                return ServerSetup::Failed(format!(
                    "el servidor de desarrollo no respondió en {} s ({}). Salida del servidor:\n{}",
                    timeout_secs,
                    probe_url,
                    if tail.is_empty() { "(sin salida)" } else { &tail }
                ));
            }
            thread::sleep(Duration::from_millis(350));
        }
    }

    if let Some(root) = static_root {
        return match StaticServer::start_with_bind(&root, preferred_port, bind_all) {
            Ok(srv) => {
                let url = srv.url.clone();
                ServerSetup::Ready(ActiveServer {
                    base_url: url,
                    kind: "servidor estático interno de Behemoth".to_string(),
                    pid: None,
                    log_path: PathBuf::new(),
                    child: None,
                    static_srv: Some(srv),
                    stopped: false,
                })
            }
            Err(e) => ServerSetup::Failed(format!("no se pudo iniciar el servidor estático interno: {}", e)),
        };
    }

    ServerSetup::Unavailable(
        "el proyecto no tiene servidor de desarrollo ni sitio estático que Behemoth pueda levantar; usa --base-url para indicar una URL"
            .to_string(),
    )
}

fn build_spawn_command(program_path: &Path, args: &[String]) -> Command {
    #[cfg(windows)]
    {
        let ext = program_path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "cmd" || ext == "bat" {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(program_path).args(args);
            return c;
        }
    }
    let mut c = Command::new(program_path);
    c.args(args);
    c
}

#[cfg(unix)]
fn isolate_background(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

#[cfg(not(unix))]
fn isolate_background(_cmd: &mut Command) {}

pub fn read_tail(path: &Path, max_chars: usize) -> String {
    fs::read_to_string(path)
        .map(|t| tail_chars(t.trim(), max_chars))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servidor_estatico_sirve_html_y_bloquea_traversal() {
        let dir = crate::util::make_temp_dir("behemoth-static-").unwrap();
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("index.html"), "<h1>hola</h1>").unwrap();
        fs::write(dir.join("sub/index.html"), "<h1>sub</h1>").unwrap();
        fs::write(dir.join("app.css"), "body{}").unwrap();
        let mut srv = StaticServer::start(&dir, None).unwrap();
        let (status, _head, body) = crate::util::http_get_raw(&srv.url, Duration::from_secs(3)).unwrap();
        assert_eq!(status, 200);
        assert!(String::from_utf8_lossy(&body).contains("hola"));
        let (status2, _, body2) = crate::util::http_get_raw(&format!("{}sub/", srv.url), Duration::from_secs(3)).unwrap();
        assert_eq!(status2, 200);
        assert!(String::from_utf8_lossy(&body2).contains("sub"));
        let (status3, _, _) = crate::util::http_get_raw(&format!("{}no-existe.txt", srv.url), Duration::from_secs(3)).unwrap();
        assert_eq!(status3, 404);
        // Intento de path traversal: nunca debe servir archivos fuera de la raíz.
        let probe = format!("{}..%2f..%2fCargo.toml", srv.url);
        if let Ok((st, _, body)) = crate::util::http_get_raw(&probe, Duration::from_secs(3)) {
            assert_ne!(st, 200);
            assert!(!String::from_utf8_lossy(&body).contains("[package]"));
        }
        srv.stop();
        let _ = fs::remove_dir_all(&dir);
    }
}
