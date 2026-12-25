//! Perfiles de pruebas de Behemoth.
//!
//! - `generic` es el perfil incorporado y válido para cualquier tipo de
//!   aplicación (`front`, `back`, `fullstack`, `static`, `library` o
//!   `unknown`): ejecuta las pruebas nativas de Behemoth y las pruebas propias
//!   detectadas del proyecto.
//! - Los perfiles personalizados añaden comandos de prueba propios con
//!   requisitos, timeout y dominio ISO configurables. Se guardan en
//!   `~/.behemoth/profiles.json` (o `BEHEMOTH_HOME/profiles.json`), de modo que
//!   los desinstaladores ya eliminan ese estado global.

use crate::json::Json;
use crate::plan::{Action, Requirement, TestItem, DOMAINS};
use crate::util::{behemoth_home, iso8601_now};
use std::fs;
use std::path::{Path, PathBuf};

pub const GENERIC_ID: &str = "generic";
pub const ALL_KINDS: [&str; 6] = ["front", "back", "fullstack", "static", "library", "unknown"];
pub const DEFAULT_COMMAND_TIMEOUT: u64 = 600;
pub const MAX_COMMAND_TIMEOUT: u64 = 7200;
pub const DEFAULT_COMMAND_DOMAIN: usize = 2;
pub const REQUIREMENT_KEYS: [&str; 7] = [
    "none",
    "server",
    "playwright",
    "server_and_playwright",
    "node_modules",
    "dist",
    "ffmpeg",
];

/// Capacidades del perfil incorporado que se muestran en `-program profile show generic`.
pub const GENERIC_CAPABILITIES: [(&str, &str); 6] = [
    (
        "Siempre",
        "Escaneo nativo anti-malware/supply-chain y de secretos y archivos sensibles.",
    ),
    (
        "HTML y sitios estáticos",
        "Auditoría HTML de accesibilidad y seguridad cuando hay HTML y comprobación de enlaces/recursos locales en sitios estáticos.",
    ),
    (
        "Node.js",
        "Script `test` de package.json con npm/pnpm/yarn/bun y Playwright propio si hay configuración y @playwright/test.",
    ),
    (
        "Rust, Go y Python",
        "`cargo test`, `go test ./...` y `pytest` según los manifiestos y pruebas detectadas.",
    ),
    (
        "PHP y Java/Kotlin",
        "`phpunit` y `mvn test` / `gradlew test` según el proyecto detectado.",
    ),
    (
        "Perfiles personalizados",
        "Cada perfil puede añadir comandos de prueba propios con requisitos, timeout y dominio ISO configurables.",
    ),
];

#[derive(Clone, Debug)]
pub struct ProfileCommand {
    pub id: String,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    /// Clave canónica: none | server | playwright | server_and_playwright | node_modules | dist | ffmpeg
    pub requirement: String,
    pub requires_full: bool,
    pub timeout_secs: u64,
    /// Dominio ISO 1..=13 (1 = UX, 2 = Calidad de código, ...).
    pub domain: usize,
    pub what: String,
    pub how: String,
    pub why: String,
}

impl ProfileCommand {
    pub fn command_line(&self) -> String {
        describe_command(&self.program, &self.args)
    }

    pub fn effective_name(&self) -> String {
        let n = self.name.trim();
        if n.is_empty() {
            self.id.clone()
        } else {
            n.to_string()
        }
    }

    pub fn effective_what(&self) -> String {
        let w = self.what.trim();
        if w.is_empty() {
            format!(
                "Ejecuta el comando de prueba `{}` definido en el perfil.",
                self.command_line()
            )
        } else {
            w.to_string()
        }
    }

    pub fn effective_how(&self) -> String {
        let h = self.how.trim();
        if h.is_empty() {
            format!(
                "Ejecuta `{}` en la raíz del proyecto y exige código de salida 0.",
                self.command_line()
            )
        } else {
            h.to_string()
        }
    }

    pub fn effective_why(&self) -> String {
        let w = self.why.trim();
        if w.is_empty() {
            format!(
                "Es una prueba declarada por el perfil de pruebas para validar el proyecto dentro del dominio {}.",
                DOMAINS[self.domain.saturating_sub(1).min(DOMAINS.len() - 1)]
            )
        } else {
            w.to_string()
        }
    }

