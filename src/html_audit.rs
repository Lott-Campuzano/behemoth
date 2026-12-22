//! Auditoría estática de HTML para proyectos Front/estáticos:
//! lang, title, viewport, alt en imágenes, rel en target="_blank", manejadores inline y javascript:.

use std::fs;
use std::path::{Path, PathBuf};

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".nuxt",
    ".output",
    ".astro",
    "vendor",
    "coverage",
    ".behemoth",
    "tests",
    "test",
    "fixtures",
    "packs",
    "examples",
    "docs",
    "public/vendor",
];

fn skipped(name: &str) -> bool {
    SKIP_DIRS.contains(&name)
}

/// Archivos de verificación de buscadores (Google Search Console, Yandex,
/// Bing, IndexNow): son una sola línea de texto, no páginas HTML completas.
fn is_verification_file(lower: &str) -> bool {
    (lower.starts_with("google") || lower.starts_with("yandex") || lower.starts_with("bing") || lower.starts_with("indexnow"))
        && lower.ends_with(".html")
}

fn collect_html(root: &Path, out: &mut Vec<PathBuf>) {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 10 {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else { return };
        let mut paths: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            let Ok(meta) = fs::symlink_metadata(&path) else { continue };
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if meta.is_dir() {
                if !skipped(&name) {
                    walk(&path, depth + 1, out);
                }
            } else if meta.is_file() {
                let lower = name.to_ascii_lowercase();
                if (lower.ends_with(".html") || lower.ends_with(".htm"))
                    && !lower.ends_with(".min.html")
                    && !is_verification_file(&lower)
                {
                    out.push(path);
                }
            }
        }
    }
    walk(root, 0, out);
}

fn attrs_of(tag: &str) -> Vec<(String, Option<String>)> {
    // tag es el contenido entre '<' y '>' (sin nombre de etiqueta).
    let lower = tag.to_ascii_lowercase();
    let orig = tag;
    let bytes = lower.as_bytes();
    let n = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        while i < n && !(bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_' || bytes[i] == b':') {
            i += 1;
        }
        let start = i;
        while i < n && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_' || bytes[i] == b':') {
            i += 1;
        }
        if start == i {
            break;
        }
        let name = lower[start..i].to_string();
        let mut j = i;
        while j < n && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j < n && bytes[j] == b'=' {
            j += 1;
            while j < n && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < n && (bytes[j] == b'"' || bytes[j] == b'\'') {
                let q = bytes[j];
                let vstart = j + 1;
                if let Some(rel_end) = bytes[vstart..].iter().position(|&b| b == q) {
                    let vend = vstart + rel_end;
                    out.push((name, Some(orig[vstart..vend].to_string())));
                    i = vend + 1;
                    continue;
                }
            } else {
                let vstart = j;
                while j < n && !bytes[j].is_ascii_whitespace() && bytes[j] != b'>' {
                    j += 1;
                }
                out.push((name, Some(orig[vstart..j.min(orig.len())].to_string())));
                i = j;
                continue;
            }
        } else {
            out.push((name, None));
            i = j.max(i + 1);
        }
    }
    out
}

fn has_inline_event(tag_lower: &str) -> bool {
    let b = tag_lower.as_bytes();
    let n = b.len();
    for i in 0..n {
        if !b[i].is_ascii_whitespace() {
            continue;
        }
        let mut j = i + 1;
        if j + 2 < n && &b[j..j + 2] == b"on" && b[j + 2].is_ascii_lowercase() {
            j += 2;
            let start = j;
            while j < n && b[j].is_ascii_lowercase() {
                j += 1;
            }
            if j > start {
                while j < n && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < n && b[j] == b'=' {
                    return true;
                }
            }
        }
    }
    false
}

