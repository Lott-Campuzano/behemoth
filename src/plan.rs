//! Plan de pruebas de Behemoth: qué se ejecuta, en qué orden, con qué
//! metadatos (qué es, cómo se evalúa y por qué) y qué requisitos necesita.

use crate::detect::ProjectInfo;
use crate::packs::get_pack;
use crate::util::command_exists;
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CwdMode {
    Target,
    Workspace,
}

#[derive(Clone, Debug)]
pub enum Action {
    NativeSupply,
    NativeSecrets,
    NativeHtmlAudit,
    NativeLocalLinks,
    /// Ejecuta un script Node (`.mjs`) propio del proyecto o de un pack incrustado.
    NodeScript {
        rel: String,
        pack: Option<String>,
        cwd: CwdMode,
    },
    /// Ejecuta `node --test` sobre uno o varios archivos de prueba.
    NodeTest {
        files: Vec<String>,
        pack: Option<String>,
    },
    /// Ejecuta Playwright con configuración generada por Behemoth contra un pack.
    PlaywrightPack {
        pack: String,
        test_dir_rel: String,
        specs: Vec<String>,
    },
    /// Ejecuta la configuración de Playwright propia del proyecto.
    PlaywrightOwn,
    /// Comando de proyecto (npm test, cargo test, go test, etc.).
    ProjectCommand {
        program: String,
        args: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Requirement {
    None,
    /// Necesita un servidor HTTP (propio, estático o `--base-url`).
    Server,
    /// Necesita `node_modules/@playwright/test` en el proyecto.
    Playwright,
    ServerAndPlaywright,
    NodeModules,
    DistDir,
    Ffmpeg,
}

#[derive(Clone, Debug)]
pub struct TestItem {
    pub id: String,
    pub name: String,
    pub what: String,
    pub how: String,
    pub why: String,
    pub action: Action,
    pub requirement: Requirement,
    /// Solo se ejecuta con `--full` (pruebas largas o que dependen de red).
    pub requires_full: bool,
    pub timeout_secs: u64,
}

/// Los 13 dominios de calidad y seguridad del programa de Behemoth.
pub const DOMAINS: [&str; 13] = [
    "1. Experiencia de usuario (UX)",
    "2. Calidad de código",
    "3. Mantenimiento",
    "4. Sostenibilidad",
    "5. Escalabilidad",
    "6. Ciberseguridad",
    "7. Phishing",
    "8. Ingeniería social",
    "9. Accesibilidad",
    "10. Usabilidad",
    "11. Arquitectura",
    "12. Resiliencia",
    "13. Caída de servicio y restauración de emergencia",
];

impl TestItem {
    /// Índice (0..13) del dominio principal al que pertenece la prueba.
    pub fn domain_index(&self) -> usize {
        let id = self.id.as_str();
        if matches!(id, "native:supply-chain" | "native:secrets" | "pack:frequencia:security-check" | "pack:frequencia:unit-tests") {
            return 5;
        }
        if matches!(id, "native:html-audit" | "pack:frequencia:e2e-a11y" | "pack:filmix:e2e-a11y")
            || id.contains("presets-wcag-apca")
        {
            return 8;
        }
        if matches!(id, "pack:frequencia:audio-voices-check" | "pack:frequencia:media-benchmark")
            || id.contains("audaz-engine")
            || id.contains("motion")
        {
            return 0;
        }
        if id == "pack:frequencia:load-test" {
            return 4;
        }
        if matches!(id, "pack:frequencia:e2e-customizer" | "pack:filmix:e2e-site-controls" | "project:playwright") {
            return 9;
        }
        if matches!(id, "pack:filmix:check-links" | "pack:filmix:check-media") {
            return 11;
        }
        if id.contains("react-nostalgia") || id.contains("nostalgia-css") || id == "native:structure" {
            return 10;
        }
        if id == "pack:wrench:test" {
            return 2;
        }
        // native:local-links, qa-suite, unit-tests de Filmix, build, validate, tailwind y comandos de proyecto
        1
    }

    pub fn domain_name(&self) -> &'static str {
        DOMAINS[self.domain_index()]
    }

    /// Cuándo se evalúa esta prueba.
    pub fn when_label(&self) -> String {
        if self.requires_full {
            return "Solo con `behemoth -start --full` (prueba larga y/o dependiente de red).".to_string();
        }
        match self.requirement {
            Requirement::None => {
                "En cada ejecución de `behemoth -start` (y al reanudar con `-restart`) cuando el proyecto la requiere."
                    .to_string()
            }
            Requirement::Server => {
                "En cada ejecución cuando Behemoth levanta el servidor (o se indica `--base-url`); si el servidor no está disponible se omite con aviso."
                    .to_string()
            }
            Requirement::Playwright => {
                "En cada ejecución si `@playwright/test` está instalado en node_modules del proyecto.".to_string()
            }
            Requirement::ServerAndPlaywright => {
                "En cada ejecución cuando hay servidor disponible y `@playwright/test` instalado en node_modules."
                    .to_string()
            }
            Requirement::NodeModules => "En cada ejecución si node_modules está instalado en el proyecto.".to_string(),
            Requirement::DistDir => "En cada ejecución si existe dist/ compilado (generado por la compilación previa).".to_string(),
            Requirement::Ffmpeg => "En ejecución con `--full` y ffmpeg disponible en PATH.".to_string(),
        }
    }

    pub fn requirement_label(&self) -> String {
        match &self.requirement {
            Requirement::None => "sin requisitos especiales".to_string(),
            Requirement::Server => "requiere servidor HTTP (se levanta automáticamente o se usa --base-url)".to_string(),
            Requirement::Playwright => "requiere @playwright/test instalado en node_modules".to_string(),
            Requirement::ServerAndPlaywright => {
                "requiere servidor HTTP y @playwright/test instalado en node_modules".to_string()
            }
            Requirement::NodeModules => "requiere node_modules instalado en el proyecto".to_string(),
            Requirement::DistDir => "requiere la carpeta dist/ compilada del proyecto".to_string(),
            Requirement::Ffmpeg => "requiere ffmpeg disponible en PATH".to_string(),
        }
    }
}

pub fn detect_package_manager(target: &Path) -> &'static str {
    if target.join("pnpm-lock.yaml").is_file() {
        "pnpm"
    } else if target.join("yarn.lock").is_file() {
        "yarn"
    } else if target.join("bun.lockb").is_file() || target.join("bun.lock").is_file() {
        "bun"
    } else {
        "npm"
    }
}

/// Construye los argumentos para ejecutar un script de package.json con el gestor indicado.
pub fn pm_run_args(pm: &str, script: &str, extra: &[String]) -> Vec<String> {
    let mut args = vec!["run".to_string(), script.to_string()];
    if !extra.is_empty() {
        if pm == "yarn" {
            args.extend(extra.iter().cloned());
        } else {
            args.push("--".to_string());
            args.extend(extra.iter().cloned());
        }
    }
    args
}

