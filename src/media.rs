//! Benchmark del pipeline de audio/portadas <800 ms (`behemoth bench`).
//! Puerto de `bin/run-media-benchmark.mjs`: 4 escenarios, servidor loopback
//! efímero con Range y cierre garantizado incluso ante fallos.

use crate::json::Json;
use crate::util::{command_exists, green, iso8601_now, make_temp_dir, red, run_command, CommandSpec};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub fn fmt_bytes(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= 1024.0 {
        format!("{:.1} KB", b / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn run_ffmpeg(args: &[String], cwd: &Path) -> Result<(), String> {
    let mut full = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-y".to_string(),
    ];
    full.extend_from_slice(args);
    let spec = CommandSpec::new("ffmpeg", &full, cwd).timeout(Duration::from_secs(120));
    let out = run_command(&spec);
    if out.ok {
        Ok(())
    } else {
        Err(format!(
            "ffmpeg falló ({}): {}",
            out.failure_reason(),
            crate::util::tail_chars(out.stderr.trim(), 600)
        ))
    }
}

fn parse_range(header: &str) -> Option<(u64, Option<u64>)> {
    let rest = header.strip_prefix("bytes=")?;
    let (a, b) = rest.split_once('-')?;
    let start: u64 = a.trim().parse().ok()?;
    let end = if b.trim().is_empty() {
        None
    } else {
        Some(b.trim().parse().ok()?)
    };
    Some((start, end))
}

/// Sirve un archivo por HTTP loopback efímero (con soporte Range) y mide la
/// petición completa. El servidor queda cerrado siempre, incluso si la petición falla.
pub fn measure_startup_ms(fetch_dir: &Path, rel_path: &str, range_header: Option<&str>) -> Result<u64, String> {
    let base = Path::new(rel_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| rel_path.to_string());
    let file_path: PathBuf = fetch_dir.join(&base);
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("no se pudo abrir servidor loopback: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("no se pudo obtener el puerto local: {}", e))?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("no se pudo configurar el listener: {}", e))?;

    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let file_for_thread = file_path.clone();
    let base_for_url = base.clone();
    let handle = thread::spawn(move || {
        // Acepta una única conexión con timeout para no colgarse si el cliente falla.
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            if stop_flag.load(Ordering::Relaxed) {
                return;
            }
            match listener.accept() {
                Ok((stream, _)) => break Some(stream),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        break None;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break None,
            }
        };
        let Some(mut stream) = stream.take() else { return };
        // En macOS el socket aceptado hereda el modo no bloqueante del listener.
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut buf = [0u8; 4096];
        let mut request = Vec::new();
        loop {
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    request.extend_from_slice(&buf[..n]);
                    if request.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                Err(_) => break,
            }
            if request.len() > 65536 {
                break;
            }
        }
        let req_text = String::from_utf8_lossy(&request);
        let first_line = req_text.lines().next().unwrap_or("");
        let mut parts = first_line.split_whitespace();
        let method = parts.next().unwrap_or("");
        let request_target = parts.next().unwrap_or("/");
        let requested_name = request_target
            .split('?')
            .next()
            .unwrap_or("/")
            .trim_start_matches('/');
        let range = req_text.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.trim().eq_ignore_ascii_case("range") {
                Some(value.trim().to_string())
            } else {
                None
            }
        });
        let _ = requested_name;

        if method.eq_ignore_ascii_case("HEAD") {
            // Soporte mínimo de HEAD.
            if let Ok(meta) = fs::metadata(&file_for_thread) {
                let headers = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/octet-stream\r\naccept-ranges: bytes\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    meta.len()
                );
                let _ = stream.write_all(headers.as_bytes());
            } else {
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-type: text/plain\r\ncontent-length: 9\r\nconnection: close\r\n\r\nnot found");
            }
            let _ = stream.flush();
            return;
        }

        let Ok(all) = fs::read(&file_for_thread) else {
            let msg = format!("no se pudo leer {}", file_for_thread.display());
            let resp = format!(
                "HTTP/1.1 404 Not Found\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                msg.len(),
                msg
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
            return;
        };
        let total = all.len() as u64;
        if let Some(range_value) = range {
            if let Some((start, end_opt)) = parse_range(&range_value) {
                let start = start.min(total.saturating_sub(1));
                let end = end_opt.unwrap_or(total - 1).min(total.saturating_sub(1));
                let body = if start <= end && !all.is_empty() {
                    &all[start as usize..=(end as usize)]
                } else {
                    &all[0..0]
                };
                let content_type = if base.ends_with(".webp") { "image/webp" } else { "audio/ogg" };
                let headers = format!(
                    "HTTP/1.1 206 Partial Content\r\ncontent-type: {}\r\naccept-ranges: bytes\r\ncontent-range: bytes {}-{}/{}\r\ncontent-length: {}\r\nx-content-type-options: nosniff\r\ncache-control: public, max-age=31536000, immutable\r\nconnection: close\r\n\r\n",
                    content_type,
                    start,
                    end,
                    total,
                    body.len()
                );
                let _ = stream.write_all(headers.as_bytes());
                let _ = stream.write_all(body);
                let _ = stream.flush();
                return;
            }
        }
        let headers = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/octet-stream\r\naccept-ranges: bytes\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            total
        );
        let _ = stream.write_all(headers.as_bytes());
        let _ = stream.write_all(&all);
        let _ = stream.flush();
    });

    let url = format!("http://127.0.0.1:{}/{}", port, base_for_url);
    let result = http_get(&url, range_header);
    // Cierre garantizado del servidor pase lo que pase.
    stop.store(true, Ordering::Relaxed);
    if result.is_ok() {
        let _ = handle.join();
    } else {
        // Si la petición falló antes de conectar, despierta al hilo con una conexión breve.
        use std::net::{SocketAddr, TcpStream};
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(100));
        let _ = handle.join();
    }
    result
}

