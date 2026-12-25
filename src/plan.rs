//! Plan de pruebas de Behemoth: qué se ejecuta, en qué orden, con qué
//! metadatos (qué es, cómo se evalúa y por qué) y qué requisitos necesita.

use crate::detect::ProjectInfo;
use crate::util::command_exists;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub enum Action {
    NativeSupply,
    NativeSecrets,
    NativeHtmlAudit,
    NativeLocalLinks,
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
    /// Dominio ISO explícito (índice 0..13) para pruebas de perfiles personalizados.
    pub domain_override: Option<usize>,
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
        if let Some(d) = self.domain_override {
            return d.min(DOMAINS.len() - 1);
        }
        let id = self.id.as_str();
        if matches!(id, "native:supply-chain" | "native:secrets") {
            return 5;
        }
        if id == "native:html-audit" {
            return 8;
        }
        if id == "project:playwright" {
            return 9;
        }
        if id == "native:structure" {
            return 10;
        }
        // native:local-links y comandos de proyecto (npm test, cargo test, etc.)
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
                "node_modules" | ".git" | "target" | "dist" | "build" | ".next" | ".astro" | ".behemoth"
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
        domain_override: None,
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

    if html_files_present(target) {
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
    // 2. Pruebas propias del proyecto según su stack
    // ------------------------------------------------------------------
    let pm = detect_package_manager(target);

    if info.has_package_json {
        if let Some(test_script) = info.script("test") {
            let meaningful = !test_script.trim().is_empty()
                && !test_script.contains("no test specified")
                && test_script.trim() != "echo \"Error: no test specified\" && exit 1";
            if meaningful {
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
            "pytest es el runner estándar de facto en Python y reporta con precisión qué prueba falló.",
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

    // Playwright propio del proyecto.
    if info.has_playwright {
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

/// Descripción legible de una acción para logs y reportes.
pub fn describe_action(action: &Action) -> String {
    match action {
        Action::NativeSupply => "escaneo anti-malware y supply-chain nativo de Behemoth".to_string(),
        Action::NativeSecrets => "escaneo de secretos y archivos sensibles nativo de Behemoth".to_string(),
        Action::NativeHtmlAudit => "auditoría HTML estática nativa de Behemoth".to_string(),
        Action::NativeLocalLinks => "comprobación de enlaces locales nativa de Behemoth".to_string(),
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
/// clasificadas en los 13 dominios de calidad y seguridad.
pub fn program_catalog() -> Vec<ProgramItem> {
    let mut info = ProjectInfo::default();
    info.kind = "fullstack".to_string();
    info.label = "Catálogo completo".to_string();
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
            "En cada ejecución cuando el proyecto tiene package.json con un script `test` real.",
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
            "En cada ejecución cuando el proyecto tiene configuración propia de Playwright y @playwright/test instalado.",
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
            &format!(
                "Dominio: {}. Prueba genérica del runner de Behemoth (perfil incorporado 'generic').",
                DOMAINS[domain]
            ),
        ));
    }

    // Dominios que se cubren con pruebas propias del proyecto o con comandos de perfiles personalizados.
    let complementary = [
        (
            "generic:domain-1",
            0usize,
            "Dominio 1: Experiencia de usuario (UX)",
            "Evalúa la claridad de la interfaz, los flujos de navegación, los mensajes de error y la coherencia visual.",
            "Se cubre con la auditoría HTML nativa, las pruebas Playwright propias del proyecto y los comandos de perfiles personalizados asignados a este dominio.",
            "Cuando el proyecto tiene HTML/Playwright o un perfil personalizado (`behemoth -program profile create`) declara un comando con dominio 1.",
            "La experiencia de usuario es el primer dominio del programa de calidad de Behemoth y se valida sobre la interfaz real.",
            "Cubierto por: native:html-audit, project:playwright y comandos de perfiles con dominio 1.",
        ),
        (
            "generic:domain-3",
            2usize,
            "Dominio 3: Mantenimiento",
            "Evalúa la facilidad de mantenimiento del código: pruebas automatizadas, linting, documentación y deuda técnica.",
            "Se cubre con las pruebas y scripts propios del proyecto (test, lint, build) y con comandos de perfiles personalizados asignados a este dominio.",
            "Cuando el proyecto declara scripts de calidad o un perfil personalizado declara un comando con dominio 3.",
            "Un proyecto mantenible se actualiza sin regresiones y con una suite de pruebas que lo respalde.",
            "Cubierto por: project:npm-test, project:cargo-test y comandos de perfiles con dominio 3.",
        ),
        (
            "generic:domain-4",
            3usize,
            "Dominio 4: Sostenibilidad (pruebas del proyecto y perfiles)",
            "Evalúa consumo de recursos, peso de artefactos, eficiencia del sitio y buenas prácticas de sostenibilidad del código.",
            "Se cubre con las pruebas y scripts del propio proyecto (por ejemplo, el script `test` o `npm run build`) y con comandos de perfiles personalizados asignados a este dominio.",
            "Cuando el proyecto incluye comprobaciones de sostenibilidad o un perfil personalizado (`behemoth -program profile create`) declara un comando con dominio 4.",
            "La sostenibilidad es uno de los 13 dominios del programa de calidad de Behemoth y se evalúa con criterios objetivos de tamaño y eficiencia.",
            "Cubierto por: pruebas propias del proyecto y comandos de perfiles con dominio 4.",
        ),
        (
            "generic:domain-5",
            4usize,
            "Dominio 5: Escalabilidad",
            "Evalúa la capacidad del proyecto de crecer en usuarios, datos y funcionalidades sin degradar el rendimiento.",
            "Se cubre con las pruebas del proyecto, el comportamiento del servidor de pruebas y los comandos de perfiles personalizados asignados a este dominio.",
            "Cuando el proyecto incluye pruebas de carga o un perfil personalizado declara un comando con dominio 5.",
            "Un sistema escalable mantiene tiempos de respuesta y estabilidad al aumentar la demanda.",
            "Cubierto por: pruebas propias del proyecto y comandos de perfiles con dominio 5.",
        ),
        (
            "generic:domain-7",
            6usize,
            "Dominio 7: Phishing (pruebas del proyecto y perfiles)",
            "Busca credenciales embebidas en URLs, dominios punycode, protocolos peligrosos, suplantación de dominios y formularios abusables para phishing.",
            "Se cubre con la auditoría HTML nativa, las pruebas del proyecto y los comandos de perfiles personalizados asignados a este dominio.",
            "Cuando el proyecto incluye defensas anti-phishing o un perfil personalizado declara un comando con dominio 7.",
            "El phishing es un riesgo directo para los usuarios del sitio y se evalúa con reglas verificables sobre el código y las URL.",
            "Cubierto por: native:html-audit, pruebas propias del proyecto y comandos de perfiles con dominio 7.",
        ),
        (
            "generic:domain-8",
            7usize,
            "Dominio 8: Ingeniería social y prompt injection (pruebas del proyecto y perfiles)",
            "Evalúa defensas contra ingeniería social y prompt injection, moderación de contenido y privacidad.",
            "Se cubre con las pruebas del proyecto y los comandos de perfiles personalizados asignados a este dominio.",
            "Cuando el proyecto incluye defensas frente a ingeniería social o un perfil personalizado declara un comando con dominio 8.",
            "Los sistemas con IA y contenido generado deben resistir manipulación y no filtrar información privada.",
            "Cubierto por: pruebas propias del proyecto y comandos de perfiles con dominio 8.",
        ),
        (
            "generic:domain-9",
            8usize,
            "Dominio 9: Accesibilidad",
            "Evalúa el cumplimiento de accesibilidad: lang, título, viewport, textos alternativos, contraste, foco y semántica HTML.",
            "Se cubre con la auditoría HTML nativa (`native:html-audit`), las pruebas Playwright propias y los comandos de perfiles personalizados asignados a este dominio.",
            "En cada ejecución cuando hay HTML en el proyecto o un perfil personalizado declara un comando con dominio 9.",
            "La accesibilidad garantiza que cualquier persona pueda usar la aplicación con tecnologías de apoyo.",
            "Cubierto por: native:html-audit, project:playwright y comandos de perfiles con dominio 9.",
        ),
        (
            "generic:domain-11",
            10usize,
            "Dominio 11: Arquitectura",
            "Evalúa la estructura del proyecto, la separación de responsabilidades, las dependencias y la coherencia del stack.",
            "Se cubre con las pruebas del proyecto, la detección de stack de Behemoth y los comandos de perfiles personalizados asignados a este dominio.",
            "Cuando el proyecto tiene pruebas de arquitectura o un perfil personalizado declara un comando con dominio 11.",
            "Una arquitectura clara reduce el acoplamiento y facilita la evolución segura del sistema.",
            "Cubierto por: pruebas propias del proyecto y comandos de perfiles con dominio 11.",
        ),
        (
            "generic:domain-12",
            11usize,
            "Dominio 12: Resiliencia",
            "Evalúa la capacidad de recuperación ante errores: reintentos, manejo de fallos, estados de error y degradación controlada.",
            "Se cubre con las pruebas del proyecto, los mecanismos de reintento de Behemoth (`-restart`, `-fix`) y los comandos de perfiles personalizados asignados a este dominio.",
            "Cuando el proyecto incluye pruebas de resiliencia o un perfil personalizado declara un comando con dominio 12.",
            "Un servicio resiliente sigue operando o se recupera con rapidez ante condiciones inesperadas.",
            "Cubierto por: pruebas propias del proyecto y comandos de perfiles con dominio 12.",
        ),
        (
            "generic:domain-13",
            12usize,
            "Dominio 13: Caída de servicio y restauración de emergencia (pruebas del proyecto y perfiles)",
            "Verifica planes de respaldo, recuperación, mensajes de error seguros y restauración tras fallos del servicio.",
            "Se cubre con las pruebas del proyecto, los mecanismos de reintento de Behemoth (`-restart`, `-fix`, `-stop`) y los comandos de perfiles personalizados asignados a este dominio.",
            "Cuando el proyecto incluye pruebas de recuperación o un perfil personalizado declara un comando con dominio 13.",
            "Un servicio debe poder recuperarse de una caída sin perder datos ni exponer información sensible.",
            "Cubierto por: pruebas propias del proyecto y comandos de perfiles con dominio 13.",
        ),
    ];
    for (id, domain, name, what, how, when, why, extra) in complementary {
        items.push(program_item(id, domain, name, what, how, when, why, extra));
    }

    // Comandos de perfiles personalizados guardados en este equipo.
    if let Ok(profiles) = crate::profiles::list_profiles() {
        for p in profiles.iter().filter(|p| !p.is_generic()) {
            for cmd in &p.commands {
                let domain = cmd.domain.saturating_sub(1).min(DOMAINS.len() - 1);
                items.push(ProgramItem {
                    id: crate::profiles::profile_test_id(&p.id, &cmd.id),
                    domain,
                    name: cmd.effective_name(),
                    what: cmd.effective_what(),
                    how: cmd.effective_how(),
                    when: format!(
                        "Cuando se ejecuta `behemoth -start --profile {}` sobre un proyecto de tipo {}.",
                        p.id,
                        p.kinds_label()
                    ),
                    why: cmd.effective_why(),
                    extra: format!(
                        "Perfil '{}' ({}). Dominio: {}. Requisito: {}. Tiempo máximo: {} s.",
                        p.id,
                        p.source_label(),
                        DOMAINS[domain],
                        cmd.requirement,
                        cmd.timeout_secs
                    ),
                });
            }
        }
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
        assert!(plan.iter().all(|t| !t.id.starts_with("pack:")));
        assert!(plan.iter().all(|t| !t.what.is_empty() && !t.how.is_empty() && !t.why.is_empty()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_generico_de_frontend_node_incluye_script_test_y_html() {
        let dir = temp_project(&[
            (
                "package.json",
                r#"{"name":"mi-web","scripts":{"test":"node --test"},"dependencies":{"react":"19"}}"#,
            ),
            (
                "index.html",
                "<!doctype html><html lang=\"es\"><head><title>Demo</title><meta name=\"viewport\" content=\"width=device-width\"></head><body>Hola</body></html>",
            ),
        ]);
        let info = detect_project(&dir);
        assert_eq!(info.kind, "front");
        let plan = build_plan(&dir, &info, false);
        let ids: Vec<&str> = plan.iter().map(|t| t.id.as_str()).collect();
        assert!(ids.contains(&"project:npm-test"));
        assert!(ids.contains(&"native:html-audit"));
        assert!(!ids.contains(&"native:local-links"));
        assert!(!ids.contains(&"project:playwright"));
        assert!(plan.iter().all(|t| !t.id.starts_with("pack:")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_generico_de_backend_rust_incluye_cargo_test() {
        let dir = temp_project(&[
            ("Cargo.toml", "[package]\nname='demo'\nversion='0.1.0'\n"),
            ("src/main.rs", "fn main() {}"),
        ]);
        let info = detect_project(&dir);
        assert_eq!(info.kind, "back");
        let plan = build_plan(&dir, &info, false);
        let ids: Vec<&str> = plan.iter().map(|t| t.id.as_str()).collect();
        assert!(ids.contains(&"project:cargo-test"));
        assert!(plan.iter().all(|t| !t.id.starts_with("pack:")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_generico_de_python_incluye_pytest() {
        let dir = temp_project(&[
            ("pyproject.toml", "[project]\nname='demo'\n"),
            ("tests/test_suma.py", "def test_suma():\n    assert 1 + 1 == 2\n"),
        ]);
        let info = detect_project(&dir);
        let plan = build_plan(&dir, &info, false);
        let ids: Vec<&str> = plan.iter().map(|t| t.id.as_str()).collect();
        assert!(ids.contains(&"project:pytest"));
        let pytest = plan.iter().find(|t| t.id == "project:pytest").unwrap();
        assert!(matches!(&pytest.action, Action::ProjectCommand { program, args } if (program == "python" || program == "python3") && args.contains(&"pytest".to_string())));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_de_libreria_sin_script_test_conserva_nativas() {
        let dir = temp_project(&[("package.json", r#"{"name":"mi-lib","main":"index.js"}"#)]);
        let info = detect_project(&dir);
        assert_eq!(info.kind, "library");
        let plan = build_plan(&dir, &info, false);
        let ids: Vec<&str> = plan.iter().map(|t| t.id.as_str()).collect();
        assert!(ids.contains(&"native:supply-chain"));
        assert!(ids.contains(&"native:secrets"));
        assert!(!ids.contains(&"project:npm-test"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn catalogo_cubre_los_13_dominios_sin_packs_de_proyectos() {
        let catalog = program_catalog();
        for d in 0..DOMAINS.len() {
            assert!(
                catalog.iter().any(|i| i.domain == d),
                "el dominio {} no tiene pruebas en el catálogo",
                d + 1
            );
        }
        assert!(catalog.iter().all(|i| !i.id.starts_with("pack:")));
        let joined = catalog
            .iter()
            .map(|i| format!("{} {} {} {}", i.name, i.what, i.how, i.why))
            .collect::<Vec<_>>()
            .join("\n")
            .to_lowercase();
        assert!(!joined.contains("pack:"));
        assert!(!joined.contains("frequencia"));
        assert!(!joined.contains("filmix"));
        assert!(!joined.contains("nostalgia"));
        assert!(!joined.contains("wrench"));
    }

    #[test]
    fn pm_run_args_respeta_yarn() {
        let extra = vec!["--port".to_string(), "3000".to_string()];
        assert_eq!(pm_run_args("npm", "dev", &extra), vec!["run", "dev", "--", "--port", "3000"]);
        assert_eq!(pm_run_args("yarn", "dev", &extra), vec!["run", "dev", "--port", "3000"]);
        assert_eq!(pm_run_args("pnpm", "dev", &[]), vec!["run", "dev"]);
    }
}