fn has_python_tests(target: &Path) -> bool {
    if target.join("pytest.ini").is_file() || target.join("conftest.py").is_file() {
        return true;
    }
    for dir in ["tests", "test", "."] {
        let Ok(entries) = fs::read_dir(target.join(dir)) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if entry.path().is_file()
                && ((name.starts_with("test_") && name.ends_with(".py"))
                    || name.ends_with("_test.py")
                    || name == "pytest.ini")
            {
                return true;
            }
        }
    }
    false
}

fn python_program() -> &'static str {
    if command_exists("python") {
        "python"
    } else if command_exists("python3") {
        "python3"
    } else {
        "python"
    }
}

fn html_files_present(target: &Path) -> bool {
    fn walk(dir: &Path, depth: usize) -> bool {
        if depth > 4 {
            return false;
        }
        let Ok(entries) = fs::read_dir(dir) else { return false };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if matches!(
                name.as_str(),
                "node_modules" | ".git" | "target" | "dist" | "build" | ".next" | ".astro" | ".behemoth" | "packs"
            ) {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                if walk(&path, depth + 1) {
                    return true;
                }
            } else if name.to_lowercase().ends_with(".html") || name.to_lowercase().ends_with(".htm") {
                return true;
            }
        }
        false
    }
    walk(target, 0)
}

fn has_any_test_file_named(target: &Path, suffix: &str) -> bool {
    let Ok(entries) = fs::read_dir(target) else { return false };
    entries.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        e.path().is_file() && name.ends_with(suffix)
    })
}

fn item(
    id: &str,
    name: &str,
    what: &str,
    how: &str,
    why: &str,
    action: Action,
    requirement: Requirement,
    requires_full: bool,
    timeout_secs: u64,
) -> TestItem {
    TestItem {
        id: id.to_string(),
        name: name.to_string(),
        what: what.to_string(),
        how: how.to_string(),
        why: why.to_string(),
        action,
        requirement,
        requires_full,
        timeout_secs,
    }
}