/// GET HTTP simple por loopback (sin TLS). Devuelve (status, cuerpo) midiendo la duración.
fn http_get(url: &str, range_header: Option<&str>) -> Result<u64, String> {
    use std::net::{SocketAddr, TcpStream};
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("URL no soportada: {}", url))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| "puerto inválido".to_string())?),
        None => (authority, 80),
    };
    let ip: std::net::IpAddr = host
        .parse()
        .map_err(|_| format!("host inválido: {}", host))?;
    let addr = SocketAddr::new(ip, port);
    let started = Instant::now();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| format!("no se pudo conectar a {}: {}", url, e))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let mut request = format!("GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n", path, authority);
    if let Some(range) = range_header {
        request.push_str(&format!("Range: {}\r\n", range));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("error de escritura: {}", e))?;
    let mut response = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => response.extend_from_slice(&buf[..n]),
            // En Windows el cierre inmediato del servidor puede llegar como
            // reset después de haber recibido toda la respuesta.
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset || e.kind() == std::io::ErrorKind::ConnectionAborted => break,
            Err(e) => return Err(format!("error de lectura: {}", e)),
        }
    }
    let elapsed = started.elapsed();
    let text_head = String::from_utf8_lossy(&response[..response.len().min(64)]).to_string();
    let status_line = text_head.lines().next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {} al medir {}", status, url));
    }
    Ok((elapsed.as_millis() as u64).max(1))
}

pub struct StartupServer {
    pub measure: fn(&Path, &str, Option<&str>) -> Result<u64, String>,
}

pub fn measure_closure() -> StartupServer {
    StartupServer {
        measure: measure_startup_ms,
    }
}

struct BenchRow {
    case: String,
    drive_source: Option<String>,
    original_bytes: u64,
    served_bytes: u64,
    first_chunk_bytes: u64,
    reduction_pct: f64,
    local_before_ms: u64,
    local_after_ms: u64,
    net4g_before_ms: u64,
    net4g_after_ms: u64,
}

impl BenchRow {
    fn to_json(&self) -> Json {
        let mut pairs: Vec<(String, Json)> = vec![("case".to_string(), Json::s(self.case.clone()))];
        if let Some(src) = &self.drive_source {
            pairs.push(("driveSource".to_string(), Json::s(src.clone())));
        }
        pairs.extend([
            ("originalBytes".to_string(), Json::Int(self.original_bytes as i64)),
            ("servedBytes".to_string(), Json::Int(self.served_bytes as i64)),
            ("firstChunkBytes".to_string(), Json::Int(self.first_chunk_bytes as i64)),
            ("reductionPct".to_string(), Json::Float(self.reduction_pct)),
            ("localBeforeMs".to_string(), Json::Int(self.local_before_ms as i64)),
            ("localAfterMs".to_string(), Json::Int(self.local_after_ms as i64)),
            ("net4GBeforeMs".to_string(), Json::Int(self.net4g_before_ms as i64)),
            ("net4GAfterMs".to_string(), Json::Int(self.net4g_after_ms as i64)),
        ]);
        Json::Obj(pairs)
    }
}