    pub fn requirement_enum(&self) -> Requirement {
        requirement_from_key(&self.requirement)
    }

    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("id", Json::s(self.id.clone())),
            ("name", Json::s(self.effective_name())),
            ("program", Json::s(self.program.clone())),
            ("args", Json::str_arr(&self.args)),
            ("requirement", Json::s(self.requirement.clone())),
            ("full", Json::Bool(self.requires_full)),
            ("timeout", Json::Int(self.timeout_secs as i64)),
            ("domain", Json::Int(self.domain as i64)),
            ("what", Json::s(self.effective_what())),
            ("how", Json::s(self.effective_how())),
            ("why", Json::s(self.effective_why())),
        ])
    }

    pub fn from_json(v: &Json) -> Result<ProfileCommand, String> {
        let raw_id = v
            .get("id")
            .and_then(Json::as_str)
            .ok_or_else(|| "comando de perfil sin 'id'".to_string())?;
        let id = normalize_command_id(raw_id)?;
        let program = v
            .get("program")
            .and_then(Json::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("el comando '{}' no declara 'program'", id))?;
        if program.contains('\n') || program.contains('\r') || program.contains('\0') {
            return Err(format!("el comando '{}' tiene un programa inválido", id));
        }
        let args: Vec<String> = v
            .get("args")
            .and_then(Json::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| a.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let requirement = match v
            .get("requirement")
            .or_else(|| v.get("requisito"))
            .and_then(Json::as_str)
        {
            Some(r) => parse_requirement(r)?.to_string(),
            None => "none".to_string(),
        };
        let requires_full = v.get("full").and_then(Json::as_bool).unwrap_or(false)
            || v.get("requiresFull").and_then(Json::as_bool).unwrap_or(false);
        let timeout_secs = v
            .get("timeout")
            .or_else(|| v.get("timeoutSecs"))
            .and_then(Json::as_i64)
            .map(|n| n.max(0) as u64)
            .unwrap_or(DEFAULT_COMMAND_TIMEOUT);
        if timeout_secs == 0 || timeout_secs > MAX_COMMAND_TIMEOUT {
            return Err(format!(
                "el comando '{}' tiene timeout {} fuera de rango (1..={})",
                id, timeout_secs, MAX_COMMAND_TIMEOUT
            ));
        }
        let domain = match v.get("domain").or_else(|| v.get("dominio")) {
            Some(d) => match d.as_i64() {
                Some(n) if (1..=DOMAINS.len() as i64).contains(&n) => n as usize,
                _ => {
                    return Err(format!(
                        "el comando '{}' tiene un dominio inválido (usa 1..={})",
                        id,
                        DOMAINS.len()
                    ))
                }
            },
            None => DEFAULT_COMMAND_DOMAIN,
        };
        let name = v
            .get("name")
            .and_then(Json::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.clone());
        let what = v.get("what").and_then(Json::as_str).unwrap_or("").trim().to_string();
        let how = v.get("how").and_then(Json::as_str).unwrap_or("").trim().to_string();
        let why = v.get("why").and_then(Json::as_str).unwrap_or("").trim().to_string();
        Ok(ProfileCommand {
            id,
            name,
            program,
            args,
            requirement,
            requires_full,
            timeout_secs,
            domain,
            what,
            how,
            why,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Tipos de proyecto a los que aplica: `any` o subconjunto de `ALL_KINDS`.
    pub kinds: Vec<String>,
    pub commands: Vec<ProfileCommand>,
    pub updated_at: Option<String>,
    pub builtin: bool,
}

impl Profile {
    pub fn is_generic(&self) -> bool {
        self.id == GENERIC_ID
    }

    pub fn applies_to(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k == "any" || k == kind)
    }

    pub fn kinds_label(&self) -> String {
        if self.kinds.iter().any(|k| k == "any") {
            "cualquier tipo (any)".to_string()
        } else {
            self.kinds.join(", ")
        }
    }

    pub fn source_label(&self) -> &'static str {
        if self.builtin {
            "incorporado"
        } else {
            "personalizado"
        }
    }

    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("id", Json::s(self.id.clone())),
            ("name", Json::s(self.effective_name())),
            ("description", Json::s(self.description.clone())),
            ("kinds", Json::str_arr(&self.kinds)),
            ("builtin", Json::Bool(self.builtin)),
            ("updatedAt", Json::opt_s(self.updated_at.clone())),
            (
                "commands",
                Json::Arr(self.commands.iter().map(|c| c.to_json()).collect()),
            ),
        ])
    }

    pub fn effective_name(&self) -> String {
        let n = self.name.trim();
        if n.is_empty() {
            self.id.clone()
        } else {
            n.to_string()
        }
    }

    pub fn from_json(v: &Json) -> Result<Profile, String> {
        let raw_id = v
            .get("id")
            .and_then(Json::as_str)
            .ok_or_else(|| "perfil sin 'id'".to_string())?;
        let lookup = lookup_id(raw_id);
        let id = if lookup == GENERIC_ID {
            GENERIC_ID.to_string()
        } else {
            normalize_profile_id(raw_id)?
        };
        let builtin = id == GENERIC_ID;
        let name = v
            .get("name")
            .and_then(Json::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.clone());
        let description = v
            .get("description")
            .and_then(Json::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let kinds = match v.get("kinds") {
            Some(Json::Arr(arr)) => {
                let raw: Vec<String> = arr
                    .iter()
                    .filter_map(|k| k.as_str().map(|s| s.to_string()))
                    .collect();
                if raw.is_empty() {
                    vec!["any".to_string()]
                } else {
                    normalize_kinds(&raw)?
                }
            }
            Some(Json::Str(s)) => normalize_kinds(&[s.clone()])?,
            _ => vec!["any".to_string()],
        };
        let mut commands: Vec<ProfileCommand> = Vec::new();
        if let Some(arr) = v.get("commands").or_else(|| v.get("tests")).and_then(Json::as_array) {
            for c in arr {
                let cmd = ProfileCommand::from_json(c)?;
                if commands.iter().any(|x| x.id == cmd.id) {
                    return Err(format!(
                        "el perfil '{}' tiene el comando duplicado '{}'",
                        id, cmd.id
                    ));
                }
                commands.push(cmd);
            }
        }
        let updated_at = v
            .get("updatedAt")
            .and_then(Json::as_str)
            .map(|s| s.to_string());
        Ok(Profile {
            id,
            name,
            description,
            kinds,
            commands,
            updated_at,
            builtin,
        })
    }
}