/// Devuelve los problemas encontrados en un documento HTML.
pub fn audit_html_document(html: &str) -> Vec<String> {
    let mut issues = Vec::new();
    let lower = html.to_ascii_lowercase();

    // <html lang="...">
    match lower.find("<html") {
        Some(pos) => {
            let rest = &html[pos..];
            let end = rest.find('>').map(|e| pos + e).unwrap_or(html.len());
            let tag = &html[pos..end];
            let attrs = attrs_of(tag.trim_start_matches('<').trim_start_matches(|c: char| c.is_ascii_alphabetic()));
            let lang_ok = attrs
                .iter()
                .any(|(k, v)| k == "lang" && v.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false));
            if !lang_ok {
                issues.push("falta el atributo lang no vacío en <html>".to_string());
            }
        }
        None => issues.push("no se encontró la etiqueta <html>".to_string()),
    }

    // <title> con contenido
    let title_ok = match lower.find("<title") {
        Some(pos) => {
            let after_open = lower[pos..].find('>').map(|o| pos + o + 1);
            match after_open {
                Some(start) => match lower[start..].find("</title>") {
                    Some(end) => !html[start..start + end].trim().is_empty(),
                    None => false,
                },
                None => false,
            }
        }
        None => false,
    };
    if !title_ok {
        issues.push("falta <title> con texto".to_string());
    }

    // <meta name="viewport" ...>
    let mut has_viewport = false;
    let mut idx = 0;
    while let Some(rel) = lower[idx..].find("<meta") {
        let pos = idx + rel;
        let end = lower[pos..].find('>').map(|e| pos + e).unwrap_or(lower.len());
        let tag = &lower[pos..end];
        let attrs = attrs_of(tag.trim_start_matches("<meta"));
        if attrs.iter().any(|(k, v)| k == "name" && v.as_deref().map(|s| s.trim() == "viewport").unwrap_or(false)) {
            has_viewport = true;
            break;
        }
        idx = end.max(pos + 1);
    }
    if !has_viewport {
        issues.push("falta <meta name=\"viewport\">".to_string());
    }

    // Imágenes sin alt
    let mut idx = 0;
    let mut img_no_alt = 0;
    while let Some(rel) = lower[idx..].find("<img") {
        let pos = idx + rel;
        let after = pos + 4;
        if after < lower.len() && (lower.as_bytes()[after].is_ascii_alphanumeric() || lower.as_bytes()[after] == b'-') {
            idx = after;
            continue;
        }
        let end = lower[pos..].find('>').map(|e| pos + e).unwrap_or(lower.len());
        let tag = &html[pos..end];
        let attrs = attrs_of(tag.trim_start_matches('<').trim_start_matches("img"));
        if !attrs.iter().any(|(k, _)| k == "alt") {
            img_no_alt += 1;
        }
        idx = end.max(pos + 1);
    }
    if img_no_alt > 0 {
        issues.push(format!("{} imagen(es) <img> sin atributo alt", img_no_alt));
    }

    // <a target="_blank"> sin rel noopener/noreferrer
    let mut idx = 0;
    let mut bad_links = 0;
    while let Some(rel) = lower[idx..].find("<a") {
        let pos = idx + rel;
        let after = pos + 2;
        if after < lower.len() && (lower.as_bytes()[after].is_ascii_alphanumeric() || lower.as_bytes()[after] == b'-') {
            idx = after;
            continue;
        }
        let end = lower[pos..].find('>').map(|e| pos + e).unwrap_or(lower.len());
        let tag = &html[pos..end];
        let attrs = attrs_of(tag.trim_start_matches('<').trim_start_matches("a"));
        let target_blank = attrs
            .iter()
            .any(|(k, v)| k == "target" && v.as_deref().map(|s| s.trim().eq_ignore_ascii_case("_blank")).unwrap_or(false));
        if target_blank {
            let rel_ok = attrs
                .iter()
                .any(|(k, v)| k == "rel" && v.as_deref().map(|s| {
                    let l = s.to_ascii_lowercase();
                    l.contains("noopener") || l.contains("noreferrer")
                }).unwrap_or(false));
            if !rel_ok {
                bad_links += 1;
            }
        }
        idx = end.max(pos + 1);
    }
    if bad_links > 0 {
        issues.push(format!(
            "{} enlace(s) target=\"_blank\" sin rel=\"noopener\" o \"noreferrer\"",
            bad_links
        ));
    }

    // Etiquetas <script>, <a>, etc. con manejadores inline o javascript:
    for tag_name in ["<script", "<img", "<a", "<body", "<button", "<div", "<svg", "<input", "<form"] {
        let mut from = 0;
        while let Some(rel) = lower[from..].find(tag_name) {
            let pos = from + rel;
            let after = pos + tag_name.len();
            if after < lower.len() && (lower.as_bytes()[after].is_ascii_alphanumeric() || lower.as_bytes()[after] == b'-') {
                from = after;
                continue;
            }
            let end = lower[pos..].find('>').map(|e| pos + e).unwrap_or(lower.len());
            let tag_lower = &lower[pos..end];
            let tag_orig = &html[pos..end];
            if has_inline_event(tag_lower) {
                issues.push(format!("manejador de evento inline (on*=) en {}", tag_name));
            }
            let attrs = attrs_of(tag_orig.trim_start_matches('<').trim_start_matches(tag_name.trim_start_matches('<')));
            for (k, v) in attrs {
                if matches!(k.as_str(), "href" | "src" | "action" | "xlink:href") {
                    if let Some(val) = v {
                        let compact: String = val.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
                        if compact.starts_with("javascript:") || compact.starts_with("vbscript:") {
                            issues.push(format!("URI javascript:/vbscript: en atributo {} de {}", k, tag_name));
                        }
                    }
                }
            }
            from = end.max(pos + 1);
        }
    }

    issues.sort();
    issues.dedup();
    issues
}