/// Construye el plan completo y ordenado de pruebas para el proyecto detectado.
pub fn build_plan(target: &Path, info: &ProjectInfo, full: bool) -> Vec<TestItem> {
    let mut plan: Vec<TestItem> = Vec::new();
    let _ = full; // el plan siempre lista todo; `requires_full` decide si se omite en ejecución.

    // ------------------------------------------------------------------
    // 1. Pruebas nativas de Behemoth (siempre)
    // ------------------------------------------------------------------
    plan.push(item(
        "native:supply-chain",
        "Escaneo anti-malware y supply-chain",
        "Busca scripts de instalación peligrosos en package.json (preinstall/install/postinstall/prepare), ejecutables prohibidos, archivos con doble extensión engañosa y polyglots activos (HTML/SVG/PHP/JS) en el proyecto.",
        "Recorre el proyecto objetivo y exige cero hallazgos; cualquier coincidencia se lista y marca la prueba como fallida.",
        "Previene ataques de cadena de suministro, archivos camuflados y ejecución de código no deseado antes de probar o publicar el proyecto.",
        Action::NativeSupply,
        Requirement::None,
        false,
        120,
    ));

    plan.push(item(
        "native:secrets",
        "Secretos expuestos y archivos sensibles",
        "Analiza el código fuente en busca de credenciales de alto riesgo (AWS, GitHub, Stripe, Google, npm, Slack, llaves PEM) y archivos sensibles (.env, .pem, .key, id_rsa, .npmrc con tokens).",
        "Aplica reglas de coincidencia de alta confianza y exige cero hallazgos; ignora tests, fixtures, dependencias y la carpeta .behemoth para evitar falsos positivos.",
        "Evita filtrar secretos reales al repositorio sin generar ruido con cadenas de ejemplo o pruebas.",
        Action::NativeSecrets,
        Requirement::None,
        false,
        120,
    ));

    let front_like = matches!(info.kind.as_str(), "front" | "static" | "fullstack");
    if (front_like || html_files_present(target)) && html_files_present(target) {
        plan.push(item(
            "native:html-audit",
            "Auditoría HTML de accesibilidad y seguridad",
            "Revisa cada archivo HTML del proyecto: idioma, título, viewport, atributos alt, rel=noopener/noreferrer en enlaces _blank, manejadores inline y URIs javascript:/vbscript:.",
            "Analiza el HTML estáticamente y exige cero hallazgos de accesibilidad o seguridad.",
            "Son requisitos mínimos WCAG y de defensa contra XSS que pueden verificarse sin navegador.",
            Action::NativeHtmlAudit,
            Requirement::None,
            false,
            120,
        ));
    }
    let is_static_site = info.kind == "static"
        || (info.kind == "front" && info.frameworks.iter().any(|f| f.contains("estático")));
    if is_static_site && html_files_present(target) {
        plan.push(item(
            "native:local-links",
            "Enlaces y recursos locales del sitio",
            "Comprueba que los recursos y enlaces locales (src, href, poster) referenciados en el HTML existan en el proyecto.",
            "Resuelve cada ruta relativa o absoluta contra la raíz del sitio (o public/) y lista las referencias rotas; exige cero.",
            "Detecta imágenes, hojas de estilo, scripts o páginas faltantes antes de desplegar un sitio estático.",
            Action::NativeLocalLinks,
            Requirement::None,
            false,
            120,
        ));
    }

    // ------------------------------------------------------------------
    // 2. Packs de pruebas incrustados (repositorios del autor)
    // ------------------------------------------------------------------
    if info.packs.iter().any(|p| p == "frequencia") {
        add_frequencia_pack(&mut plan, target, info);
    }
    if info.packs.iter().any(|p| p == "filmix") {
        add_filmix_pack(&mut plan, target, info);
    }
    if info.packs.iter().any(|p| p == "nostalgia-ui") {
        add_nostalgia_ui_pack(&mut plan, target);
    }
    if info.packs.iter().any(|p| p == "wrench") {
        add_wrench_pack(&mut plan, target);
    }

    // ------------------------------------------------------------------
    // 3. Pruebas propias del proyecto según su stack
    // ------------------------------------------------------------------
    let has_pack = !info.packs.is_empty();
    let pm = detect_package_manager(target);
    let is_behemoth = info.package_name.as_deref() == Some("@lott-campuzano/behemoth");

    if info.has_package_json {
        if let Some(test_script) = info.script("test") {
            let meaningful = !test_script.trim().is_empty()
                && !test_script.contains("no test specified")
                && test_script.trim() != "echo \"Error: no test specified\" && exit 1";
            if meaningful && (!has_pack || is_behemoth) {
                let args = if pm == "npm" {
                    vec!["test".to_string()]
                } else {
                    vec!["run".to_string(), "test".to_string()]
                };
                plan.push(item(
                    "project:npm-test",
                    "Pruebas del proyecto (script `test`)",
                    &format!(
                        "Ejecuta la suite de pruebas declarada por el proyecto en package.json: `{}`.",
                        test_script
                    ),
                    &format!(
                        "Ejecuta `{} {}` y exige exit code 0.",
                        pm,
                        args.join(" ")
                    ),
                    "Es la suite oficial del propio proyecto; Behemoth la respeta y la ejecuta tal como la definió el equipo.",
                    Action::ProjectCommand {
                        program: pm.to_string(),
                        args,
                    },
                    Requirement::None,
                    false,
                    900,
                ));
            }
        }
    }

    if target.join("Cargo.toml").is_file() {
        let is_wasm = info.frameworks.iter().any(|f| f.contains("WASM"));
        if !is_wasm {
            plan.push(item(
                "project:cargo-test",
                "Pruebas de Rust (cargo test)",
                "Compila y ejecuta todas las pruebas unitarias y de integración del proyecto Rust.",
                "Ejecuta `cargo test` en la raíz del proyecto y exige exit code 0.",
                "Es el estándar nativo de pruebas de Rust e incluye pruebas unitarias, de integración y de documentación.",
                Action::ProjectCommand {
                    program: "cargo".to_string(),
                    args: vec!["test".to_string()],
                },
                Requirement::None,
                false,
                1200,
            ));
        }
    }

    if target.join("go.mod").is_file() {
        plan.push(item(
            "project:go-test",
            "Pruebas de Go (go test ./...)",
            "Ejecuta todas las pruebas de todos los paquetes del módulo Go.",
            "Ejecuta `go test ./...` y exige exit code 0.",
            "Es el comando estándar de pruebas de Go y cubre todos los paquetes del módulo.",
            Action::ProjectCommand {
                program: "go".to_string(),
                args: vec!["test".to_string(), "./...".to_string()],
            },
            Requirement::None,
            false,
            900,
        ));
    }

    if has_python_tests(target) {
        let py = python_program();
        plan.push(item(
            "project:pytest",
            "Pruebas de Python (pytest)",
            "Descubre y ejecuta las pruebas de Python del proyecto (archivos test_*.py / *_test.py y configuración de pytest).",
            "Ejecuta `python -m pytest -q` y exige exit code 0.",
            "pytest es el runner estándar de facto en Python y报告a con precisión qué prueba falló.",
            Action::ProjectCommand {
                program: py.to_string(),
                args: vec!["-m".to_string(), "pytest".to_string(), "-q".to_string()],
            },
            Requirement::None,
            false,
            900,
        ));
    }

    if target.join("composer.json").is_file() || target.join("phpunit.xml").is_file() || target.join("phpunit.xml.dist").is_file() {
        let phpunit_local = target.join("vendor").join("bin").join("phpunit");
        let program = if phpunit_local.is_file() {
            "php".to_string()
        } else {
            "phpunit".to_string()
        };
        let mut args: Vec<String> = Vec::new();
        if program == "php" {
            args.push("vendor/bin/phpunit".to_string());
        }
        plan.push(item(
            "project:phpunit",
            "Pruebas de PHP (PHPUnit)",
            "Ejecuta la suite de pruebas PHPUnit del proyecto.",
            "Ejecuta `phpunit` (o `php vendor/bin/phpunit`) y exige exit code 0.",
            "PHPUnit es el estándar de pruebas unitarias en PHP.",
            Action::ProjectCommand { program, args },
            Requirement::None,
            false,
            900,
        ));
    }

    if target.join("pom.xml").is_file() && command_exists("mvn") {
        plan.push(item(
            "project:maven-test",
            "Pruebas de Java (Maven)",
            "Ejecuta las pruebas del proyecto Maven.",
            "Ejecuta `mvn -q test` y exige exit code 0.",
            "Maven ejecuta la fase de pruebas configurada en el proyecto Java.",
            Action::ProjectCommand {
                program: "mvn".to_string(),
                args: vec!["-q".to_string(), "test".to_string()],
            },
            Requirement::None,
            false,
            1200,
        ));
    }
    let gradlew = if cfg!(windows) { "gradlew.bat" } else { "gradlew" };
    if target.join("build.gradle").is_file() || target.join("build.gradle.kts").is_file() {
        if target.join(gradlew).is_file() {
            plan.push(item(
                "project:gradle-test",
                "Pruebas de Java/Kotlin (Gradle)",
                "Ejecuta las pruebas del proyecto Gradle mediante su wrapper.",
                "Ejecuta `./gradlew test` (o `gradlew.bat test`) y exige exit code 0.",
                "El wrapper fija la versión de Gradle y ejecuta la tarea estándar de pruebas.",
                Action::ProjectCommand {
                    program: gradlew.to_string(),
                    args: vec!["test".to_string()],
                },
                Requirement::None,
                false,
                1200,
            ));
        }
    }

    // Playwright propio del proyecto (solo si no es un pack con sus propios specs).
    let pack_has_pw = info.packs.iter().any(|p| p == "frequencia" || p == "filmix");
    if !pack_has_pw && info.has_playwright {
        let own_config = ["playwright.config.ts", "playwright.config.js", "playwright.config.mjs", "playwright.config.cjs"]
            .iter()
            .map(|f| target.join(f))
            .find(|p| p.is_file());
        if own_config.is_some() {
            let needs_server = own_config
                .as_ref()
                .and_then(|p| fs::read_to_string(p).ok())
                .map(|t| !t.contains("webServer"))
                .unwrap_or(false);
            plan.push(item(
                "project:playwright",
                "Pruebas E2E propias del proyecto (Playwright)",
                "Ejecuta las pruebas de extremo a extremo definidas por el proyecto con su propia configuración de Playwright.",
                "Ejecuta el CLI de Playwright con la configuración del proyecto y exige exit code 0.",
                "Valida la interfaz y los flujos reales en un navegador usando la configuración que el equipo ya definió.",
                Action::PlaywrightOwn,
                if needs_server { Requirement::ServerAndPlaywright } else { Requirement::Playwright },
                false,
                1200,
            ));
        }
    }

    // Si no hubo ninguna prueba específica, dejar constancia con una prueba nativa de estructura.
    if plan.is_empty() {
        plan.push(item(
            "native:structure",
            "Comprobación básica de estructura",
            "Verifica que el proyecto tenga archivos legibles y estructura mínima.",
            "Comprueba que la carpeta objetivo exista y no esté vacía.",
            "Permite dar un diagnóstico útil incluso cuando no se reconoce un stack con pruebas.",
            Action::NativeSupply,
            Requirement::None,
            false,
            60,
        ));
    }

    plan
}