/// Perfil incorporado: cubre todos los tipos de aplicación con detección genérica.
pub fn generic_profile() -> Profile {
    Profile {
        id: GENERIC_ID.to_string(),
        name: "Genérico (multiaplicación)".to_string(),
        description: "Perfil incorporado para aplicaciones front, back, fullstack, sitios estáticos, librerías y proyectos genéricos. Ejecuta las pruebas nativas de Behemoth y las pruebas propias detectadas del stack (Node, Rust, Go, Python, PHP, Java/Kotlin y Playwright).".to_string(),
        kinds: ALL_KINDS.iter().map(|k| k.to_string()).collect(),
        commands: Vec::new(),
        updated_at: None,
        builtin: true,
    }
}

/// Normaliza un id de búsqueda; los alias de "generic" apuntan al incorporado.
pub fn lookup_id(raw: &str) -> String {
    let l = raw.trim().to_lowercase();
    match l.as_str() {
        "generic" | "generico" | "genérico" | "default" | "estandar" | "estándar" | "base" => {
            GENERIC_ID.to_string()
        }
        _ => l,
    }
}

fn validate_id_syntax(raw: &str) -> Result<String, String> {
    let id = raw.trim().to_lowercase();
    if id.is_empty() {
        return Err("El identificador no puede estar vacío.".to_string());
    }
    if id.len() > 48 {
        return Err(format!(
            "El identificador '{}' es demasiado largo (máximo 48 caracteres).",
            raw.trim()
        ));
    }
    let first_ok = id
        .chars()
        .next()
        .map(|c| c.is_ascii_alphanumeric())
        .unwrap_or(false);
    if !first_ok || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(format!(
            "Identificador inválido '{}': usa letras, números, '-' o '_' (debe empezar por letra o número).",
            raw.trim()
        ));
    }
    Ok(id)
}

/// Valida un id de perfil nuevo y rechaza los reservados para el incorporado.
pub fn normalize_profile_id(raw: &str) -> Result<String, String> {
    let id = validate_id_syntax(raw)?;
    if lookup_id(&id) == GENERIC_ID {
        return Err(format!(
            "El identificador '{}' está reservado para el perfil incorporado '{}'. Usa otro nombre o `behemoth -program profile reset`.",
            raw.trim(),
            GENERIC_ID
        ));
    }
    Ok(id)
}