/// Audita todos los HTML del proyecto y devuelve hallazgos con ruta relativa.
pub fn audit_html_files(target_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_html(target_dir, &mut files);
    let mut findings = Vec::new();
    for file in files {
        let Ok(bytes) = fs::read(&file) else { continue };
        let html = String::from_utf8_lossy(&bytes);
        let rel = file
            .strip_prefix(target_dir)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        for issue in audit_html_document(&html) {
            findings.push(format!("{}: {}", rel, issue));
        }
    }
    findings
}

fn is_external_ref(value: &str) -> bool {
    let v = value.trim();
    let lower = v.to_ascii_lowercase();
    v.is_empty()
        || v.starts_with('#')
        || lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("//")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with("data:")
        || lower.starts_with("javascript:")
        || lower.starts_with("blob:")
        || v.contains("{{")
        || v.contains("<%")
        || v.contains("${")
        || v.contains('%')
}

fn resolve_local_ref(base_dir: &Path, html_file: &Path, reference: &str) -> PathBuf {
    let clean = reference.split(['?', '#']).next().unwrap_or("").trim();
    let path_part = clean.replace('\\', "/");
    let rel = path_part.trim_start_matches('/');
    let mut path = if path_part.starts_with('/') {
        base_dir.join(rel)
    } else {
        html_file.parent().unwrap_or(base_dir).join(rel)
    };
    if reference.split(['?', '#']).next().unwrap_or("").trim().ends_with('/') || rel.is_empty() {
        path = path.join("index.html");
    }
    path
}