fn add_frequencia_pack(plan: &mut Vec<TestItem>, target: &Path, info: &ProjectInfo) {
    let _ = info;
    let own = |rel: &str| target.join(rel).is_file();

    plan.push(item(
        "pack:frequencia:qa-suite",
        "La Freqüencia — Suite QA ISO/IEC 25010 y 27001 (13 dominios)",
        "Audita 13 dominios de calidad y seguridad de La Freqüencia: UX, calidad de código, mantenimiento, sostenibilidad, escalabilidad, ciberseguridad, phishing, ingeniería social, accesibilidad, usabilidad, arquitectura, resiliencia y recuperación.",
        "Ejecuta `scripts/qa-suite.mjs` (el propio del proyecto si existe o el incrustado en Behemoth) y exige exit code 0 con los 13 dominios aprobados.",
        "Alinea la release con ISO/IEC 25010 e ISO/IEC 27001 y bloquea el pase a producción si cualquier dominio falla.",
        Action::NodeScript {
            rel: "scripts/qa-suite.mjs".to_string(),
            pack: Some("frequencia".to_string()),
            cwd: CwdMode::Target,
        },
        Requirement::None,
        false,
        900,
    ));

    plan.push(item(
        "pack:frequencia:unit-tests",
        "La Freqüencia — Pruebas unitarias de seguridad y negocio",
        "16 grupos de pruebas unitarias: sanitización anti-XSS/BiDi/path traversal, anti-phishing, filtro familiar, locutores, empalme MP3, circuit breaker, anti-SSRF, WAV, magic bytes, privacidad, programación 24/7, sesiones, R2 SigV4, Nostalgia UI (20 presets y 52 paletas), seguridad espacial y UI de ingesta.",
        "Ejecuta `scripts/unit-tests.mjs` (propio o incrustado) y exige exit code 0.",
        "Protege funciones críticas de seguridad y negocio con aserciones reproducibles sin navegador.",
        Action::NodeScript {
            rel: "scripts/unit-tests.mjs".to_string(),
            pack: Some("frequencia".to_string()),
            cwd: CwdMode::Target,
        },
        Requirement::None,
        false,
        600,
    ));

    plan.push(item(
        "pack:frequencia:security-check",
        "La Freqüencia — Seguridad HTTP en ejecución",
        "Prueba HTTP real: cabeceras de seguridad, 401 en /api/admin/*, protección CSRF, validación Zod en formularios públicos, honeypot silencioso y salud de /api/health sin secretos.",
        "Lanza peticiones contra el servidor levantado (o indicado con --base-url) y exige exit code 0 en todas las comprobaciones de `scripts/security-check.mjs`.",
        "Verifica controles de seguridad en ejecución, no solo leyendo el código fuente.",
        Action::NodeScript {
            rel: "scripts/security-check.mjs".to_string(),
            pack: Some("frequencia".to_string()),
            cwd: CwdMode::Target,
        },
        Requirement::Server,
        false,
        300,
    ));

    plan.push(item(
        "pack:frequencia:audio-voices-check",
        "La Freqüencia — Prueba de voces de locutores (audio real)",
        "Pide una frase a cada una de las 4 voces de locutores, valida el MP3 (44.1 kHz, frames, duración) y empalma pares de voces sin perder frames.",
        "Ejecuta `scripts/audio-voices-check.mjs`; sin ELEVENLABS_API_KEY el propio script la omite con aviso y exit code 0.",
        "Comprueba que las transiciones de voz no suenen rotas ni con efecto de ardilla; depende de un servicio externo con clave.",
        Action::NodeScript {
            rel: "scripts/audio-voices-check.mjs".to_string(),
            pack: Some("frequencia".to_string()),
            cwd: CwdMode::Target,
        },
        Requirement::None,
        false,
        600,
    ));

    plan.push(item(
        "pack:frequencia:load-test",
        "La Freqüencia — Prueba de carga concurrente",
        "Simula oyentes concurrentes contra `/`, `/artistas`, `/api/queue`, `/api/now-playing` y `/api/health`.",
        "Ejecuta `scripts/load-test.mjs` contra el servidor levantado (o --base-url) y exige exit code 0 con la tasa de error aceptable del script.",
        "Mide latencia y estabilidad bajo tráfico concurrente antes de publicar.",
        Action::NodeScript {
            rel: "scripts/load-test.mjs".to_string(),
            pack: Some("frequencia".to_string()),
            cwd: CwdMode::Target,
        },
        Requirement::Server,
        false,
        600,
    ));

    plan.push(item(
        "pack:frequencia:media-benchmark",
        "La Freqüencia — Benchmark multimedia <800 ms",
        "Benchmark real de audio y portadas: WAV 80 MB a OPUS/HLS, PNG 5 MB a WebP, enlace público de GitHub y Google Drive, con arranque menor a 800 ms en 4G simulado.",
        "Ejecuta `scripts/media-benchmark.mjs`; requiere ffmpeg y solo se ejecuta con `--full` por ser costoso y depender de red.",
        "Valida con medios reales el objetivo de experiencia de carga menor a 800 ms.",
        Action::NodeScript {
            rel: "scripts/media-benchmark.mjs".to_string(),
            pack: Some("frequencia".to_string()),
            cwd: CwdMode::Target,
        },
        Requirement::Ffmpeg,
        true,
        1800,
    ));

    // E2E Playwright (specs incrustados; se materializan en el workspace del pack).
    plan.push(item(
        "pack:frequencia:e2e-customizer",
        "La Freqüencia — E2E de controles globales y personalización",
        "Recorre en navegador real los controles globales de personalización (opacidad, radios, presets de fuente, temas y persistencia) en escritorio, tablet y móvil.",
        "Ejecuta `customizer-globals.spec.ts` con Playwright contra el servidor levantado (o --base-url) en 3 viewports y exige que todas las aserciones pasen.",
        "Los controles visuales y de persistencia solo pueden validarse renderizando la aplicación en un navegador real.",
        Action::PlaywrightPack {
            pack: "frequencia".to_string(),
            test_dir_rel: "tests".to_string(),
            specs: vec!["customizer-globals.spec.ts".to_string()],
        },
        Requirement::ServerAndPlaywright,
        false,
        1200,
    ));

    plan.push(item(
        "pack:frequencia:e2e-a11y",
        "La Freqüencia — E2E de accesibilidad y contraste dual (WCAG 2.1 + APCA)",
        "Mide en el navegador el contraste real de la interfaz con WCAG 2.1 AA (>= 4.5:1) y APCA (|Lc| >= 60), y revisa accesibilidad de la interfaz.",
        "Ejecuta `a11y-contrast.spec.ts` con Playwright contra el servidor levantado (o --base-url) y exige que todas las aserciones pasen.",
        "El contraste efectivo depende de los estilos computados en el navegador y no puede verificarse solo leyendo el CSS.",
        Action::PlaywrightPack {
            pack: "frequencia".to_string(),
            test_dir_rel: "tests".to_string(),
            specs: vec!["a11y-contrast.spec.ts".to_string()],
        },
        Requirement::ServerAndPlaywright,
        false,
        1200,
    ));

    // Si el proyecto no tiene ya los scripts, se avisa en las notas mediante explore.
    let _ = own;
}