pub fn normalize_command_id(raw: &str) -> Result<String, String> {
    validate_id_syntax(raw).map_err(|e| {
        format!(
            "{} (id de comando)",
            e
        )
    })
}

pub fn parse_kind(raw: &str) -> Result<String, String> {
    let l = raw.trim().to_lowercase();
    match l.as_str() {
        "any" | "all" | "todos" | "todas" | "todo" | "cualquiera" | "*" => Ok("any".to_string()),
        "front" | "frontend" | "web" => Ok("front".to_string()),
        "back" | "backend" | "api" | "servicio" => Ok("back".to_string()),
        "fullstack" | "full-stack" | "full_stack" | "full" => Ok("fullstack".to_string()),
        "static" | "estatico" | "estática" | "sitio-estatico" | "sitio_estático" => {
            Ok("static".to_string())
        }
        "library" | "lib" | "libreria" | "librería" | "paquete" | "package" => {
            Ok("library".to_string())
        }
        "unknown" | "desconocido" | "generico" | "genérico" | "other" | "otro" => {
            Ok("unknown".to_string())
        }
        _ => Err(format!(
            "Tipo de proyecto inválido '{}'. Usa: any, front, back, fullstack, static, library o unknown.",
            raw.trim()
        )),
    }
}

pub fn normalize_kinds(raw_kinds: &[String]) -> Result<Vec<String>, String> {
    let mut parsed: Vec<String> = Vec::new();
    for raw in raw_kinds {
        for piece in raw.split(',') {
            let p = piece.trim();
            if p.is_empty() {
                continue;
            }
            parsed.push(parse_kind(p)?);
        }
    }
    if parsed.is_empty() {
        return Err("Debes indicar al menos un tipo de proyecto (--kind).".to_string());
    }
    if parsed.iter().any(|k| k == "any") {
        return Ok(vec!["any".to_string()]);
    }
    let mut out: Vec<String> = Vec::new();
    for k in ALL_KINDS {
        if parsed.iter().any(|p| p == k) {
            out.push(k.to_string());
        }
    }
    Ok(out)
}

pub fn parse_requirement(raw: &str) -> Result<&'static str, String> {
    let l = raw.trim().to_lowercase().replace('-', "_").replace(' ', "_");
    match l.as_str() {
        "none" | "ninguno" | "ninguna" | "sin" | "sin_requisitos" => Ok("none"),
        "server" | "servidor" | "http" | "url" => Ok("server"),
        "playwright" | "navegador" | "e2e" => Ok("playwright"),
        "server_and_playwright" | "servidor_y_playwright" | "server_y_playwright"
        | "playwright_server" | "both" => Ok("server_and_playwright"),
        "node_modules" | "nodemodules" | "dependencias" => Ok("node_modules"),
        "dist" | "dist_dir" | "distdir" | "compilado" => Ok("dist"),
        "ffmpeg" => Ok("ffmpeg"),
        _ => Err(format!(
            "Requisito inválido '{}'. Usa: none, server, playwright, server_and_playwright, node_modules, dist o ffmpeg.",
            raw.trim()
        )),
    }
}

pub fn requirement_from_key(key: &str) -> Requirement {
    match key {
        "server" => Requirement::Server,
        "playwright" => Requirement::Playwright,
        "server_and_playwright" => Requirement::ServerAndPlaywright,
        "node_modules" => Requirement::NodeModules,
        "dist" => Requirement::DistDir,
        "ffmpeg" => Requirement::Ffmpeg,
        _ => Requirement::None,
    }
}

pub fn requirement_to_key(req: &Requirement) -> &'static str {
    match req {
        Requirement::None => "none",
        Requirement::Server => "server",
        Requirement::Playwright => "playwright",
        Requirement::ServerAndPlaywright => "server_and_playwright",
        Requirement::NodeModules => "node_modules",
        Requirement::DistDir => "dist",
        Requirement::Ffmpeg => "ffmpeg",
    }
}

