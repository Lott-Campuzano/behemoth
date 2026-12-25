//! Utilidades transversales: ejecución de comandos con timeout y captura,
//! SHA-256, fechas ISO-8601, resolución de binarios en PATH y colores de consola.

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const OUTPUT_TAIL_LIMIT: usize = 4000;

/// Resultado de un comando externo.
#[derive(Clone, Debug)]
pub struct CmdOutput {
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub signal: Option<String>,
    pub timed_out: bool,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
    pub error: Option<String>,
    pub command_display: String,
}

impl CmdOutput {
    pub fn output_tail(&self) -> String {
        let combined = format!("{}\n{}", self.stdout, self.stderr);
        tail_chars(combined.trim(), OUTPUT_TAIL_LIMIT)
    }

    pub fn failure_reason(&self) -> String {
        if let Some(err) = &self.error {
            format!("error de ejecución: {}", err)
        } else if self.timed_out {
            "tiempo de espera agotado".to_string()
        } else if let Some(sig) = &self.signal {
            format!("terminado por señal {}", sig)
        } else {
            format!("exit code {}", self.exit_code.unwrap_or(-1))
        }
    }
}

pub struct CommandSpec<'a> {
    pub program: &'a str,
    pub args: &'a [String],
    pub cwd: &'a Path,
    pub envs: &'a [(String, String)],
    pub timeout: Duration,
}

impl<'a> CommandSpec<'a> {
    pub fn new(program: &'a str, args: &'a [String], cwd: &'a Path) -> Self {
        Self {
            program,
            args,
            cwd,
            envs: &[],
            timeout: Duration::from_secs(300),
        }
    }