fn add_filmix_pack(plan: &mut Vec<TestItem>, target: &Path, info: &ProjectInfo) {
    let pm = detect_package_manager(target);
    if info.has_script("build") {
        let build_script = info.script("build").unwrap_or("").to_string();
        plan.push(item(
            "pack:filmix:build",
            "Filmix — Compilación y validación del sitio Astro (`build`)",
            &format!(
                "Ejecuta el script `build` del proyecto ({}), que valida el catálogo y compila el sitio en dist/.",
                build_script
            ),
            &format!(
                "Ejecuta `{} {}` y exige exit code 0; sin node_modules se omite con aviso.",
                pm,
                pm_run_args(pm, "build", &[]).join(" ")
            ),
            "La suite QA y las pruebas E2E de Filmix necesitan el sitio compilado y el catálogo validado.",
            Action::ProjectCommand {
                program: pm.to_string(),
                args: pm_run_args(pm, "build", &[]),
            },
            Requirement::NodeModules,
            false,
            900,
        ));
    }

    plan.push(item(
        "pack:filmix:qa-suite",
        "Filmix — Suite QA ISO/IEC 25010 y 27001 (13 dominios)",
        "13 dominios de calidad y seguridad adaptados a FLMX: calidad de código, seguridad, accesibilidad, rendimiento, catálogo, licencias y coherencia del sitio.",
        "Ejecuta `scripts/qa-suite.mjs` (propio o incrustado) y exige exit code 0; requiere dist/ compilado.",
        "Es la compuerta de calidad y seguridad de Filmix antes de publicar.",
        Action::NodeScript {
            rel: "scripts/qa-suite.mjs".to_string(),
            pack: Some("filmix".to_string()),
            cwd: CwdMode::Workspace,
        },
        Requirement::DistDir,
        false,
        900,
    ));

    plan.push(item(
        "pack:filmix:unit-tests",
        "Filmix — Pruebas unitarias de negocio, catálogo y seguridad",
        "Valida catálogo, licencias, permisos, enlaces y reglas de negocio de FLMX sin red ni navegador.",
        "Ejecuta `scripts/unit-tests.mjs` (propio o incrustado) y exige exit code 0.",
        "Protege la integridad del catálogo y de las licencias con aserciones rápidas y deterministas.",
        Action::NodeScript {
            rel: "scripts/unit-tests.mjs".to_string(),
            pack: Some("filmix".to_string()),
            cwd: CwdMode::Workspace,
        },
        Requirement::None,
        false,
        300,
    ));

    plan.push(item(
        "pack:filmix:validate",
        "Filmix — Validación del catálogo (`tools/validate.mjs`)",
        "Valida esquema, licencias, archivos locales, medios y registro de permisos del catálogo de FLMX.",
        "Ejecuta `tools/validate.mjs --quiet` (propio o incrustado) y exige exit code 0.",
        "Evita publicar fichas con licencias dudosas, rutas inválidas o medios fuera de límite.",
        Action::NodeScript {
            rel: "tools/validate.mjs".to_string(),
            pack: Some("filmix".to_string()),
            cwd: CwdMode::Workspace,
        },
        Requirement::None,
        false,
        300,
    ));

    plan.push(item(
        "pack:filmix:check-links",
        "Filmix — Comprobación de enlaces del catálogo",
        "Revisa las páginas oficiales y enlaces de cada ficha del catálogo (HTTP seguro, sin acortadores ni binarios directos).",
        "Ejecuta `tools/check-links.mjs`; requiere red y solo se ejecuta con `--full`.",
        "Los enlaces externos cambian con el tiempo; se aísla en modo completo para no volver frágil la ejecución normal.",
        Action::NodeScript {
            rel: "tools/check-links.mjs".to_string(),
            pack: Some("filmix".to_string()),
            cwd: CwdMode::Workspace,
        },
        Requirement::None,
        true,
        900,
    ));

    plan.push(item(
        "pack:filmix:check-media",
        "Filmix — Comprobación de medios del catálogo",
        "Revisa pósters y muestras de video/audio del catálogo mediante peticiones HTTP Range.",
        "Ejecuta `tools/check-media.mjs`; requiere red y solo se ejecuta con `--full`.",
        "Detecta medios caídos o con tipo MIME incorrecto; se aísla en modo completo por depender de red.",
        Action::NodeScript {
            rel: "tools/check-media.mjs".to_string(),
            pack: Some("filmix".to_string()),
            cwd: CwdMode::Workspace,
        },
        Requirement::None,
        true,
        900,
    ));

    plan.push(item(
        "pack:filmix:e2e-a11y",
        "Filmix — E2E de accesibilidad y contraste dual (WCAG 2.1 + APCA)",
        "Mide el contraste real en el navegador para los roles de texto primario, secundario y UI de FLMX en 3 viewports (1440, 768, 375).",
        "Ejecuta `tests/e2e/a11y-contrast.spec.ts` con Playwright contra el servidor levantado (o --base-url) y exige que todas las aserciones pasen.",
        "El contraste efectivo depende de los estilos computados en el navegador y del diseño responsivo.",
        Action::PlaywrightPack {
            pack: "filmix".to_string(),
            test_dir_rel: "tests/e2e".to_string(),
            specs: vec!["a11y-contrast.spec.ts".to_string()],
        },
        Requirement::ServerAndPlaywright,
        false,
        1200,
    ));

    plan.push(item(
        "pack:filmix:e2e-site-controls",
        "Filmix — E2E de navegación y controles del sitio",
        "Recorre en navegador real la navegación, el catálogo, la búsqueda/filtros y los controles del sitio FLMX en 3 viewports.",
        "Ejecuta `tests/e2e/site-controls.spec.ts` con Playwright contra el servidor levantado (o --base-url) y exige que todas las aserciones pasen.",
        "Los flujos de navegación y controles interactivos solo pueden validarse en un navegador real.",
        Action::PlaywrightPack {
            pack: "filmix".to_string(),
            test_dir_rel: "tests/e2e".to_string(),
            specs: vec!["site-controls.spec.ts".to_string()],
        },
        Requirement::ServerAndPlaywright,
        false,
        1200,
    ));
}