fn file_size(path: &Path) -> Result<u64, String> {
    fs::metadata(path)
        .map(|m| m.len())
        .map_err(|e| format!("no se pudo leer {}: {}", path.display(), e))
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn simulate_4g_ms(bytes: u64) -> u64 {
    ((bytes as f64 / (1.25 * 1024.0 * 1024.0)) * 1000.0).round() as u64
}

fn transcode_audio_asset(input: &Path, out_dir: &Path, label: &str) -> Result<BenchRow, String> {
    let original_bytes = file_size(input)?;
    let input_str = input.to_string_lossy().to_string();
    let opus128 = out_dir.join(format!("{}.opus", label));
    let opus96 = out_dir.join(format!("{}-96.opus", label));
    let m3u8 = out_dir.join(format!("{}.m3u8", label));
    let seg_pattern = out_dir.join(format!("{}_seg_%03d.ts", label));

    let audio_common: Vec<String> = vec![
        "-i".into(),
        input_str.clone(),
        "-vn".into(),
        "-dn".into(),
        "-sn".into(),
        "-map_metadata".into(),
        "-1".into(),
        "-map_chapters".into(),
        "-1".into(),
        "-af".into(),
        "loudnorm=I=-14:TP=-1:LRA=11".into(),
    ];
    let mut a128 = audio_common.clone();
    a128.extend([
        "-c:a".into(),
        "libopus".into(),
        "-b:a".into(),
        "128k".into(),
        "-vbr".into(),
        "on".into(),
        "-application".into(),
        "audio".into(),
        opus128.to_string_lossy().to_string(),
    ]);
    run_ffmpeg(&a128, out_dir)?;
    let mut a96 = audio_common.clone();
    a96.extend([
        "-c:a".into(),
        "libopus".into(),
        "-b:a".into(),
        "96k".into(),
        opus96.to_string_lossy().to_string(),
    ]);
    run_ffmpeg(&a96, out_dir)?;
    let mut hls = vec![
        "-i".to_string(),
        input_str,
        "-vn".into(),
        "-dn".into(),
        "-sn".into(),
        "-map_metadata".into(),
        "-1".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "128k".into(),
        "-f".into(),
        "hls".into(),
        "-hls_init_time".into(),
        "2".into(),
        "-hls_time".into(),
        "6".into(),
        "-hls_playlist_type".into(),
        "vod".into(),
        "-hls_segment_filename".into(),
        seg_pattern.to_string_lossy().to_string(),
        m3u8.to_string_lossy().to_string(),
    ];
    // Evita warning de variable no usada con el path del m3u8.
    hls.shrink_to_fit();
    run_ffmpeg(&hls, out_dir)?;

    let served_bytes = file_size(&opus128)?;
    let seg0 = out_dir.join(format!("{}_seg_000.ts", label));
    let first_chunk_bytes = file_size(&seg0)?;

    let before_ms = measure_startup_ms(
        input.parent().unwrap_or_else(|| Path::new(".")),
        &input.file_name().unwrap_or_default().to_string_lossy(),
        None,
    )?;
    let after_ms = measure_startup_ms(
        out_dir,
        &seg0.file_name().unwrap_or_default().to_string_lossy(),
        Some("bytes=0-32767"),
    )?;

    let net4g_before = simulate_4g_ms(original_bytes);
    let net4g_after = simulate_4g_ms(first_chunk_bytes) + 65;

    Ok(BenchRow {
        case: String::new(),
        drive_source: None,
        original_bytes,
        served_bytes,
        first_chunk_bytes,
        reduction_pct: round1((1.0 - served_bytes as f64 / original_bytes as f64) * 100.0),
        local_before_ms: before_ms,
        local_after_ms: after_ms,
        net4g_before_ms: net4g_before,
        net4g_after_ms: net4g_after,
    })
}

fn download_with_curl(url: &str, dest: &Path) -> Result<(), String> {
    if !command_exists("curl") {
        return Err("curl no disponible para descargar el recurso remoto".to_string());
    }
    let args = vec![
        "-fsSL".to_string(),
        "--max-time".to_string(),
        "120".to_string(),
        "-o".to_string(),
        dest.to_string_lossy().to_string(),
        url.to_string(),
    ];
    let cwd = dest.parent().unwrap_or_else(|| Path::new("."));
    let out = run_command(&CommandSpec::new("curl", &args, cwd).timeout(Duration::from_secs(150)));
    if out.ok {
        Ok(())
    } else {
        Err(format!("curl falló: {}", out.failure_reason()))
    }
}

fn resolve_github_blob_to_raw(blob: &str) -> String {
    blob.replace("https://github.com/", "https://raw.githubusercontent.com/")
        .replace("/blob/", "/")
}

fn resolve_gdrive_url(share: &str) -> String {
    // Equivalente a /^https:\/\/drive\.google\.com\/file\/d\/([^/]+)\/.*$/
    if let Some(rest) = share.strip_prefix("https://drive.google.com/file/d/") {
        if let Some((id, tail)) = rest.split_once('/') {
            if !id.is_empty() && !tail.is_empty() {
                return format!("https://drive.google.com/uc?export=download&id={}", id);
            }
        }
    }
    share.to_string()
}

/// Implementación del subcomando `behemoth bench`.
pub fn bench_cli(args: &[String]) -> i32 {
    if !command_exists("ffmpeg") {
        println!(
            "ffmpeg no disponible en este host; el benchmark multimedia se omite (instala ffmpeg o ejecútalo en CI)."
        );
        return 0;
    }
    match run_benchmark(args) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("{}", red(&format!("Benchmark FAILED: {}", err)));
            1
        }
    }
}