    pub fn envs(mut self, envs: &'a [(String, String)]) -> Self {
        self.envs = envs;
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn display(&self) -> String {
        let mut parts = vec![self.program.to_string()];
        for a in self.args {
            if a.contains(' ') {
                parts.push(format!("\"{}\"", a));
            } else {
                parts.push(a.clone());
            }
        }
        parts.join(" ")
    }
}

/// Busca un ejecutable en PATH (en Windows respeta PATHEXT y resuelve .cmd/.bat/.exe).
pub fn resolve_program(program: &str) -> Option<PathBuf> {
    let p = Path::new(program);
    if p.components().count() > 1 || p.is_absolute() {
        return if p.is_file() { Some(p.to_path_buf()) } else { None };
    }
    let path_var = env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string())
            .split(';')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect()
    } else {
        vec![String::new()]
    };
    let has_ext = cfg!(windows) && p.extension().is_some();
    let mut dirs: Vec<PathBuf> = env::split_paths(&path_var).collect();
    // Directorios de instalación habituales de herramientas que no siempre
    // quedan en el PATH heredado (cargo/rustup, Go, Homebrew, bin del usuario).
    if let Some(home) = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")) {
        let home = PathBuf::from(home);
        dirs.push(home.join(".cargo").join("bin"));
        dirs.push(home.join("go").join("bin"));
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join("bin"));
    }
    if cfg!(windows) {
        if let Some(pf) = env::var_os("ProgramFiles") {
            dirs.push(PathBuf::from(pf).join("Go").join("bin"));
        }
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            let programs = PathBuf::from(local).join("Programs");
            if let Ok(entries) = std::fs::read_dir(&programs) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.to_ascii_lowercase().starts_with("python") {
                        dirs.push(entry.path().join("Scripts"));
                        dirs.push(entry.path());
                    }
                }
            }
        }
    } else {
        for d in ["/usr/local/go/bin", "/opt/homebrew/bin", "/usr/local/bin", "/snap/bin"] {
            dirs.push(PathBuf::from(d));
        }
    }
    for dir in dirs {
        let candidate = dir.join(program);
        if has_ext && candidate.is_file() {
            return Some(candidate);
        }
        for ext in &exts {
            let with_ext = dir.join(format!("{}{}", program, ext));
            if with_ext.is_file() {
                return Some(with_ext);
            }
        }
        if !cfg!(windows) && candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn command_exists(program: &str) -> bool {
    resolve_program(program).is_some()
}

/// Canonicaliza una ruta y elimina el prefijo verbatim `\\?\` de Windows,
/// que herramientas externas como Node.js no saben interpretar.
pub fn canonicalize<P: AsRef<Path>>(path: P) -> std::io::Result<PathBuf> {
    let canon = std::fs::canonicalize(path.as_ref())?;
    Ok(strip_verbatim(canon))
}

/// Convierte `\\?\C:\...` en `C:\...` y `\\?\UNC\servidor\recurso` en
/// `\\servidor\recurso`. En otros sistemas devuelve la ruta tal cual.
pub fn strip_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let s = path.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{}", rest));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

#[cfg(windows)]
fn configure_command(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn configure_command(_cmd: &mut Command) {}

#[cfg(unix)]
fn isolate_process_group(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

#[cfg(not(unix))]
fn isolate_process_group(_cmd: &mut Command) {}

/// Mata un proceso y, si es posible, a todo su árbol (hijos incluidos).
pub fn kill_process_tree(pid: u32, child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(unix)]
    {
        // El proceso se lanzó en su propio grupo (pgid == pid).
        let _ = Command::new("kill")
            .args(["-KILL", &format!("-{}", pid)])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Ejecuta un comando capturando stdout/stderr con timeout y sin dejar hijos vivos.
pub fn run_command(spec: &CommandSpec) -> CmdOutput {
    run_command_tracked(spec, None)
}

/// Igual que `run_command`, pero escribe el PID del proceso hijo en `pid_file`
/// mientras dura la ejecución (para que `behemoth -stop` pueda detenerlo).
pub fn run_command_tracked(spec: &CommandSpec, pid_file: Option<&Path>) -> CmdOutput {
    let started = Instant::now();
    let display = spec.display();
    let resolved = resolve_program(spec.program);
    let Some(program_path) = resolved else {
        return CmdOutput {
            ok: false,
            exit_code: None,
            signal: None,
            timed_out: false,
            duration_ms: started.elapsed().as_millis() as u64,
            stdout: String::new(),
            stderr: String::new(),
            error: Some(format!("no se encontró el ejecutable '{}'", spec.program)),
            command_display: display,
        };
    };

    let mut cmd;
    #[cfg(windows)]
    {
        // Los scripts .cmd/.bat (npm, npx, pnpm, yarn) requieren cmd.exe en Windows.
        let ext = program_path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "cmd" || ext == "bat" {
            cmd = Command::new("cmd");
            cmd.arg("/C").arg(&program_path).args(spec.args);
        } else {
            cmd = Command::new(&program_path);
            cmd.args(spec.args);
        }
    }
    #[cfg(not(windows))]
    {
        cmd = Command::new(&program_path);
        cmd.args(spec.args);
    }
    cmd.current_dir(spec.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in spec.envs {
        cmd.env(k, v);
    }
    configure_command(&mut cmd);
    isolate_process_group(&mut cmd);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return CmdOutput {
                ok: false,
                exit_code: None,
                signal: None,
                timed_out: false,
                duration_ms: started.elapsed().as_millis() as u64,
                stdout: String::new(),
                stderr: String::new(),
                error: Some(format!("no se pudo iniciar '{}': {}", program_path.display(), e)),
                command_display: display,
            };
        }
    };

    if let Some(pf) = pid_file {
        if let Some(parent) = pf.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(pf, child.id().to_string());
    }

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let stdout_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let stderr_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });

    let mut timed_out = false;
    let deadline = started + spec.timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    kill_process_tree(child.id(), &mut child);
                    break None;
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => break None,
        }
    };

    let stdout_bytes = stdout_handle.join().unwrap_or_default();
    let stderr_bytes = stderr_handle.join().unwrap_or_default();
    if let Some(pf) = pid_file {
        let _ = fs::remove_file(pf);
    }
    let duration_ms = started.elapsed().as_millis() as u64;
    let stdout = String::from_utf8_lossy(&stdout_bytes).to_string();
    let stderr = String::from_utf8_lossy(&stderr_bytes).to_string();

    let mut exit_code = status.and_then(|s| s.code());
    let mut signal = None;
    #[cfg(unix)]
    if let Some(s) = status {
        use std::os::unix::process::ExitStatusExt;
        if s.signal().is_some() && exit_code.is_none() {
            signal = s.signal().map(|n| format!("SIG{}", n));
            // Códigos tipo shell para señales comunes
            signal = Some(match signal.as_deref() {
                Some("SIG9") => "SIGKILL".to_string(),
                Some("SIG15") => "SIGTERM".to_string(),
                Some("SIG13") => "SIGPIPE".to_string(),
                Some("SIG11") => "SIGSEGV".to_string(),
                Some("SIG6") => "SIGABRT".to_string(),
                Some("SIG2") => "SIGINT".to_string(),
                other => other.unwrap_or("SIGNAL").to_string(),
            });
        }
    }
    if timed_out {
        exit_code = None;
        signal = None;
    }

    CmdOutput {
        ok: exit_code == Some(0) && !timed_out,
        exit_code,
        signal,
        timed_out,
        duration_ms,
        stdout,
        stderr,
        error: None,
        command_display: display,
    }
}

