//! Escaneo de secretos expuestos y archivos sensibles (pruebas integradas de seguridad).

use std::fs;
use std::path::Path;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".nuxt",
    ".output",
    "vendor",
    "coverage",
    ".behemoth",
    "tests",
    "test",
    "fixtures",
    "packs",
    "__pycache__",
    ".venv",
    "venv",
];

fn is_skipped_dir(name: &str) -> bool {
    SKIP_DIRS.contains(&name)
}

fn collect_files(root: &Path, max_depth: usize, out: &mut Vec<std::path::PathBuf>) {
    fn walk(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<std::path::PathBuf>) {
        if depth > max_depth {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else { return };
        let mut paths: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            let Ok(meta) = fs::symlink_metadata(&path) else { continue };
            if meta.is_dir() {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if !is_skipped_dir(&name) {
                    walk(&path, depth + 1, max_depth, out);
                }
            } else if meta.is_file() {
                out.push(path);
            }
        }
    }
    walk(root, 0, max_depth, out);
}

fn is_probably_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(1024).any(|&b| b == 0)
}

fn alnum(b: u8) -> bool {
    b.is_ascii_alphanumeric()
}

/// Revisa una línea y devuelve las reglas de secreto que coinciden.
fn match_line_rules(line: &str) -> Vec<&'static str> {
    let mut rules = Vec::new();
    let bytes = line.as_bytes();
    let n = bytes.len();
    let starts = |i: usize, prefix: &[u8]| -> bool {
        n >= i + prefix.len() && &bytes[i..i + prefix.len()] == prefix
    };
    let count_alnum = |i: usize, extra_dash: bool| -> usize {
        let mut c = 0;
        while i + c < n {
            let b = bytes[i + c];
            if alnum(b) || (extra_dash && b == b'-') {
                c += 1;
            } else {
                break;
            }
        }
        c
    };

    let mut i = 0;
    while i < n {
        if starts(i, b"AKIA") && count_alnum(i + 4, false) >= 16 {
            rules.push("AWS Access Key ID");
            break;
        }
        if (starts(i, b"ghp_") || starts(i, b"gho_") || starts(i, b"ghu_") || starts(i, b"ghs_") || starts(i, b"ghr_"))
            && count_alnum(i + 4, false) >= 36
        {
            rules.push("GitHub Personal Access Token");
            break;
        }
        if starts(i, b"sk_live_") && count_alnum(i + 8, false) >= 20 {
            rules.push("Stripe Live Secret Key");
            break;
        }
        if starts(i, b"AIza") && count_alnum(i + 4, false) >= 35 && !bytes.get(i + 4).map(|b| b.is_ascii_lowercase()).unwrap_or(false) {
            rules.push("Google API Key");
            break;
        }
        if starts(i, b"npm_") && count_alnum(i + 4, false) >= 36 {
            rules.push("npm Access Token");
            break;
        }
        if starts(i, b"xox") && i + 5 < n && matches!(bytes[i + 4], b'a' | b'b' | b'p' | b'r' | b's') && bytes[i + 5] == b'-' && count_alnum(i + 6, true) >= 10 {
            rules.push("Slack Token");
            break;
        }
        i += 1;
    }

    // Cabecera de clave privada PEM (construida por concatenación para no auto-detectarse).
    for kind in [
        concat!("-----BEGIN ", "RSA PRIVATE KEY-----"),
        concat!("-----BEGIN ", "EC PRIVATE KEY-----"),
        concat!("-----BEGIN ", "OPENSSH PRIVATE KEY-----"),
        concat!("-----BEGIN ", "DSA PRIVATE KEY-----"),
        concat!("-----BEGIN ", "PGP PRIVATE KEY BLOCK-----"),
    ] {
        let lower = line.to_ascii_uppercase();
        if lower.contains(kind) {
            rules.push("Private Key PEM");
            break;
        }
    }
    rules
}

