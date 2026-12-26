//! Detección automática del stack del proyecto objetivo: Front, Back, Fullstack,
//! sitio estático, librería y lenguajes/frameworks.

use crate::json::Json;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct ProjectInfo {
    /// "front" | "back" | "fullstack" | "static" | "library" | "unknown"
    pub kind: String,
    pub label: String,
    pub languages: Vec<String>,
    pub frameworks: Vec<String>,
    pub dependencies: Vec<String>,
    pub package_name: Option<String>,
    pub package_version: Option<String>,
    pub scripts: Vec<(String, String)>,
    pub has_package_json: bool,
    pub has_node_modules: bool,
    pub has_playwright: bool,
    pub has_src: bool,
    pub has_public: bool,
    pub has_tests_dir: bool,
    pub notes: Vec<String>,
}

impl ProjectInfo {
    pub fn has_script(&self, name: &str) -> bool {
        self.scripts.iter().any(|(k, v)| k == name && !v.trim().is_empty())
    }

    pub fn script(&self, name: &str) -> Option<&str> {
        self.scripts
            .iter()
            .find(|(k, v)| k == name && !v.trim().is_empty())
            .map(|(_, v)| v.as_str())
    }

    pub fn stack_line(&self) -> String {
        let mut parts = Vec::new();
        if !self.frameworks.is_empty() {
            parts.push(self.frameworks.join(" + "));
        }
        if !self.languages.is_empty() {
            parts.push(self.languages.join("/"));
        }
        if parts.is_empty() {
            "sin stack reconocido".to_string()
        } else {
            parts.join(" · ")
        }
    }

    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("kind", Json::s(self.kind.clone())),
            ("label", Json::s(self.label.clone())),
            ("languages", Json::str_arr(&self.languages)),
            ("frameworks", Json::str_arr(&self.frameworks)),
            ("packageName", Json::opt_s(self.package_name.clone())),
            ("hasPlaywright", Json::Bool(self.has_playwright)),
            ("hasNodeModules", Json::Bool(self.has_node_modules)),
            ("scripts", Json::str_arr(&self.scripts.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>())),
            ("notes", Json::str_arr(&self.notes)),
        ])
    }
}

fn read_text(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

fn any_file_with_prefix(dir: &Path, prefix: &str) -> bool {
    let Ok(entries) = fs::read_dir(dir) else { return false };
    entries.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        name.starts_with(prefix) && e.path().is_file()
    })
}

/// Devuelve las dependencias declaradas en package.json como `nombre@versión`
/// (incluye dependencies, devDependencies, peerDependencies y optionalDependencies).
pub fn package_dependency_details(target_dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(text) = read_text(&target_dir.join("package.json")) else { return out };
    let Ok(pkg) = Json::parse(&text) else { return out };
    for key in ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"] {
        if let Some(obj) = pkg.get(key).and_then(Json::as_object) {
            for (name, ver) in obj {
                let v = ver.as_str().unwrap_or("?").to_string();
                out.push((format!("{} ({})", name, key), v));
            }
        }
    }
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