/// Últimos `max_chars` caracteres respetando límites UTF-8.
pub fn tail_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let skip = count - max_chars;
    s.chars().skip(skip).collect()
}

/// SHA-256 puro (sin dependencias).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{:08x}", word));
    }
    out
}

/// Fecha/hora actual en UTC con formato ISO-8601 (`2026-12-20T12:34:56.789Z`).
pub fn iso8601_now() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs();
    let millis = now.subsec_millis();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year,
        month,
        day,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60,
        millis
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

pub fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

/// Crea un directorio temporal único para trabajar.
///
/// Usa `create_dir` (atómico) y un contador global para que dos hilos o dos
/// procesos que coincidan en el mismo milisegundo nunca compartan carpeta.
pub fn make_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let base = env::temp_dir();
    let pid = std::process::id();
    let stamp = unix_millis();
    for attempt in 0..1000u32 {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("{}-{}-{}-{}-{}", prefix, pid, stamp, seq, attempt));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("no se pudo crear {}: {}", dir.display(), e)),
        }
    }
    Err("no se pudo crear un directorio temporal único".to_string())
}

/// Directorio de trabajo de Behemoth dentro del proyecto objetivo.
pub fn work_dir(target: &Path) -> PathBuf {
    target.join(".behemoth").join("work")
}

/// Encuentra un puerto libre en 127.0.0.1 (prefiere el sugerido si está libre).
pub fn find_free_port(preferred: Option<u16>) -> Option<u16> {
    if let Some(port) = preferred {
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Some(port);
        }
    }
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    drop(listener);
    Some(port)
}

pub fn is_port_open(port: u16) -> bool {
    use std::net::{SocketAddr, TcpStream};
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

/// Termina un árbol de procesos por PID (para `-stop` y `-fix`).
pub fn kill_pid_tree(pid: u32) {
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(unix)]
    {
        let status = Command::new("kill")
            .args(["-KILL", &format!("-{}", pid)])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !matches!(status, Ok(s) if s.success()) {
            let _ = Command::new("kill")
                .args(["-KILL", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = pid;
    }
}

/// Comprueba si un proceso con ese PID sigue vivo (best-effort, sin dependencias).
pub fn pid_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let out = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {}", pid), "/NH"])
            .stdin(Stdio::null())
            .output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()),
            Err(_) => false,
        }
    }
    #[cfg(unix)]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = pid;
        false
    }
}