fn add_nostalgia_ui_pack(plan: &mut Vec<TestItem>, target: &Path) {
    let items: [(&str, &str, &str, &str, &str); 6] = [
        (
            "tests/presets-wcag-apca.test.ts",
            "Nostalgia UI — Presets, paletas WCAG/APCA y motores Fractal/Bokeh/Serifa",
            "Valida 30 presets canónicos, 60 paletas (claro/oscuro) contra WCAG 2.1 AA (>=4.5:1) y APCA (|Lc|>=60), modo Pigmento, 24 tipos de cristal Fractal, 7 modos Bokeh, selector Serifa y ausencia de Helvetica.",
            "Ejecuta `node --test tests/presets-wcag-apca.test.ts` (propio o incrustado) y exige exit code 0.",
            "Garantiza que el sistema de diseño cumpla accesibilidad y trazabilidad antes de publicarse.",
        ),
        (
            "tests/audaz-engine.test.ts",
            "Nostalgia UI — Motor de animaciones Audaz",
            "Comprueba créditos MIT, cero dependencia de framer-motion, física de resortes, valores reactivos, expansión de keyframes, gestos, arrastre elástico, FLIP, presencia y prefers-reduced-motion.",
            "Ejecuta `node --test tests/audaz-engine.test.ts` y exige exit code 0.",
            "El motor de animaciones es propio y debe mantener el contrato físico y de accesibilidad.",
        ),
        (
            "tests/tailwind-engine.test.ts",
            "Nostalgia UI — Motor Tailwind",
            "Valida compilación de clases y utilidades, directivas @apply, extracción de candidatos, tema por defecto y preflight CSS.",
            "Ejecuta `node --test tests/tailwind-engine.test.ts` y exige exit code 0.",
            "El motor Tailwind propio debe producir CSS correcto sin depender de un build externo.",
        ),
        (
            "packages/react-nostalgia/tests/react-nostalgia.test.ts",
            "Nostalgia UI — Contrato de react-nostalgia",
            "Verifica los 5 hooks, 13 componentes, soporte de estados y variables --ui-opacity/--ui-radius/--ui-radius-media, así como el aislamiento de versionado.",
            "Ejecuta `node --test packages/react-nostalgia/tests/react-nostalgia.test.ts` y exige exit code 0.",
            "Los paquetes publicados deben conservar su API pública y su aislamiento respecto a La Freqüencia.",
        ),
        (
            "packages/nostalgia-css/tests/nostalgia-css.test.mjs",
            "Nostalgia UI — Runtime CSS (engines, Tailwind y contraste)",
            "Prueba el runtime CSS: catálogo de presets, motores, Tailwind, contraste WCAG/APCA y utilidades públicas.",
            "Ejecuta `node --test packages/nostalgia-css/tests/nostalgia-css.test.mjs` y exige exit code 0.",
            "El paquete CSS es consumido por aplicaciones externas y su runtime debe permanecer estable.",
        ),
        (
            "packages/nostalgia-css/tests/motion.test.mjs",
            "Nostalgia UI — Animaciones y gestos de nostalgia-css",
            "Prueba easings, resortes, controles de animación, construcción de transforms, gestos y arrastre.",
            "Ejecuta `node --test packages/nostalgia-css/tests/motion.test.mjs` y exige exit code 0.",
            "Las animaciones son parte de la experiencia del paquete y requieren contrato verificable.",
        ),
    ];
    for (file, name, what, how, why) in items {
        let id = format!("pack:nostalgia-ui:{}", file.replace('/', ":").replace('.', "-"));
        let _ = target;
        plan.push(item(
            &id,
            name,
            what,
            how,
            why,
            Action::NodeTest {
                files: vec![file.to_string()],
                pack: Some("nostalgia-ui".to_string()),
            },
            Requirement::None,
            false,
            300,
        ));
    }
}

fn add_wrench_pack(plan: &mut Vec<TestItem>, target: &Path) {
    let _ = target;
    plan.push(item(
        "pack:wrench:test",
        "Wrench — Instalador, doctor y normalización de stack",
        "Valida el schema y las 5 recetas auditadas (nostalgia, behemoth, mini-cloud, openmax, oc-1-studio), las ramas reales, el selector React vs vanilla, el dry-run sin efectos laterales y el aislamiento de versionado.",
        "Ejecuta `node --test tests/wrench.test.ts` (propio o incrustado) y exige exit code 0.",
        "Garantiza que el instalador no toque archivos ni ramas incorrectas en los proyectos de destino.",
        Action::NodeTest {
            files: vec!["tests/wrench.test.ts".to_string()],
            pack: Some("wrench".to_string()),
        },
        Requirement::None,
        false,
        300,
    ));
}