/// Comprueba que los enlaces y recursos locales referenciados en HTML existan.
pub fn audit_local_links(target_dir: &Path) -> Vec<String> {
    let root_index = target_dir.join("index.html").is_file();
    let public_index = target_dir.join("public").join("index.html").is_file();
    let base_dir = if root_index || !public_index {
        target_dir.to_path_buf()
    } else {
        target_dir.join("public")
    };
    let mut files = Vec::new();
    collect_html(target_dir, &mut files);
    let mut findings = Vec::new();
    for file in files {
        let Ok(bytes) = fs::read(&file) else { continue };
        let html = String::from_utf8_lossy(&bytes);
        let lower = html.to_ascii_lowercase();
        let mut idx = 0;
        let mut seen: Vec<String> = Vec::new();
        while let Some(rel) = lower[idx..].find('<') {
            let start = idx + rel;
            let Some(gt_rel) = lower[start..].find('>') else { break };
            let end = start + gt_rel;
            let tag_lower = &lower[start..end];
            let tag_orig = &html[start..end];
            let name_end = tag_lower[1..]
                .find(|c: char| c.is_ascii_whitespace() || c == '/')
                .map(|n| 1 + n)
                .unwrap_or(tag_lower.len());
            let attrs = attrs_of(tag_orig[name_end.min(tag_orig.len())..].trim_end_matches('/'));
            for (key, value) in attrs {
                if !matches!(key.as_str(), "src" | "href" | "poster") {
                    continue;
                }
                let Some(value) = value else { continue };
                if is_external_ref(&value) {
                    continue;
                }
                let resolved = resolve_local_ref(&base_dir, &file, &value);
                if !resolved.exists() {
                    let rel_file = file
                        .strip_prefix(target_dir)
                        .unwrap_or(&file)
                        .to_string_lossy()
                        .replace('\\', "/");
                    let msg = format!("{}: referencia local rota \"{}\"", rel_file, value.trim());
                    if !seen.contains(&msg) {
                        seen.push(msg.clone());
                        findings.push(msg);
                    }
                }
            }
            idx = end + 1;
            if idx >= lower.len() {
                break;
            }
        }
    }
    findings.sort();
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enlaces_locales_rotos_se_detectan() {
        let dir = crate::util::make_temp_dir("behemoth-links-").unwrap();
        fs::create_dir_all(dir.join("assets")).unwrap();
        fs::write(dir.join("assets/app.js"), "console.log(1)").unwrap();
        fs::write(
            dir.join("index.html"),
            r#"<!doctype html><html lang="es"><head><title>Demo</title><meta name="viewport" content="width=device-width"><link rel="stylesheet" href="/styles.css"><script src="assets/app.js"></script></head><body><a href="/catalogo/">Catálogo</a><a href="https://example.com">ok</a><img src="assets/falta.png" alt="x"></body></html>"#,
        )
        .unwrap();
        let findings = audit_local_links(&dir);
        let joined = findings.join("\n");
        assert!(joined.contains("styles.css"), "{}", joined);
        assert!(joined.contains("catalogo"), "{}", joined);
        assert!(joined.contains("falta.png"), "{}", joined);
        assert!(!joined.contains("example.com"));
        assert!(!joined.contains("app.js"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn documento_correcto_sin_hallazgos() {
        let html = r#"<!doctype html>
<html lang="es-MX">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Demo</title>
</head>
<body>
  <main id="contenido">
    <h1>Hola</h1>
    <img src="a.png" alt="Descripción">
    <img src="b.png" alt="">
    <a href="https://example.com" target="_blank" rel="noopener noreferrer">Enlace</a>
  </main>
</body>
</html>"#;
        assert!(audit_html_document(html).is_empty(), "{:?}", audit_html_document(html));
    }

    #[test]
    fn documento_con_problemas_los_reporta() {
        let html = r#"<html>
<head><title>  </title></head>
<body onload="alert(1)">
  <img src="a.png">
  <a href="javascript:alert(1)" target="_blank">malo</a>
  <script>alert('inline')</script>
</body>
</html>"#;
        let issues = audit_html_document(html);
        let joined = issues.join("\n");
        assert!(joined.contains("lang"), "{}", joined);
        assert!(joined.contains("title"), "{}", joined);
        assert!(joined.contains("viewport"), "{}", joined);
        assert!(joined.contains("sin atributo alt"), "{}", joined);
        assert!(joined.contains("noopener"), "{}", joined);
        assert!(joined.contains("manejador de evento inline"), "{}", joined);
        assert!(joined.contains("javascript:"), "{}", joined);
    }
}