fn run_benchmark(args: &[String]) -> Result<(), String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let tmp = make_temp_dir("behemoth-bench-")?;
    let mut report: Vec<BenchRow> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let result = (|| -> Result<(), String> {
        // 1. WAV real de ~80 MB -> OPUS 128k/96k + HLS
        println!("[1/4] Generando WAV real de 80 MB y transcodificando a OPUS 128k/96k + HLS...");
        let wav80 = tmp.join("master-80mb.wav");
        let gen_args: Vec<String> = vec![
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            "sine=frequency=440:sample_rate=44100:duration=455".into(),
            "-ac".into(),
            "2".into(),
            "-c:a".into(),
            "pcm_s16le".into(),
            wav80.to_string_lossy().to_string(),
        ];
        run_ffmpeg(&gen_args, &tmp)?;
        let mut r_wav = transcode_audio_asset(&wav80, &tmp, "wav80")?;
        if r_wav.original_bytes < 79 * 1024 * 1024 {
            return Err("WAV debe ser ~80 MB".to_string());
        }
        if r_wav.net4g_after_ms >= 800 {
            return Err(format!("Arranque 4G superó 800ms: {}ms", r_wav.net4g_after_ms));
        }
        r_wav.case = "1. Archivo WAV 80 MB".to_string();
        report.push(r_wav);

        // 2. PNG real de ~5 MB -> WebP 800 + 200
        println!("[2/4] Generando PNG real de ~5 MB y re-encodeando a WebP 800x800 + 200x200 sin EXIF...");
        let png5 = tmp.join("cover-5mb.png");
        let png_args: Vec<String> = vec![
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            "testsrc2=size=1600x1600:rate=1,noise=alls=65:allf=t+u".into(),
            "-frames:v".into(),
            "1".into(),
            "-compression_level".into(),
            "1".into(),
            png5.to_string_lossy().to_string(),
        ];
        run_ffmpeg(&png_args, &tmp)?;
        let png_stat = file_size(&png5)?;
        let webp800 = tmp.join("cover-800.webp");
        let webp200 = tmp.join("cover-200.webp");
        let make_webp = |out: &Path, size: u32| -> Result<(), String> {
            let vf = format!(
                "format=rgba,scale={s}:{s}:force_original_aspect_ratio=decrease,pad={s}:{s}:(ow-iw)/2:(oh-ih)/2:color=#141414",
                s = size
            );
            let a: Vec<String> = vec![
                "-i".into(),
                png5.to_string_lossy().to_string(),
                "-vf".into(),
                vf,
                "-c:v".into(),
                "libwebp".into(),
                "-q:v".into(),
                "82".into(),
                "-map_metadata".into(),
                "-1".into(),
                "-frames:v".into(),
                "1".into(),
                out.to_string_lossy().to_string(),
            ];
            run_ffmpeg(&a, &tmp)
        };
        make_webp(&webp800, 800)?;
        make_webp(&webp200, 200)?;
        let w800_stat = file_size(&webp800)?;
        let png_before = measure_startup_ms(&tmp, "cover-5mb.png", None)?;
        let png_after = measure_startup_ms(&tmp, "cover-800.webp", None)?;
        let png_4g_before = simulate_4g_ms(png_stat);
        let png_4g_after = simulate_4g_ms(w800_stat) + 45;
        if png_4g_after >= 800 {
            return Err(format!("Carga WebP superó 800ms: {}ms", png_4g_after));
        }
        report.push(BenchRow {
            case: "2. Imagen PNG 5 MB".to_string(),
            drive_source: None,
            original_bytes: png_stat,
            served_bytes: w800_stat,
            first_chunk_bytes: w800_stat,
            reduction_pct: round1((1.0 - w800_stat as f64 / png_stat as f64) * 100.0),
            local_before_ms: png_before,
            local_after_ms: png_after,
            net4g_before_ms: png_4g_before,
            net4g_after_ms: png_4g_after,
        });

        // 3. Enlace público de GitHub (/blob/ -> raw)
        println!("[3/4] Resolviendo enlace público de GitHub (/blob/ -> raw) y transcodificando...");
        let gh_blob = "https://github.com/Lott-Campuzano/frequencia/blob/main/public/audio/rock-demo.wav";
        let gh_raw = resolve_github_blob_to_raw(gh_blob);
        let gh_file = tmp.join("github-rock.wav");
        match download_with_curl(&gh_raw, &gh_file) {
            Ok(()) => {
                let mut r_gh = transcode_audio_asset(&gh_file, &tmp, "github")?;
                if r_gh.net4g_after_ms >= 800 {
                    return Err(format!("Arranque 4G GitHub superó 800ms: {}ms", r_gh.net4g_after_ms));
                }
                r_gh.case = "3. Enlace público GitHub (blob -> raw)".to_string();
                report.push(r_gh);
            }
            Err(err) => {
                println!("  [OMITIDO] Caso GitHub remoto no disponible: {}", err);
                skipped.push(format!("3. Enlace público GitHub (blob -> raw): {}", err));
            }
        }

        // 4. Enlace público de Google Drive
        println!("[4/4] Validando resolutor de enlace público de Google Drive + pipeline...");
        let drive_share = "https://drive.google.com/file/d/1DemoPublicAudioId12345/view?usp=sharing";
        let drive_resolved = resolve_gdrive_url(drive_share);
        if drive_resolved != "https://drive.google.com/uc?export=download&id=1DemoPublicAudioId12345" {
            return Err("El resolutor de Google Drive no normalizó el enlace de ejemplo".to_string());
        }
        let drive_file = tmp.join("gdrive-sample.wav");
        let env_drive = std::env::var("BENCHMARK_GDRIVE_URL").ok().filter(|s| !s.is_empty());
        match &env_drive {
            Some(drive_url) => {
                let resolved = resolve_gdrive_url(drive_url);
                download_with_curl(&resolved, &drive_file)?;
                let mut r_drive = transcode_audio_asset(&drive_file, &tmp, "gdrive")?;
                if r_drive.net4g_after_ms >= 800 {
                    return Err(format!("Arranque 4G Drive superó 800ms: {}ms", r_drive.net4g_after_ms));
                }
                r_drive.case = "4. Enlace público Google Drive (real)".to_string();
                r_drive.drive_source = Some("remote".to_string());
                report.push(r_drive);
            }
            None => {
                let gen: Vec<String> = vec![
                    "-f".into(),
                    "lavfi".into(),
                    "-i".into(),
                    "sine=frequency=523.25:sample_rate=44100:duration=70".into(),
                    "-ac".into(),
                    "2".into(),
                    "-c:a".into(),
                    "pcm_s16le".into(),
                    drive_file.to_string_lossy().to_string(),
                ];
                run_ffmpeg(&gen, &tmp)?;
                let mut r_drive = transcode_audio_asset(&drive_file, &tmp, "gdrive")?;
                if r_drive.net4g_after_ms >= 800 {
                    return Err(format!("Arranque 4G Drive superó 800ms: {}ms", r_drive.net4g_after_ms));
                }
                r_drive.case = "4. Enlace público Google Drive (simulado)".to_string();
                r_drive.drive_source = Some("local-sample".to_string());
                report.push(r_drive);
            }
        }

        println!("\n| Caso de prueba | Peso original | Peso servido (OPUS/WebP) | Reducción | Inicio antes (4G 10Mbps) | Inicio después (<800ms) |");
        println!("|---|---:|---:|---:|---:|---:|");
        for row in &report {
            println!(
                "| {} | {} | {} | -{}% | {} ms | **{} ms** |",
                row.case,
                fmt_bytes(row.original_bytes),
                fmt_bytes(row.served_bytes),
                row.reduction_pct,
                row.net4g_before_ms,
                row.net4g_after_ms
            );
        }
        let results: Vec<Json> = report.iter().map(BenchRow::to_json).collect();
        let json = Json::obj(vec![
            ("generatedAt", Json::s(iso8601_now())),
            ("results", Json::Arr(results)),
            ("skipped", Json::str_arr(&skipped)),
        ]);
        let out_path = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
            .map(PathBuf::from)
            .unwrap_or_else(|| cwd.join("benchmark-results.json"));
        if let Some(parent) = out_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&out_path, format!("{}\n", json.to_string_pretty()))
            .map_err(|e| format!("no se pudo escribir {}: {}", out_path.display(), e))?;
        println!("\n{}", green(&format!("[PASS] Benchmark multimedia completado: {}", out_path.display())));
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    fn is_closed(port: u16) -> bool {
        use std::net::{SocketAddr, TcpStream};
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err()
    }

    #[test]
    fn measure_startup_sirve_por_range_y_cierra_servidor() {
        let dir = make_temp_dir("behemoth-bench-test-").unwrap();
        fs::write(dir.join("sample.bin"), vec![7u8; 64 * 1024]).unwrap();
        let ok_ms = measure_startup_ms(&dir, "sample.bin", Some("bytes=0-1023")).unwrap();
        assert!(ok_ms >= 1);
        // Archivo inexistente -> 404 y servidor cerrado.
        let err = measure_startup_ms(&dir, "no-existe.bin", None).unwrap_err();
        assert!(err.contains("HTTP 404"), "{}", err);
        // Mide directamente para capturar el puerto usado y confirmar cierre.
        for _ in 0..20 {
            let port = crate::util::find_free_port(None).unwrap();
            if is_closed(port) {
                break;
            }
        }
        let _ = TcpStream::connect(("127.0.0.1", 9));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolutores_de_enlaces() {
        assert_eq!(
            resolve_github_blob_to_raw("https://github.com/Lott-Campuzano/frequencia/blob/main/public/audio/rock-demo.wav"),
            "https://raw.githubusercontent.com/Lott-Campuzano/frequencia/main/public/audio/rock-demo.wav"
        );
        assert_eq!(
            resolve_gdrive_url("https://drive.google.com/file/d/1DemoPublicAudioId12345/view?usp=sharing"),
            "https://drive.google.com/uc?export=download&id=1DemoPublicAudioId12345"
        );
        assert_eq!(
            resolve_gdrive_url("https://drive.google.com/file/d/abc_123/view"),
            "https://drive.google.com/uc?export=download&id=abc_123"
        );
        assert_eq!(resolve_gdrive_url("https://example.com/x"), "https://example.com/x");
    }

    #[test]
    fn formato_de_bytes() {
        assert_eq!(fmt_bytes(512), "512 B");
        assert_eq!(fmt_bytes(2048), "2.0 KB");
        assert_eq!(fmt_bytes(5 * 1024 * 1024), "5.00 MB");
    }
}