/// GET HTTP mínimo (sin TLS) que devuelve (status, headers, body) o error.
pub fn http_get_raw(url: &str, timeout: Duration) -> Result<(u16, String, Vec<u8>), String> {
    use std::net::{SocketAddr, TcpStream};
    let (host_port, path) = match url.strip_prefix("http://") {
        Some(rest) => match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        },
        None => return Err(format!("solo http:// sin TLS es soportado por el cliente interno: {}", url)),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| "puerto inválido".to_string())?),
        None => (host_port, 80),
    };
    let ip: std::net::IpAddr = host.parse().map_err(|_| format!("host inválido: {}", host))?;
    let addr = SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("conexión fallida: {}", e))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: behemoth/1\r\nAccept: */*\r\nConnection: close\r\n\r\n",
        path, host_port
    );
    use std::io::Write;
    stream.write_all(request.as_bytes()).map_err(|e| format!("escritura fallida: {}", e))?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).map_err(|e| format!("lectura fallida: {}", e))?;
    let split = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "respuesta HTTP inválida".to_string())?;
    let head = String::from_utf8_lossy(&response[..split]).to_string();
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or_else(|| "status HTTP inválido".to_string())?;
    Ok((status, head, response[split + 4..].to_vec()))
}

/// true si el servidor HTTP responde (cualquier status) antes del timeout.
pub fn http_probe(url: &str, timeout: Duration) -> bool {
    http_get_raw(url, timeout).is_ok()
}

// ---------------------------------------------------------------------------
// Colores ANSI
// ---------------------------------------------------------------------------

static COLOR_ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_color_enabled(enabled: bool) {
    COLOR_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn color_enabled() -> bool {
    COLOR_ENABLED.load(Ordering::Relaxed)
}

fn paint(code: &str, text: &str) -> String {
    if color_enabled() {
        format!("\x1b[{}m{}\x1b[0m", code, text)
    } else {
        text.to_string()
    }
}

pub fn green(text: &str) -> String {
    paint("32", text)
}
pub fn red(text: &str) -> String {
    paint("31", text)
}
pub fn yellow(text: &str) -> String {
    paint("33", text)
}
pub fn cyan(text: &str) -> String {
    paint("36", text)
}
pub fn bold(text: &str) -> String {
    paint("1", text)
}
pub fn dim(text: &str) -> String {
    paint("2", text)
}

/// Carpeta global de estado de Behemoth: `BEHEMOTH_HOME` o `~/.behemoth`.
pub fn behemoth_home() -> PathBuf {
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

#[cfg(windows)]
fn is_link_like(meta: &fs::Metadata, path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 || meta.file_type().is_symlink() || path.is_symlink()
}

#[cfg(unix)]
fn is_link_like(meta: &fs::Metadata, _path: &Path) -> bool {
    meta.file_type().is_symlink()
}

#[cfg(not(any(windows, unix)))]
fn is_link_like(meta: &fs::Metadata, _path: &Path) -> bool {
    meta.file_type().is_symlink()
}

fn remove_link_only(path: &Path, is_dir: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        if is_dir {
            let status = Command::new("cmd")
                .args(["/C", "rmdir", &path.to_string_lossy().to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if matches!(status, Ok(s) if s.success()) {
                return Ok(());
            }
        }
        fs::remove_file(path).map_err(|e| format!("no se pudo quitar enlace {}: {}", path.display(), e))
    }
    #[cfg(not(windows))]
    {
        let _ = is_dir;
        fs::remove_file(path).map_err(|e| format!("no se pudo quitar enlace {}: {}", path.display(), e))
    }
}

fn remove_dir_safe_inner(dir: &Path) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("no se pudo leer {}: {}", dir.display(), e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if is_link_like(&meta, &path) {
            let looks_dir = meta.is_dir() || path.is_dir();
            remove_link_only(&path, looks_dir)?;
        } else if meta.is_dir() {
            remove_dir_safe_inner(&path)?;
            let _ = fs::remove_dir(&path);
        } else {
            let _ = fs::remove_file(&path);
        }
    }
    Ok(())
}

/// Elimina un directorio de trabajo sin seguir enlaces simbólicos ni junctions
/// (nunca toca el contenido real del proyecto auditado).
pub fn remove_dir_safe(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let meta = fs::symlink_metadata(dir).map_err(|e| format!("no se pudo inspeccionar {}: {}", dir.display(), e))?;
    if is_link_like(&meta, dir) {
        return remove_link_only(dir, true);
    }
    remove_dir_safe_inner(dir)?;
    fs::remove_dir(dir).map_err(|e| format!("no se pudo eliminar {}: {}", dir.display(), e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_vectores_conocidos() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex("hola mundo".as_bytes()),
            "0b894166d3336435c800bea36ff21b29eaa801a52f584c006c49289a0dcf6e2f"
        );
    }

    #[test]
    fn fecha_iso8601_plausible() {
        let iso = iso8601_now();
        assert_eq!(iso.len(), 24, "{}", iso);
        assert!(iso.ends_with('Z'));
        assert!(iso.starts_with("20"));
    }

    #[test]
    fn tail_respeta_utf8() {
        assert_eq!(tail_chars("hola mundo", 4), "undo");
        assert_eq!(tail_chars("niño", 3), "iño");
        assert_eq!(tail_chars("abc", 10), "abc");
    }

    #[test]
    fn run_command_captura_salida_y_codigo() {
        let cwd = env::temp_dir();
        let args = if cfg!(windows) {
            vec!["/C".to_string(), "echo hola & exit /b 3".to_string()]
        } else {
            vec!["-c".to_string(), "echo hola; exit 3".to_string()]
        };
        let shell = if cfg!(windows) { "cmd" } else { "sh" };
        let out = run_command(&CommandSpec::new(shell, &args, &cwd));
        assert_eq!(out.exit_code, Some(3));
        assert!(!out.ok);
        assert!(out.stdout.to_lowercase().contains("hola"));
    }

    #[test]
    fn run_command_timeout_mata_proceso() {
        let cwd = env::temp_dir();
        let args = if cfg!(windows) {
            vec!["/C".to_string(), "ping -n 30 127.0.0.1 > nul".to_string()]
        } else {
            vec!["-c".to_string(), "sleep 30".to_string()]
        };
        let shell = if cfg!(windows) { "cmd" } else { "sh" };
        let started = Instant::now();
        let out = run_command(&CommandSpec::new(shell, &args, &cwd).timeout(Duration::from_millis(400)));
        assert!(out.timed_out);
        assert!(!out.ok);
        assert!(started.elapsed() < Duration::from_secs(8));
    }
}