/// Genera la configuración de Playwright (CommonJS) usada para los specs de los packs.
pub fn playwright_config_js(test_dir: &Path, output_dir: &Path) -> String {
    let test_dir = test_dir.to_string_lossy().replace('\\', "/");
    let output_dir = output_dir.to_string_lossy().replace('\\', "/");
    let escape = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ");
    format!(
        r#"// Generado automáticamente por Behemoth. No editar a mano.
const fs = require("node:fs");
const {{ defineConfig, devices, chromium }} = require("@playwright/test");

const baseURL = process.env.BEHEMOTH_BASE_URL || process.env.BASE_URL || "http://127.0.0.1:3000";

function resolveExecutablePath() {{
  if (process.env.PLAYWRIGHT_EXECUTABLE_PATH) return process.env.PLAYWRIGHT_EXECUTABLE_PATH;
  try {{
    if (fs.existsSync(chromium.executablePath())) return undefined;
  }} catch {{}}
  const candidates = [
    "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  ];
  return candidates.find((p) => fs.existsSync(p));
}}

const executablePath = resolveExecutablePath();

module.exports = defineConfig({{
  testDir: "{test_dir}",
  testMatch: /.*\.spec\.ts$/,
  timeout: 60000,
  expect: {{ timeout: 10000 }},
  fullyParallel: false,
  workers: 1,
  retries: 0,
  reporter: [["list"]],
  outputDir: "{output_dir}",
  use: {{
    baseURL,
    trace: "off",
    screenshot: "only-on-failure",
    launchOptions: executablePath ? {{ executablePath }} : undefined,
  }},
  projects: [
    {{
      name: "desktop-1440",
      use: {{ ...devices["Desktop Chrome"], viewport: {{ width: 1440, height: 900 }} }},
    }},
    {{
      name: "tablet-768",
      use: {{ ...devices["Desktop Chrome"], viewport: {{ width: 768, height: 1024 }} }},
    }},
    {{
      name: "mobile-375",
      use: {{ ...devices["Pixel 7"], viewport: {{ width: 375, height: 812 }} }},
    }},
  ],
}});
"#,
        test_dir = escape(&test_dir),
        output_dir = escape(&output_dir)
    )
}

/// Descripción legible de una acción para logs y reportes.
pub fn describe_action(action: &Action) -> String {
    match action {
        Action::NativeSupply => "escaneo anti-malware y supply-chain nativo de Behemoth".to_string(),
        Action::NativeSecrets => "escaneo de secretos y archivos sensibles nativo de Behemoth".to_string(),
        Action::NativeHtmlAudit => "auditoría HTML estática nativa de Behemoth".to_string(),
        Action::NativeLocalLinks => "comprobación de enlaces locales nativa de Behemoth".to_string(),
        Action::NodeScript { rel, .. } => format!("script Node `{}`", rel),
        Action::NodeTest { files, .. } => format!("`node --test {}`", files.join(" ")),
        Action::PlaywrightPack { pack, specs, .. } => format!(
            "Playwright (pack {}) specs: {}",
            pack,
            if specs.is_empty() { "(todos)".to_string() } else { specs.join(", ") }
        ),
        Action::PlaywrightOwn => "Playwright con la configuración propia del proyecto".to_string(),
        Action::ProjectCommand { program, args } => {
            if args.is_empty() {
                format!("`{}`", program)
            } else {
                format!("`{} {}`", program, args.join(" "))
            }
        }
    }
}

/// Comprueba si un pack tiene archivos incrustados (para mostrar en `-explore`).
pub fn pack_summary(id: &str) -> Option<(String, usize)> {
    get_pack(id).map(|p| (p.title.to_string(), p.files.len()))
}

/// Entrada del catálogo completo de pruebas para `behemoth -program`.
#[derive(Clone, Debug)]
pub struct ProgramItem {
    pub id: String,
    pub domain: usize,
    pub name: String,
    pub what: String,
    pub how: String,
    pub when: String,
    pub why: String,
    pub extra: String,
}

fn program_item(
    id: &str,
    domain: usize,
    name: &str,
    what: &str,
    how: &str,
    when: &str,
    why: &str,
    extra: &str,
) -> ProgramItem {
    ProgramItem {
        id: id.to_string(),
        domain,
        name: name.to_string(),
        what: what.to_string(),
        how: how.to_string(),
        when: when.to_string(),
        why: why.to_string(),
        extra: extra.to_string(),
    }
}

/// Catálogo completo de todas las pruebas que Behemoth puede ejecutar,
/// clasificadas en los 13 dominios actuales de calidad y seguridad.
pub fn program_catalog() -> Vec<ProgramItem> {
    let mut info = ProjectInfo::default();
    info.kind = "fullstack".to_string();
    info.label = "Catálogo completo".to_string();
    info.packs = vec![
        "frequencia".to_string(),
        "filmix".to_string(),
        "nostalgia-ui".to_string(),
        "wrench".to_string(),
    ];
    info.scripts = vec![("build".to_string(), "astro build".to_string())];
    info.has_package_json = false;
    let synthetic_target = Path::new("__behemoth_program_catalog__");
    let plan = build_plan(synthetic_target, &info, true);

    let mut items: Vec<ProgramItem> = plan
        .iter()
        .map(|t| ProgramItem {
            id: t.id.clone(),
            domain: t.domain_index(),
            name: t.name.clone(),
            what: t.what.clone(),
            how: t.how.clone(),
            when: t.when_label(),
            why: t.why.clone(),
            extra: format!(
                "Dominio: {}. Requisito: {}. Tiempo máximo: {} s.",
                t.domain_name(),
                t.requirement_label(),
                t.timeout_secs
            ),
        })
        .collect();

    // Pruebas genéricas de proyecto (se activan según el stack detectado).
    let generic = [
        (
            "project:npm-test",
            1,
            "Pruebas del proyecto Node.js (script `test`)",
            "Ejecuta la suite de pruebas declarada por el proyecto en package.json (Jest, Vitest, node --test, etc.).",
            "Ejecuta el script `test` con el gestor de paquetes detectado (npm/pnpm/yarn/bun) y exige exit code 0.",
            "En cada ejecución cuando el proyecto tiene package.json con un script `test` real y no pertenece a un pack ya cubierto.",
            "Es la suite oficial del proyecto; Behemoth la respeta tal como la definió el equipo.",
        ),
        (
            "project:cargo-test",
            1,
            "Pruebas de Rust (`cargo test`)",
            "Compila y ejecuta todas las pruebas unitarias, de integración y de documentación del proyecto Rust.",
            "Ejecuta `cargo test` en la raíz del proyecto y exige exit code 0.",
            "En cada ejecución cuando existe Cargo.toml (y no es un proyecto Rust/WASM de frontend).",
            "Es el estándar nativo de pruebas de Rust y cubre todos los objetivos del paquete.",
        ),
        (
            "project:go-test",
            1,
            "Pruebas de Go (`go test ./...`)",
            "Ejecuta todas las pruebas de todos los paquetes del módulo Go.",
            "Ejecuta `go test ./...` y exige exit code 0.",
            "En cada ejecución cuando existe go.mod.",
            "Es el comando estándar de pruebas de Go y cubre todos los paquetes del módulo.",
        ),
        (
            "project:pytest",
            1,
            "Pruebas de Python (pytest)",
            "Descubre y ejecuta las pruebas de Python del proyecto (test_*.py, *_test.py, pytest.ini, conftest.py).",
            "Ejecuta `python -m pytest -q` y exige exit code 0.",
            "En cada ejecución cuando el proyecto tiene archivos o configuración de pruebas de Python.",
            "pytest es el runner estándar de facto en Python y reporta con precisión qué prueba falló.",
        ),
        (
            "project:phpunit",
            1,
            "Pruebas de PHP (PHPUnit)",
            "Ejecuta la suite de pruebas PHPUnit del proyecto.",
            "Ejecuta `phpunit` (o `php vendor/bin/phpunit`) y exige exit code 0.",
            "En cada ejecución cuando existe composer.json, phpunit.xml o phpunit.xml.dist.",
            "PHPUnit es el estándar de pruebas unitarias en PHP.",
        ),
        (
            "project:maven-test",
            1,
            "Pruebas de Java (Maven)",
            "Ejecuta las pruebas del proyecto Maven.",
            "Ejecuta `mvn -q test` y exige exit code 0.",
            "En cada ejecución cuando existe pom.xml y Maven está disponible.",
            "Maven ejecuta la fase de pruebas configurada en el proyecto Java.",
        ),
        (
            "project:gradle-test",
            1,
            "Pruebas de Java/Kotlin (Gradle)",
            "Ejecuta las pruebas del proyecto Gradle mediante su wrapper.",
            "Ejecuta `./gradlew test` (o `gradlew.bat test` en Windows) y exige exit code 0.",
            "En cada ejecución cuando existe build.gradle(.kts) y el wrapper de Gradle.",
            "El wrapper fija la versión de Gradle y ejecuta la tarea estándar de pruebas.",
        ),
        (
            "project:playwright",
            9,
            "Pruebas E2E propias del proyecto (Playwright)",
            "Ejecuta las pruebas de extremo a extremo definidas por el proyecto con su propia configuración de Playwright.",
            "Ejecuta el CLI de Playwright con la configuración del proyecto y exige exit code 0.",
            "En cada ejecución cuando el proyecto tiene configuración propia de Playwright y @playwright/test instalado (y no es un pack con specs propios).",
            "Valida la interfaz y los flujos reales en un navegador usando la configuración que el equipo ya definió.",
        ),
    ];
    for (id, domain, name, what, how, when, why) in generic {
        items.push(program_item(
            id,
            domain,
            name,
            what,
            how,
            when,
            why,
            &format!("Dominio: {}. Prueba genérica del runner de Behemoth.", DOMAINS[domain]),
        ));
    }

    // Cobertura específica de dominios que evalúan las suites QA ISO de los packs.
    let iso_domains = [
        (
            3usize,
            "Dominio 4: Sostenibilidad (QA ISO de packs)",
            "Evalúa consumo de recursos, peso de artefactos, eficiencia del sitio y buenas prácticas de sostenibilidad del código.",
            "La suite QA ISO del pack (La Freqüencia o Filmix) ejecuta las comprobaciones de sostenibilidad y exige que el dominio apruebe.",
            "Cuando se ejecuta la suite QA ISO del pack correspondiente (proyecto detectado como La Freqüencia o Filmix).",
            "La sostenibilidad es uno de los 13 dominios del programa de calidad de Behemoth y se evalúa con criterios objetivos de tamaño y eficiencia.",
            "Cubierto por: pack:frequencia:qa-suite y pack:filmix:qa-suite",
        ),
        (
            6usize,
            "Dominio 7: Phishing (QA ISO de packs)",
            "Busca credenciales embebidas en URLs, dominios punycode, protocolos peligrosos, suplantación de dominios y formularios abusables para phishing.",
            "La suite QA ISO del pack ejecuta las aserciones anti-phishing del dominio 7 y exige que el dominio apruebe.",
            "Cuando se ejecuta la suite QA ISO del pack correspondiente (proyecto detectado como La Freqüencia o Filmix).",
            "El phishing es un riesgo directo para los usuarios del sitio y se evalúa con reglas verificables sobre el código y las URL.",
            "Cubierto por: pack:frequencia:qa-suite y pack:filmix:qa-suite",
        ),
        (
            7usize,
            "Dominio 8: Ingeniería social y prompt injection (QA ISO de packs)",
            "Evalúa defensas contra ingeniería social y prompt injection, moderación de contenido y privacidad open source.",
            "La suite QA ISO del pack ejecuta las comprobaciones del dominio 8 y exige que el dominio apruebe.",
            "Cuando se ejecuta la suite QA ISO del pack correspondiente (proyecto detectado como La Freqüencia o Filmix).",
            "Los sistemas con IA y contenido generado deben resistir manipulación y no filtrar información privada.",
            "Cubierto por: pack:frequencia:qa-suite y pack:filmix:qa-suite",
        ),
        (
            12usize,
            "Dominio 13: Caída de servicio y restauración de emergencia (QA ISO de packs)",
            "Verifica planes de respaldo, recuperación, mensajes de error seguros y restauración tras fallos del servicio.",
            "La suite QA ISO del pack ejecuta las comprobaciones del dominio 13 y exige que el dominio apruebe.",
            "Cuando se ejecuta la suite QA ISO del pack correspondiente (proyecto detectado como La Freqüencia o Filmix).",
            "Un servicio debe poder recuperarse de una caída sin perder datos ni exponer información sensible.",
            "Cubierto por: pack:frequencia:qa-suite y pack:filmix:qa-suite",
        ),
    ];
    for (domain, name, what, how, when, why, extra) in iso_domains {
        items.push(program_item(
            "pack:qa-iso:dominio",
            domain,
            name,
            what,
            how,
            when,
            why,
            extra,
        ));
    }

    items.sort_by_key(|i| i.domain);
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::detect_project;
    use std::path::PathBuf;

    fn temp_project(files: &[(&str, &str)]) -> PathBuf {
        let dir = crate::util::make_temp_dir("behemoth-plan-").unwrap();
        for (rel, content) in files {
            let full = dir.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, content).unwrap();
        }
        dir
    }

    #[test]
    fn plan_de_sitio_estatico_incluye_nativas_html_y_enlaces() {
        let dir = temp_project(&[(
            "index.html",
            "<!doctype html><html lang=\"es\"><head><title>Demo</title><meta name=\"viewport\" content=\"width=device-width\"></head><body>Hola</body></html>",
        )]);
        let info = detect_project(&dir);
        let plan = build_plan(&dir, &info, false);
        let ids: Vec<&str> = plan.iter().map(|t| t.id.as_str()).collect();
        assert!(ids.contains(&"native:supply-chain"));
        assert!(ids.contains(&"native:secrets"));
        assert!(ids.contains(&"native:html-audit"));
        assert!(ids.contains(&"native:local-links"));
        assert!(plan.iter().all(|t| !t.what.is_empty() && !t.how.is_empty() && !t.why.is_empty()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_de_nostalgia_ui_incluye_seis_pruebas_del_pack() {
        let dir = temp_project(&[
            ("package.json", r#"{"name":"nostalgia-ui"}"#),
            ("src/presets/catalog.ts", "export {};"),
            ("engines/fractal/shader.frag", "void main(){}"),
        ]);
        let info = detect_project(&dir);
        let plan = build_plan(&dir, &info, false);
        let count = plan.iter().filter(|t| t.id.starts_with("pack:nostalgia-ui:")).count();
        assert_eq!(count, 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_filmix_incluye_build_validate_y_playwright() {
        let dir = temp_project(&[
            ("package.json", r#"{"name":"filmix","scripts":{"build":"astro build"},"dependencies":{"astro":"5"}}"#),
            ("astro.config.mjs", "export default {};"),
            ("src/data/catalog.json", r#"{"assets":[]}"#),
        ]);
        let info = detect_project(&dir);
        let plan = build_plan(&dir, &info, false);
        let ids: Vec<&str> = plan.iter().map(|t| t.id.as_str()).collect();
        assert!(ids.contains(&"pack:filmix:build"));
        assert!(ids.contains(&"pack:filmix:qa-suite"));
        assert!(ids.contains(&"pack:filmix:validate"));
        assert!(ids.contains(&"pack:filmix:e2e-a11y"));
        let build = plan.iter().find(|t| t.id == "pack:filmix:build").unwrap();
        assert_eq!(build.requirement, Requirement::NodeModules);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pm_run_args_respeta_yarn() {
        let extra = vec!["--port".to_string(), "3000".to_string()];
        assert_eq!(pm_run_args("npm", "dev", &extra), vec!["run", "dev", "--", "--port", "3000"]);
        assert_eq!(pm_run_args("yarn", "dev", &extra), vec!["run", "dev", "--port", "3000"]);
        assert_eq!(pm_run_args("pnpm", "dev", &[]), vec!["run", "dev"]);
    }
}