pub fn detect_project(target_dir: &Path) -> ProjectInfo {
    let mut info = ProjectInfo::default();
    let mut deps: Vec<String> = Vec::new();
    let mut front = false;
    let mut backend = false;
    let mut static_site = false;
    let mut library = false;

    info.has_src = target_dir.join("src").is_dir();
    info.has_public = target_dir.join("public").is_dir();
    info.has_tests_dir = target_dir.join("tests").is_dir() || target_dir.join("test").is_dir();
    info.has_node_modules = target_dir.join("node_modules").is_dir();
    info.has_playwright = target_dir.join("node_modules").join("@playwright").join("test").is_dir()
        || target_dir.join("node_modules").join("playwright").is_dir();

    // --- package.json ---
    let pkg_path = target_dir.join("package.json");
    if let Some(text) = read_text(&pkg_path) {
        if let Ok(pkg) = Json::parse(&text) {
            info.has_package_json = true;
            info.languages.push("Node.js".to_string());
            info.package_name = pkg.get("name").and_then(Json::as_str).map(|s| s.to_string());
            info.package_version = pkg.get("version").and_then(Json::as_str).map(|s| s.to_string());
            if let Some(scripts) = pkg.get("scripts").and_then(Json::as_object) {
                for (k, v) in scripts {
                    if let Some(s) = v.as_str() {
                        info.scripts.push((k.clone(), s.to_string()));
                    }
                }
            }
            for key in ["dependencies", "devDependencies", "peerDependencies"] {
                if let Some(obj) = pkg.get(key).and_then(Json::as_object) {
                    for (name, _) in obj {
                        deps.push(name.to_lowercase());
                    }
                }
            }
        } else {
            info.notes
                .push("package.json presente pero no se pudo interpretar como JSON".to_string());
        }
    }

    let has_dep = |name: &str| deps.iter().any(|d| d == name);
    let add_fw = |fw: &mut Vec<String>, name: &str| {
        if let Some(existing) = fw.iter_mut().find(|x| x.as_str() == name) {
            let _ = existing;
        } else {
            fw.push(name.to_string());
        }
    };

    // --- Frameworks Node ---
    if any_file_with_prefix(target_dir, "next.config.") || has_dep("next") {
        add_fw(&mut info.frameworks, "Next.js");
        front = true;
        backend = true;
    }
    if any_file_with_prefix(target_dir, "astro.config.") || has_dep("astro") {
        add_fw(&mut info.frameworks, "Astro");
        front = true;
        backend = true;
    }
    if any_file_with_prefix(target_dir, "vite.config.") || has_dep("vite") {
        add_fw(&mut info.frameworks, "Vite");
        front = true;
    }
    if any_file_with_prefix(target_dir, "nuxt.config.") || has_dep("nuxt") {
        add_fw(&mut info.frameworks, "Nuxt");
        front = true;
        backend = true;
    }
    if has_dep("@angular/core") || any_file_with_prefix(target_dir, "angular.json") {
        add_fw(&mut info.frameworks, "Angular");
        front = true;
    }
    if has_dep("svelte") || any_file_with_prefix(target_dir, "svelte.config.") {
        add_fw(&mut info.frameworks, "Svelte");
        front = true;
    }
    if has_dep("vue") {
        add_fw(&mut info.frameworks, "Vue");
        front = true;
    }
    if has_dep("react") || has_dep("react-dom") {
        add_fw(&mut info.frameworks, "React");
        front = true;
    }
    if has_dep("tailwindcss") {
        add_fw(&mut info.frameworks, "Tailwind CSS");
    }
    if has_dep("express") || has_dep("fastify") || has_dep("koa") || has_dep("hono") || has_dep("@nestjs/core") || has_dep("@hapi/hapi") {
        add_fw(&mut info.frameworks, "Node backend");
        backend = true;
    }
    if info.has_package_json && !front && !backend {
        // Scripts típicos de servidor Node sin framework declarado.
        if let Some(dev) = info.script("dev").or_else(|| info.script("start")) {
            if dev.contains("node ") || dev.contains("tsx") || dev.contains("ts-node") {
                backend = true;
            }
        }
        if info.has_public && target_dir.join("public").join("index.html").is_file() && !info.has_src {
            front = true;
            static_site = true;
            add_fw(&mut info.frameworks, "HTML estático");
        }
        if !front && !backend {
            library = true;
        }
    }

    // --- Detección estática (sin package.json) ---
    let root_index = target_dir.join("index.html").is_file();
    let public_index = target_dir.join("public").join("index.html").is_file();
    if root_index || public_index {
        if !front && !info.has_package_json {
            static_site = true;
            front = true;
            add_fw(&mut info.frameworks, "HTML estático");
        } else if public_index && !front {
            front = true;
            add_fw(&mut info.frameworks, "HTML estático");
        }
    }
    if !info.has_package_json && target_dir.join("playwright.config.ts").is_file() && !front {
        // Proyecto de pruebas E2E puro.
        front = true;
    }

    // --- Otros lenguajes / backends ---
    if target_dir.join("pyproject.toml").is_file()
        || target_dir.join("requirements.txt").is_file()
        || target_dir.join("setup.py").is_file()
        || target_dir.join("manage.py").is_file()
    {
        info.languages.push("Python".to_string());
        backend = true;
        if target_dir.join("manage.py").is_file() {
            add_fw(&mut info.frameworks, "Django");
        } else if target_dir.join("pyproject.toml").is_file() && contains_ci(&read_text(&target_dir.join("pyproject.toml")).unwrap_or_default(), "fastapi") {
            add_fw(&mut info.frameworks, "FastAPI");
        } else if target_dir.join("app.py").is_file() || target_dir.join("main.py").is_file() {
            add_fw(&mut info.frameworks, "Python");
        }
    }
    if target_dir.join("go.mod").is_file() {
        info.languages.push("Go".to_string());
        backend = true;
        add_fw(&mut info.frameworks, "Go");
    }
    if target_dir.join("Cargo.toml").is_file() {
        info.languages.push("Rust".to_string());
        let cargo_txt = read_text(&target_dir.join("Cargo.toml")).unwrap_or_default();
        let is_wasm_front = contains_ci(&cargo_txt, "wasm-bindgen") || contains_ci(&cargo_txt, "yew") || contains_ci(&cargo_txt, "leptos") || contains_ci(&cargo_txt, "dioxus");
        if is_wasm_front {
            add_fw(&mut info.frameworks, "Rust/WASM");
            front = true;
        } else {
            backend = true;
            add_fw(&mut info.frameworks, "Rust");
        }
    }
    if target_dir.join("composer.json").is_file() || target_dir.join("index.php").is_file() {
        info.languages.push("PHP".to_string());
        backend = true;
        add_fw(&mut info.frameworks, "PHP");
    }
    if target_dir.join("pom.xml").is_file() || target_dir.join("build.gradle").is_file() || target_dir.join("build.gradle.kts").is_file() {
        info.languages.push("Java/Kotlin".to_string());
        backend = true;
    }

    // --- Clasificación final ---
    let (kind, label) = if front && backend {
        ("fullstack", "Fullstack (Front + Back)")
    } else if front && static_site {
        ("static", "Front estático (HTML/CSS/JS)")
    } else if front {
        ("front", "Frontend")
    } else if backend {
        ("back", "Backend")
    } else if library {
        ("library", "Librería / paquete")
    } else {
        ("unknown", "Proyecto genérico")
    };
    info.kind = kind.to_string();
    info.label = label.to_string();
    deps.sort();
    deps.dedup();
    info.dependencies = deps;
    if info.languages.is_empty() {
        info.languages.push("Sin lenguaje dominante detectado".to_string());
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_with(files: &[(&str, &str)]) -> std::path::PathBuf {
        let dir = crate::util::make_temp_dir("behemoth-detect-").unwrap();
        for (rel, content) in files {
            let full = dir.join(rel);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(full, content).unwrap();
        }
        dir
    }

    #[test]
    fn detecta_sitio_estatico_sin_package_json() {
        let dir = temp_with(&[("index.html", "<!doctype html><html lang='es'><title>x</title></html>")]);
        let info = detect_project(&dir);
        assert_eq!(info.kind, "static");
        assert!(info.frameworks.iter().any(|f| f.contains("estático")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detecta_next_como_fullstack() {
        let dir = temp_with(&[
            ("package.json", r#"{"name":"mi-web","scripts":{"dev":"next dev","build":"next build"},"dependencies":{"next":"15","react":"19"}}"#),
            ("next.config.ts", "export default {};"),
        ]);
        let info = detect_project(&dir);
        assert_eq!(info.kind, "fullstack");
        assert!(info.frameworks.iter().any(|f| f == "Next.js"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detecta_astro_como_fullstack() {
        let dir = temp_with(&[
            ("package.json", r#"{"name":"mi-sitio","dependencies":{"astro":"5"}}"#),
            ("astro.config.mjs", "export default {};"),
        ]);
        let info = detect_project(&dir);
        assert_eq!(info.kind, "fullstack");
        assert!(info.frameworks.iter().any(|f| f == "Astro"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detecta_python_backend_y_go_y_rust() {
        let py = temp_with(&[("pyproject.toml", "[project]\nname='x'\ndependencies=['fastapi']\n"), ("main.py", "app = 1")]);
        let info = detect_project(&py);
        assert_eq!(info.kind, "back");
        assert!(info.frameworks.iter().any(|f| f == "FastAPI"));
        let _ = fs::remove_dir_all(&py);

        let go = temp_with(&[("go.mod", "module ejemplo\n\ngo 1.22\n")]);
        assert_eq!(detect_project(&go).kind, "back");
        let _ = fs::remove_dir_all(&go);

        let rs = temp_with(&[("Cargo.toml", "[package]\nname='x'\nversion='0.1.0'\n"), ("src/main.rs", "fn main(){}")]);
        let info = detect_project(&rs);
        assert_eq!(info.kind, "back");
        assert!(info.languages.contains(&"Rust".to_string()));
        let _ = fs::remove_dir_all(&rs);
    }

    #[test]
    fn detecta_libreria_node_sin_framework() {
        let dir = temp_with(&[("package.json", r#"{"name":"mi-lib","main":"index.js"}"#), ("index.js", "module.exports = {};")]);
        let info = detect_project(&dir);
        assert_eq!(info.kind, "library");
        assert!(info.has_package_json);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detecta_php_y_java() {
        let php = temp_with(&[("composer.json", "{}"), ("index.php", "<?php echo 'hola';")]);
        let info = detect_project(&php);
        assert_eq!(info.kind, "back");
        assert!(info.languages.contains(&"PHP".to_string()));
        let _ = fs::remove_dir_all(&php);

        let java = temp_with(&[("pom.xml", "<project/>")]);
        let info = detect_project(&java);
        assert_eq!(info.kind, "back");
        assert!(info.languages.contains(&"Java/Kotlin".to_string()));
        let _ = fs::remove_dir_all(&java);
    }
}