pub fn parse_domain(raw: &str) -> Result<usize, String> {
    let n = raw
        .trim()
        .trim_end_matches('.')
        .parse::<usize>()
        .map_err(|_| {
            format!(
                "Dominio inválido '{}': usa un número del 1 al {} (ver `behemoth -program --dominios`).",
                raw.trim(),
                DOMAINS.len()
            )
        })?;
    if n >= 1 && n <= DOMAINS.len() {
        Ok(n)
    } else {
        Err(format!(
            "Dominio inválido '{}': usa un número del 1 al {}.",
            raw.trim(),
            DOMAINS.len()
        ))
    }
}

/// Representación legible de un comando (`programa arg1 arg2`, con comillas si hace falta).
pub fn describe_command(program: &str, args: &[String]) -> String {
    let mut parts = vec![if program.contains(' ') || program.contains('"') {
        format!("\"{}\"", program.replace('"', "\\\""))
    } else {
        program.to_string()
    }];
    for a in args {
        if a.contains(' ') || a.contains('"') || a.contains('\t') || a.is_empty() {
            parts.push(format!("\"{}\"", a.replace('"', "\\\"")));
        } else {
            parts.push(a.clone());
        }
    }
    parts.join(" ")
}

pub fn profile_test_id(profile_id: &str, command_id: &str) -> String {
    format!("profile:{}:{}", profile_id, command_id)
}

/// Añade al plan los comandos propios del perfil seleccionado.
pub fn apply_profile(plan: &mut Vec<TestItem>, profile: &Profile) {
    for cmd in &profile.commands {
        let id = profile_test_id(&profile.id, &cmd.id);
        if plan.iter().any(|t| t.id == id) {
            continue;
        }
        plan.push(TestItem {
            id,
            name: cmd.effective_name(),
            what: cmd.effective_what(),
            how: cmd.effective_how(),
            why: cmd.effective_why(),
            action: Action::ProjectCommand {
                program: cmd.program.clone(),
                args: cmd.args.clone(),
            },
            requirement: cmd.requirement_enum(),
            requires_full: cmd.requires_full,
            timeout_secs: cmd.timeout_secs.max(1),
            domain_override: Some(cmd.domain.saturating_sub(1).min(DOMAINS.len() - 1)),
        });
    }
}

pub fn profiles_path() -> PathBuf {
    behemoth_home().join("profiles.json")
}

pub fn load_custom_from(path: &Path) -> Result<Vec<Profile>, String> {
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path)
        .map_err(|e| format!("no se pudo leer {}: {}", path.display(), e))?;
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let doc = Json::parse(&text)
        .map_err(|e| format!("{} no es un JSON válido: {}", path.display(), e))?;
    let arr: &Vec<Json> = match &doc {
        Json::Arr(a) => a,
        _ => doc
            .get("profiles")
            .and_then(Json::as_array)
            .ok_or_else(|| {
                format!(
                    "{} debe contener un objeto con la lista 'profiles'",
                    path.display()
                )
            })?,
    };
    let mut out: Vec<Profile> = Vec::new();
    for item in arr {
        if let Some(raw_id) = item.get("id").and_then(Json::as_str) {
            if lookup_id(raw_id) == GENERIC_ID {
                // El perfil incorporado siempre se resuelve desde el binario.
                continue;
            }
        }
        let p = Profile::from_json(item).map_err(|e| format!("{}: {}", path.display(), e))?;
        if out.iter().any(|x| x.id == p.id) {
            return Err(format!(
                "{}: perfil duplicado '{}'",
                path.display(),
                p.id
            ));
        }
        out.push(p);
    }
    Ok(out)
}

pub fn save_custom_to(path: &Path, profiles: &[Profile]) -> Result<(), String> {
    let doc = Json::obj(vec![
        ("version", Json::Int(1)),
        ("updatedAt", Json::s(iso8601_now())),
        (
            "profiles",
            Json::Arr(
                profiles
                    .iter()
                    .filter(|p| p.id != GENERIC_ID)
                    .map(|p| p.to_json())
                    .collect(),
            ),
        ),
    ]);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("no se pudo crear {}: {}", parent.display(), e))?;
        }
    }
    let text = format!("{}\n", doc.to_string_pretty());
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("profiles.json");
    let tmp = path.with_file_name(format!("{}.tmp-{}", file_name, std::process::id()));
    fs::write(&tmp, text).map_err(|e| format!("no se pudo escribir {}: {}", tmp.display(), e))?;
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(path);
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("no se pudo guardar {}: {}", path.display(), e));
        }
    }
    Ok(())
}