/// Busca secretos de alta confianza en archivos de texto del proyecto.
pub fn scan_secrets(target_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_files(target_dir, 12, &mut files);
    let mut findings = Vec::new();
    for file in files {
        let Ok(meta) = fs::metadata(&file) else { continue };
        if meta.len() > 1_500_000 {
            continue;
        }
        let Ok(bytes) = fs::read(&file) else { continue };
        if is_probably_binary(&bytes[..bytes.len().min(1024)]) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let rel = file
            .strip_prefix(target_dir)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        for (idx, line) in text.lines().enumerate() {
            let rules = match_line_rules(line);
            for rule in rules {
                findings.push(format!("{}:{} — posible secreto expuesto ({})", rel, idx + 1, rule));
            }
        }
    }
    findings
}

/// Detecta archivos sensibles que no deberían estar versionados.
pub fn scan_sensitive_files(target_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_files(target_dir, 12, &mut files);
    let mut findings = Vec::new();
    for file in files {
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let lower = name.to_ascii_lowercase();
        let rel = file
            .strip_prefix(target_dir)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let env_allowed = lower.ends_with(".example")
            || lower.ends_with(".sample")
            || lower.ends_with(".template")
            || lower.ends_with(".dist")
            || lower.ends_with(".defaults")
            || lower.ends_with(".schema");
        if (lower == ".env" || lower.starts_with(".env.")) && !env_allowed {
            findings.push(format!("Archivo de entorno sensible versionado: {}", rel));
        } else if lower.ends_with(".pem") || lower.ends_with(".p12") || lower.ends_with(".pfx") || lower.ends_with(".key") {
            findings.push(format!("Material criptográfico sensible versionado: {}", rel));
        } else if matches!(lower.as_str(), "id_rsa" | "id_dsa" | "id_ed25519" | ".netrc") {
            findings.push(format!("Archivo de credenciales sensible versionado: {}", rel));
        } else if lower == ".npmrc" {
            if let Ok(content) = fs::read_to_string(&file) {
                if content.contains("_authToken") || content.contains("_auth=") {
                    findings.push(format!("Token de registro npm expuesto en {}", rel));
                }
            }
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> std::path::PathBuf {
        crate::util::make_temp_dir("behemoth-secrets-").unwrap()
    }

    #[test]
    fn detecta_tokens_de_alta_confianza_y_evita_falsos_positivos() {
        let dir = temp();
        fs::create_dir_all(dir.join("src")).unwrap();
        // Tokens construidos dinámicamente para que este archivo fuente no se auto-detecte.
        let aws = format!("AWS_KEY={}{}", "AKIA", "IOSFODNN7EXAMPLE");
        let gh = format!("token: {}{}", "ghp_", "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8S9t0");
        fs::write(dir.join("src/config.js"), format!("{}\n{}\n", aws, gh)).unwrap();
        fs::write(dir.join("src/ok.js"), "const key = process.env.API_KEY;\nconst x = 'no es un secreto';\n").unwrap();
        let findings = scan_secrets(&dir);
        let joined = findings.join("\n");
        assert!(joined.contains("AWS Access Key ID"), "{}", joined);
        assert!(joined.contains("GitHub Personal Access Token"), "{}", joined);
        assert_eq!(findings.len(), 2, "{}", joined);
        assert!(!joined.contains("ok.js"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detecta_archivos_sensibles_pero_permite_ejemplos() {
        let dir = temp();
        fs::create_dir_all(dir.join("config")).unwrap();
        fs::write(dir.join(".env"), "SECRET=1").unwrap();
        fs::write(dir.join(".env.example"), "SECRET=").unwrap();
        fs::write(dir.join("config/cert.pem"), "x").unwrap();
        fs::write(dir.join(".npmrc"), "_authToken=abc").unwrap();
        let findings = scan_sensitive_files(&dir);
        let joined = findings.join("\n");
        assert!(joined.contains(".env"), "{}", joined);
        assert!(joined.contains("cert.pem"), "{}", joined);
        assert!(joined.contains(".npmrc"), "{}", joined);
        assert!(!joined.contains(".env.example"), "{}", joined);
        let _ = fs::remove_dir_all(&dir);
    }
}