pub fn list_profiles_from(path: &Path) -> Result<Vec<Profile>, String> {
    let mut all = vec![generic_profile()];
    for p in load_custom_from(path)? {
        if p.id != GENERIC_ID {
            all.push(p);
        }
    }
    Ok(all)
}

pub fn find_profile_from(path: &Path, raw: &str) -> Result<Option<Profile>, String> {
    let id = lookup_id(raw);
    if id == GENERIC_ID {
        return Ok(Some(generic_profile()));
    }
    if id.is_empty() {
        return Ok(None);
    }
    Ok(load_custom_from(path)?
        .into_iter()
        .find(|p| p.id == id))
}

pub fn list_profiles() -> Result<Vec<Profile>, String> {
    list_profiles_from(&profiles_path())
}

pub fn find_profile(raw: &str) -> Result<Option<Profile>, String> {
    find_profile_from(&profiles_path(), raw)
}

pub fn save_custom(profiles: &[Profile]) -> Result<(), String> {
    save_custom_to(&profiles_path(), profiles)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_profiles_path() -> PathBuf {
        let dir = crate::util::make_temp_dir("behemoth-profiles-").unwrap();
        dir.join("profiles.json")
    }

    fn sample_command() -> ProfileCommand {
        ProfileCommand {
            id: "lint".to_string(),
            name: "Lint del proyecto".to_string(),
            program: "npm".to_string(),
            args: vec!["run".to_string(), "lint".to_string()],
            requirement: "node_modules".to_string(),
            requires_full: false,
            timeout_secs: 300,
            domain: 6,
            what: String::new(),
            how: String::new(),
            why: String::new(),
        }
    }

    #[test]
    fn perfil_generico_cubre_todos_los_tipos() {
        let g = generic_profile();
        assert!(g.builtin);
        assert!(g.is_generic());
        assert_eq!(g.kinds, ALL_KINDS.iter().map(|k| k.to_string()).collect::<Vec<_>>());
        for kind in ALL_KINDS {
            assert!(g.applies_to(kind), "generic debe aplicar a {}", kind);
        }
        assert!(!g.applies_to("inexistente"));
        assert!(g.commands.is_empty());
    }

    #[test]
    fn ids_reservados_y_alias() {
        assert!(normalize_profile_id("generic").is_err());
        assert!(normalize_profile_id("Generico").is_err());
        assert!(normalize_profile_id("default").is_err());
        assert_eq!(lookup_id("Genérico"), GENERIC_ID);
        assert_eq!(normalize_profile_id("Mi-App_1").unwrap(), "mi-app_1");
        assert!(normalize_profile_id("con espacio").is_err());
        assert!(normalize_profile_id("").is_err());
    }

    #[test]
    fn roundtrip_y_crud_de_perfiles_en_archivo() {
        let path = temp_profiles_path();
        assert!(load_custom_from(&path).unwrap().is_empty());

        let mut p = Profile {
            id: "mi-app".to_string(),
            name: "Mi aplicación".to_string(),
            description: "Perfil de prueba".to_string(),
            kinds: vec!["front".to_string(), "fullstack".to_string()],
            commands: vec![sample_command()],
            updated_at: Some(iso8601_now()),
            builtin: false,
        };
        save_custom_to(&path, &[p.clone()]).unwrap();

        let all = list_profiles_from(&path).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, GENERIC_ID);
        assert_eq!(all[1].id, "mi-app");
        assert_eq!(all[1].commands.len(), 1);
        assert_eq!(all[1].commands[0].args, vec!["run", "lint"]);

        // Editar
        p.name = "Mi aplicación editada".to_string();
        p.kinds = vec!["any".to_string()];
        p.commands[0].requirement = "server".to_string();
        p.commands[0].domain = 9;
        save_custom_to(&path, &[p]).unwrap();

        let found = find_profile_from(&path, "MI-APP").unwrap().unwrap();
        assert_eq!(found.name, "Mi aplicación editada");
        assert_eq!(found.kinds, vec!["any"]);
        assert_eq!(found.commands[0].requirement, "server");
        assert_eq!(found.commands[0].domain, 9);
        assert!(find_profile_from(&path, "generic").unwrap().unwrap().builtin);
        assert!(find_profile_from(&path, "no-existe").unwrap().is_none());

        // Eliminar
        save_custom_to(&path, &[]).unwrap();
        assert!(find_profile_from(&path, "mi-app").unwrap().is_none());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn archivo_invalido_se_reporta_sin_sobrescribir() {
        let path = temp_profiles_path();
        fs::write(&path, "{ no es json").unwrap();
        assert!(load_custom_from(&path).is_err());
        fs::write(&path, r#"{"profiles":[{"id":"x","commands":[{"id":"c","program":"npm","requirement":"inventado"}]}]}"#).unwrap();
        assert!(load_custom_from(&path).is_err());
        fs::write(&path, r#"{"profiles":[{"id":"generic","name":"override"}]}"#).unwrap();
        assert!(load_custom_from(&path).unwrap().is_empty());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn from_json_valida_campos() {
        let cmd = ProfileCommand::from_json(&Json::parse(r#"{"id":"t","program":"cargo","args":["test"],"requirement":"Ninguno","timeout":0}"#).unwrap());
        assert!(cmd.is_err());
        let cmd = ProfileCommand::from_json(&Json::parse(r#"{"id":"t","program":"cargo","args":["test"],"requirement":"none","timeout":120,"domain":13}"#).unwrap()).unwrap();
        assert_eq!(cmd.timeout_secs, 120);
        assert_eq!(cmd.domain, 13);
        let p = Profile::from_json(&Json::parse(r#"{"id":"x","kinds":["estatico","frontend"],"commands":[]}"#).unwrap()).unwrap();
        assert_eq!(p.kinds, vec!["front", "static"]);
    }

    #[test]
    fn alias_de_tipos_y_requisitos() {
        assert_eq!(normalize_kinds(&["frontend,backend".to_string()]).unwrap(), vec!["front", "back"]);
        assert_eq!(normalize_kinds(&["front".to_string(), "any".to_string()]).unwrap(), vec!["any"]);
        assert_eq!(parse_requirement("servidor").unwrap(), "server");
        assert_eq!(parse_requirement("node-modules").unwrap(), "node_modules");
        assert_eq!(parse_requirement("server-y-playwright").unwrap(), "server_and_playwright");
        assert!(parse_requirement("otra-cosa").is_err());
        assert_eq!(parse_domain("13").unwrap(), 13);
        assert!(parse_domain("14").is_err());
    }

    #[test]
    fn apply_profile_agrega_comandos_con_dominio_y_requisito() {
        let mut p = Profile {
            id: "custom".to_string(),
            name: "Custom".to_string(),
            description: String::new(),
            kinds: vec!["any".to_string()],
            commands: vec![sample_command()],
            updated_at: None,
            builtin: false,
        };
        p.commands.push(ProfileCommand {
            id: "e2e".to_string(),
            name: "E2E".to_string(),
            program: "npx".to_string(),
            args: vec!["playwright".to_string(), "test".to_string()],
            requirement: "server_and_playwright".to_string(),
            requires_full: true,
            timeout_secs: 900,
            domain: 9,
            what: String::new(),
            how: String::new(),
            why: String::new(),
        });
        let mut plan = Vec::new();
        apply_profile(&mut plan, &p);
        assert_eq!(plan.len(), 2);
        let lint = plan.iter().find(|t| t.id == "profile:custom:lint").unwrap();
        assert_eq!(lint.requirement, Requirement::NodeModules);
        assert_eq!(lint.domain_index(), 5);
        assert!(!lint.requires_full);
        assert!(matches!(lint.action, Action::ProjectCommand { .. }));
        let e2e = plan.iter().find(|t| t.id == "profile:custom:e2e").unwrap();
        assert_eq!(e2e.requirement, Requirement::ServerAndPlaywright);
        assert_eq!(e2e.domain_index(), 8);
        assert!(e2e.requires_full);
        assert_eq!(e2e.timeout_secs, 900);
        // Aplicar dos veces no duplica.
        apply_profile(&mut plan, &p);
        assert_eq!(plan.len(), 2);
        // El mapeo inverso de requisitos es estable.
        for req in [
            Requirement::None,
            Requirement::Server,
            Requirement::Playwright,
            Requirement::ServerAndPlaywright,
            Requirement::NodeModules,
            Requirement::DistDir,
            Requirement::Ffmpeg,
        ] {
            let key = requirement_to_key(&req);
            assert!(REQUIREMENT_KEYS.contains(&key));
            assert_eq!(requirement_from_key(key), req);
        }
    }
}
