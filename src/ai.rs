//! Protocolo de alertas para agentes de IA.
//!
//! Si Behemoth detecta que fue iniciado por un agente de IA (variables de
//! entorno de OpenCode, Claude Code, Cursor, Codex, Aider, etc.) muestra al
//! agente las instrucciones obligatorias de alertar constantemente al usuario
//! sobre cada cambio o acción, y ofrece un buzón local de alertas con revisión
//! (aprobar / negar / editar manualmente). En CI/Workflow este protocolo se
//! desactiva automáticamente.

use crate::json::Json;
use crate::util::{bold, cyan, green, iso8601_now, red, yellow};
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct AgentInfo {
    pub name: String,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Alert {
    pub id: String,
    pub timestamp: String,
    pub agent: String,
    pub kind: String,
    pub message: String,
    /// informativa | pendiente | aprobado | negado | editado
    pub review: String,
    pub review_note: Option<String>,
    pub reviewed_at: Option<String>,
}

impl Alert {
    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("id", Json::s(self.id.clone())),
            ("timestamp", Json::s(self.timestamp.clone())),
            ("agent", Json::s(self.agent.clone())),
            ("kind", Json::s(self.kind.clone())),
            ("message", Json::s(self.message.clone())),
            ("review", Json::s(self.review.clone())),
            ("reviewNote", Json::opt_s(self.review_note.clone())),
            ("reviewedAt", Json::opt_s(self.reviewed_at.clone())),
        ])
    }

    pub fn from_json(v: &Json) -> Option<Alert> {
        Some(Alert {
            id: v.get("id").and_then(Json::as_str)?.to_string(),
            timestamp: v.get("timestamp").and_then(Json::as_str).unwrap_or("").to_string(),
            agent: v.get("agent").and_then(Json::as_str).unwrap_or("IA").to_string(),
            kind: v.get("kind").and_then(Json::as_str).unwrap_or("accion").to_string(),
            message: v.get("message").and_then(Json::as_str).unwrap_or("").to_string(),
            review: v.get("review").and_then(Json::as_str).unwrap_or("informativa").to_string(),
            review_note: v.get("reviewNote").and_then(Json::as_str).map(|s| s.to_string()),
            reviewed_at: v.get("reviewedAt").and_then(Json::as_str).map(|s| s.to_string()),
        })
    }

    pub fn review_label(&self) -> &str {
        match self.review.as_str() {
            "pendiente" => "PENDIENTE DE REVISIÓN",
            "aprobado" => "APROBADO",
            "negado" => "NEGADO",
            "editado" => "EDITADO MANUALMENTE",
            _ => "INFORMATIVA",
        }
    }
}

pub fn is_ci() -> bool {
    ["CI", "GITHUB_ACTIONS", "GITLAB_CI", "BITBUCKET_BUILD_NUMBER", "JENKINS_URL", "TF_BUILD", "BUILDKITE"]
        .iter()
        .any(|k| env::var(k).map(|v| !v.trim().is_empty() && v != "0" && v.to_lowercase() != "false").unwrap_or(false))
}

/// Detecta si el proceso fue lanzado por un agente de IA.
/// En CI/Workflow devuelve `None` (el usuario implementa el Workflow manualmente).
pub fn detect_agent(explicit_flag: bool) -> Option<AgentInfo> {
    if is_ci() {
        return None;
    }
    let mut evidence: Vec<String> = Vec::new();
    let mut name: Option<String> = None;

    let explicit_names = ["BEHEMOTH_AI_AGENT", "BEHEMOTH_AGENT", "AI_AGENT"];
    for key in explicit_names {
        if let Ok(v) = env::var(key) {
            if !v.trim().is_empty() {
                evidence.push(format!("{}={}", key, v.trim()));
                if name.is_none() {
                    name = Some(v.trim().to_string());
                }
            }
        }
    }

    let rules: [(&str, &[&str]); 13] = [
        ("OpenCode", &["OPENCODE_SESSION_ID", "OPENCODE"]),
        ("Claude Code", &["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_SSE_PORT", "ANTHROPIC_CLAUDE_CODE"]),
        ("Cursor Agent", &["CURSOR_AGENT", "CURSOR_TRACE_ID", "CURSOR_SESSION_ID"]),
        ("Codex", &["CODEX_SANDBOX", "CODEX_CI", "CODEX_SESSION_ID", "OPENAI_CODEX"]),
        ("Aider", &["AIDER_MODEL", "AIDER_SESSION"]),
        ("Windsurf", &["WINDSURF_SESSION_ID", "WINDSURF_AGENT"]),
        ("Devin", &["DEVIN_SESSION_ID"]),
        ("Gemini CLI", &["GEMINI_CLI", "GEMINI_SESSION_ID"]),
        ("Goose", &["GOOSE_SESSION_ID"]),
        ("Amp", &["AMP_SESSION_ID", "AMP_AGENT"]),
        ("GitHub Copilot Agent", &["COPILOT_AGENT", "GITHUB_COPILOT_AGENT"]),
        ("OpenHands", &["OPENHANDS_SESSION_ID", "ALLHANDS_BACKEND"]),
        ("Replit Agent", &["REPLIT_AGENT", "REPL_ID"]),
    ];
    for (agent_name, keys) in rules {
        for key in keys {
            if let Ok(v) = env::var(key) {
                if !v.trim().is_empty() && v != "0" {
                    evidence.push(format!("{}={}", key, v.trim()));
                    if name.is_none() {
                        name = Some(agent_name.to_string());
                    }
                }
            }
        }
    }
    if explicit_flag {
        evidence.push("--agent".to_string());
        if name.is_none() {
            name = Some("Agente de IA (indicado con --agent)".to_string());
        }
    }
    name.map(|n| AgentInfo { name: n, evidence })
}

/// Directorio del buzón de alertas de IA. Dentro de un proyecto vive en
/// `<proyecto>/.behemoth/ai`; fuera de un proyecto se usa una carpeta de
/// estado del usuario para no crear `.behemoth` en carpetas arbitrarias.
pub fn ai_dir(target: &Path) -> PathBuf {
    if crate::project_ctx::resolve_project_context(target).is_project {
        target.join(".behemoth").join("ai")
    } else {
        outside_project_ai_dir()
    }
}

fn outside_project_ai_dir() -> PathBuf {
    let base = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| env::var_os("XDG_STATE_HOME").map(PathBuf::from))
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("state")))
        .unwrap_or_else(env::temp_dir);
    base.join("behemoth").join("ai-outside-project")
}

pub fn alerts_path(target: &Path) -> PathBuf {
    ai_dir(target).join("alerts.json")
}

pub fn alerts_jsonl_path(target: &Path) -> PathBuf {
    ai_dir(target).join("alerts.jsonl")
}

pub fn protocol_path(target: &Path) -> PathBuf {
    ai_dir(target).join("AGENT_PROTOCOL.md")
}

pub fn load_alerts(target: &Path) -> Vec<Alert> {
    let Ok(text) = fs::read_to_string(alerts_path(target)) else { return Vec::new() };
    let Ok(v) = Json::parse(&text) else { return Vec::new() };
    v.as_array()
        .map(|arr| arr.iter().filter_map(Alert::from_json).collect())
        .unwrap_or_default()
}

pub fn save_alerts(target: &Path, alerts: &[Alert]) -> Result<(), String> {
    let dir = ai_dir(target);
    fs::create_dir_all(&dir).map_err(|e| format!("no se pudo crear {}: {}", dir.display(), e))?;
    let json = Json::Arr(alerts.iter().map(Alert::to_json).collect());
    fs::write(alerts_path(target), format!("{}\n", json.to_string_pretty()))
        .map_err(|e| format!("no se pudo guardar {}: {}", alerts_path(target).display(), e))
}

fn next_alert_id(alerts: &[Alert]) -> String {
    let max = alerts
        .iter()
        .filter_map(|a| a.id.strip_prefix("AI-").and_then(|n| n.parse::<u64>().ok()))
        .max()
        .unwrap_or(0);
    format!("AI-{:04}", max + 1)
}

/// Crea una alerta en el buzón local del proyecto y la imprime en consola.
pub fn create_alert(
    target: &Path,
    agent: &str,
    kind: &str,
    message: &str,
    review_required: bool,
) -> Result<Alert, String> {
    let mut alerts = load_alerts(target);
    let alert = Alert {
        id: next_alert_id(&alerts),
        timestamp: iso8601_now(),
        agent: agent.to_string(),
        kind: kind.to_string(),
        message: message.to_string(),
        review: if review_required { "pendiente".to_string() } else { "informativa".to_string() },
        review_note: None,
        reviewed_at: None,
    };
    alerts.push(alert.clone());
    save_alerts(target, &alerts)?;
    if let Some(parent) = alerts_jsonl_path(target).parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(alerts_jsonl_path(target))
    {
        let _ = writeln!(f, "{}", alert.to_json().to_string_compact());
    }
    Ok(alert)
}

pub fn print_alert(alert: &Alert) {
    let kind_label = match alert.kind.as_str() {
        "cambio" => "cambio",
        "aviso" => "aviso",
        other => other,
    };
    if alert.review == "pendiente" {
        println!(
            "{}",
            yellow(&format!(
                "┌─ [ALERTA IA #{}] {} · {} · {}",
                alert.id,
                alert.agent,
                kind_label,
                alert.review_label()
            ))
        );
        for line in alert.message.lines() {
            println!("{} {}", yellow("│"), line);
        }
        println!(
            "{}",
            yellow(&format!(
                "└─ Revisa con: behemoth -alerts | aprueba: -approve {} | niega: -deny {} | edita: -edit {} \"nota\"",
                alert.id, alert.id, alert.id
            ))
        );
    } else {
        println!(
            "{}",
            cyan(&format!("[ALERTA IA #{}] {} · {} · {}", alert.id, alert.agent, kind_label, alert.message))
        );
    }
}

#[derive(Clone, Debug)]
pub struct AiContext {
    pub target: PathBuf,
    pub agent: AgentInfo,
}

impl AiContext {
    /// Activa el protocolo de IA si se detecta un agente. Muestra el aviso al
    /// agente y escribe `.behemoth/ai/AGENT_PROTOCOL.md` y `agent-context.json`.
    pub fn activate(target: &Path, explicit_flag: bool) -> Option<AiContext> {
        let agent = detect_agent(explicit_flag)?;
        let ctx = AiContext {
            target: target.to_path_buf(),
            agent,
        };
        ctx.write_protocol();
        ctx.print_notice();
        Some(ctx)
    }

    fn write_protocol(&self) {
        let dir = ai_dir(&self.target);
        let _ = fs::create_dir_all(&dir);
        let doc = self.protocol_markdown();
        let _ = fs::write(protocol_path(&self.target), doc);
        let context = Json::obj(vec![
            ("agent", Json::s(self.agent.name.clone())),
            ("evidence", Json::str_arr(&self.agent.evidence)),
            ("target", Json::s(self.target.to_string_lossy().to_string())),
            ("alertsFile", Json::s(alerts_path(&self.target).to_string_lossy().to_string())),
            ("protocolFile", Json::s(protocol_path(&self.target).to_string_lossy().to_string())),
            (
                "aiCommands",
                Json::str_arr(
                    &[
                        "behemoth -alert \"<mensaje>\" --tipo accion|cambio|aviso [--requiere-revision]",
                        "behemoth -alerts [--json]",
                        "behemoth -approve <id> [\"nota\"]",
                        "behemoth -deny <id> [\"motivo\"]",
                        "behemoth -edit <id> \"<edición manual>\"",
                    ]
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>(),
                ),
            ),
            ("detectedAt", Json::s(iso8601_now())),
        ]);
        let _ = fs::write(dir.join("agent-context.json"), format!("{}\n", context.to_string_pretty()));
    }

    fn protocol_markdown(&self) -> String {
        format!(
            r#"# Protocolo obligatorio para agentes de IA que usan Behemoth

Behemoth detectó que fue iniciado por un agente de IA: **{agent}** (evidencia: {evidence}).

## Regla principal
Debes enviar **alertas constantes al usuario** con cada cambio o acción que hagas con Behemoth,
para que el usuario pueda **revisar, aprobar, negar o editar manualmente** antes de continuar.

## Cómo enviar alertas
- Antes y después de cada acción o cambio ejecuta:
  `behemoth -alert "<qué vas a hacer o hiciste, qué archivos/config cambian y por qué>" --tipo accion|cambio|aviso [--requiere-revision]`
- Usa `--requiere-revision` para cualquier cambio que modifique el proyecto, la room de pruebas
  (`behemoth -room ...`), `-fix`, `-stop` o cualquier operación destructiva.
- Cada alerta queda registrada en `.behemoth/ai/alerts.json` con un identificador `AI-0001`, etc.
- Behemoth registra automáticamente cada acción que ejecute en tu nombre como `[ALERTA IA #...]`.

## Cómo consultar la decisión del usuario
- Lista las alertas y su estado: `behemoth -alerts` (o `behemoth -alerts --json`).
- Estados posibles: `informativa`, `pendiente`, `aprobado`, `negado`, `editado`.
- **aprobado**: el usuario aprobó; puedes continuar.
- **negado**: el usuario negó la acción; NO continúes, detente y revierte cualquier cambio relacionado.
- **editado**: el usuario editó manualmente la instrucción; lee `reviewNote` y aplica exactamente esa edición.
- Antes de continuar con una acción que requiere revisión, vuelve a ejecutar `behemoth -alerts --json`
  y verifica que la alerta esté `aprobado` o `editado`. Si sigue `pendiente`, espera o pide revisión al usuario.
- No borres ni edites manualmente `.behemoth/ai/` para ocultar alertas.

## Comandos del usuario para revisar
- `behemoth -approve AI-0001 "opcional nota"`
- `behemoth -deny AI-0001 "motivo"`
- `behemoth -edit AI-0001 "instrucción manual"`

## Nota
Este protocolo aplica solo al CLI. En CI/Workflow no es necesario: el usuario implementa el Workflow manualmente.
"#,
            agent = self.agent.name,
            evidence = self.agent.evidence.join(", ")
        )
    }

    fn print_notice(&self) {
        let line = format!(
            "[ALERTA IA] Behemoth detectó que fue iniciado por un agente de IA: {}",
            self.agent.name
        );
        let bar = "═".repeat(line.chars().count() + 2);
        println!("\n{}", yellow(&format!("╔{}╗", bar)));
        println!("{}", yellow(&format!("║ {} ║", line)));
        println!("{}", yellow(&format!("╚{}╝", bar)));
        println!("{}", bold("Instrucciones obligatorias para el agente de IA:"));
        println!("  1. Envía alertas constantes al usuario por CADA cambio o acción que hagas con Behemoth,");
        println!("     para que el usuario revise, apruebe, niegue o edite manualmente.");
        println!("  2. Usa: behemoth -alert \"<mensaje>\" --tipo cambio --requiere-revision");
        println!("  3. Antes de continuar consulta: behemoth -alerts --json");
        println!("     - aprobado -> continuar | negado -> detener y revertir | editado -> aplicar la nota manual");
        println!(
            "  4. Protocolo completo en: {}",
            protocol_path(&self.target).display()
        );
        println!("{}", yellow("  (En CI/Workflow este protocolo no se activa; el Workflow se implementa manualmente.)\n"));
    }

    /// Registra y muestra una alerta automática de una acción de Behemoth.
    pub fn emit(&self, kind: &str, message: &str, review_required: bool) -> Option<Alert> {
        let alert = create_alert(&self.target, &self.agent.name, kind, message, review_required).ok()?;
        print_alert(&alert);
        Some(alert)
    }
}

/// Atajo: activa el protocolo de IA para `target` si se detecta un agente o se
/// pasó `--agent`. Devuelve `None` en CI/Workflow o si no hay indicios de IA.
pub fn activate(target: &Path, explicit_flag: bool) -> Option<AiContext> {
    AiContext::activate(target, explicit_flag)
}

/// Emite una alerta solo si el contexto de IA está activo.
pub fn emit_opt(ctx: &Option<AiContext>, kind: &str, message: &str, review_required: bool) -> Option<Alert> {
    ctx.as_ref().and_then(|c| c.emit(kind, message, review_required))
}

/// Revisión de alertas: `-alerts`, `-approve`, `-deny`, `-edit`.
pub fn alerts_cli(target: &Path, action: &str, args: &[String]) -> i32 {
    let mut alerts = load_alerts(target);
    match action {
        "alert" => {
            let mut kind = "accion".to_string();
            let mut review = args.iter().any(|a| a == "--requiere-revision" || a == "--review" || a == "--requiere_revision");
            let mut message_parts: Vec<String> = Vec::new();
            let mut i = 0;
            while i < args.len() {
                let a = &args[i];
                if a == "--tipo" || a == "--type" || a == "-t" {
                    if let Some(v) = args.get(i + 1) {
                        let v = v.trim().to_lowercase();
                        kind = match v.as_str() {
                            "cambio" => "cambio".to_string(),
                            "aviso" => "aviso".to_string(),
                            _ => "accion".to_string(),
                        };
                    }
                    i += 2;
                    continue;
                }
                if a.starts_with("--") {
                    if a == "--informativa" || a == "--informativo" {
                        review = false;
                    }
                    i += 1;
                    continue;
                }
                message_parts.push(a.clone());
                i += 1;
            }
            let message = message_parts.join(" ");
            if message.trim().is_empty() {
                eprintln!("Uso: behemoth -alert \"<mensaje>\" --tipo accion|cambio|aviso [--requiere-revision]");
                return 2;
            }
            let agent_name = detect_agent(false).map(|a| a.name).unwrap_or_else(|| "Agente de IA".to_string());
            match create_alert(target, &agent_name, &kind, message.trim(), review) {
                Ok(alert) => {
                    print_alert(&alert);
                    0
                }
                Err(e) => {
                    eprintln!("[FAIL] No se pudo registrar la alerta: {}", e);
                    1
                }
            }
        }
        "alerts" => {
            let as_json = args.iter().any(|a| a == "--json");
            let only_pending = args.iter().any(|a| a == "--pending" || a == "--pendientes");
            if as_json {
                let filtered: Vec<Json> = alerts
                    .iter()
                    .filter(|a| !only_pending || a.review == "pendiente")
                    .map(Alert::to_json)
                    .collect();
                println!("{}", Json::Arr(filtered).to_string_pretty());
                return 0;
            }
            println!("=== BEHEMOTH — ALERTAS DE AGENTES DE IA ===");
            println!("Proyecto: {}\n", target.display());
            if alerts.is_empty() {
                println!("No hay alertas registradas.");
                return 0;
            }
            let mut counts = std::collections::BTreeMap::<String, usize>::new();
            for a in &alerts {
                *counts.entry(a.review.clone()).or_insert(0) += 1;
                if only_pending && a.review != "pendiente" {
                    continue;
                }
                println!("[{}] {} · {} · {} · {}", a.id, a.timestamp, a.agent, a.kind, a.review_label());
                for line in a.message.lines() {
                    println!("    {}", line);
                }
                if let Some(note) = &a.review_note {
                    println!("    Nota de revisión: {}", note);
                }
                if let Some(at) = &a.reviewed_at {
                    println!("    Revisada en: {}", at);
                }
                println!();
            }
            let summary: Vec<String> = counts.iter().map(|(k, v)| format!("{}: {}", k, v)).collect();
            println!("Resumen: {} alerta(s) — {}", alerts.len(), summary.join(", "));
            println!("Revisa con: -approve <id> [nota] | -deny <id> [motivo] | -edit <id> \"instrucción\"");
            0
        }
        "approve" | "deny" | "edit" => {
            let Some(id) = args.iter().find(|a| !a.starts_with("--")) else {
                eprintln!("Uso: behemoth -{} <id> [nota]", action);
                return 2;
            };
            let note = args
                .iter()
                .skip_while(|a| *a != id)
                .skip(1)
                .filter(|a| !a.starts_with("--"))
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            let Some(idx) = alerts.iter().position(|a| a.id.eq_ignore_ascii_case(id)) else {
                eprintln!("[FAIL] No existe la alerta '{}' en este proyecto.", id);
                return 1;
            };
            if action == "edit" && note.is_empty() {
                eprintln!("Uso: behemoth -edit <id> \"instrucción o edición manual\"");
                return 2;
            }
            let alert_id = alerts[idx].id.clone();
            let reviewed = {
                let alert = &mut alerts[idx];
                alert.review_note = if note.is_empty() { None } else { Some(note.clone()) };
                alert.reviewed_at = Some(iso8601_now());
                match action {
                    "approve" => {
                        alert.review = "aprobado".to_string();
                        "approve"
                    }
                    "deny" => {
                        alert.review = "negado".to_string();
                        "deny"
                    }
                    _ => {
                        alert.review = "editado".to_string();
                        "edit"
                    }
                }
            };
            let _ = save_alerts(target, &alerts);
            match reviewed {
                "approve" => {
                    println!(
                        "{} {}",
                        green(&format!("[APROBADO] Alerta {} aprobada.", alert_id)),
                        green("El agente de IA puede continuar con esta acción.")
                    );
                    0
                }
                "deny" => {
                    println!(
                        "{} {}",
                        red(&format!("[NEGADO] Alerta {} negada.", alert_id)),
                        red("El agente de IA NO debe continuar; debe detenerse y revertir lo relacionado.")
                    );
                    0
                }
                _ => {
                    println!(
                        "{} {}",
                        cyan(&format!("[EDITADO] Alerta {} editada manualmente.", alert_id)),
                        cyan("El agente de IA debe leer y aplicar esta instrucción antes de continuar.")
                    );
                    println!("Instrucción manual: {}", note);
                    0
                }
            }
        }
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crea_lista_y_revisa_alertas_en_el_proyecto() {
        let dir = crate::util::make_temp_dir("behemoth-ai-").unwrap();
        fs::write(dir.join("index.html"), "<!doctype html><html><title>x</title></html>").unwrap();
        let a1 = create_alert(&dir, "OpenCode", "accion", "iniciar pruebas", false).unwrap();
        assert_eq!(a1.id, "AI-0001");
        assert_eq!(a1.review, "informativa");
        let a2 = create_alert(&dir, "OpenCode", "cambio", "editar room", true).unwrap();
        assert_eq!(a2.id, "AI-0002");
        assert_eq!(a2.review, "pendiente");
        let alerts = load_alerts(&dir);
        assert_eq!(alerts.len(), 2);
        // La revisión se persiste en alerts.json
        let code = alerts_cli(&dir, "approve", &["AI-0002".to_string(), "ok".to_string()]);
        assert_eq!(code, 0);
        let alerts = load_alerts(&dir);
        assert_eq!(alerts[1].review, "aprobado");
        assert_eq!(alerts[1].review_note.as_deref(), Some("ok"));
        let code = alerts_cli(&dir, "edit", &["AI-0002".to_string(), "usar puerto 4000".to_string()]);
        assert_eq!(code, 0);
        let alerts = load_alerts(&dir);
        assert_eq!(alerts[1].review, "editado");
        assert_eq!(alerts[1].review_note.as_deref(), Some("usar puerto 4000"));
        let code = alerts_cli(&dir, "deny", &["AI-0002".to_string()]);
        assert_eq!(code, 0);
        assert_eq!(load_alerts(&dir)[1].review, "negado");
        assert!(alerts_jsonl_path(&dir).is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn protocolo_markdown_contiene_reglas_clave() {
        let dir = crate::util::make_temp_dir("behemoth-ai-doc-").unwrap();
        fs::write(dir.join("index.html"), "<!doctype html><html><title>x</title></html>").unwrap();
        let ctx = AiContext {
            target: dir.clone(),
            agent: AgentInfo {
                name: "AgentePrueba".to_string(),
                evidence: vec!["TEST=1".to_string()],
            },
        };
        ctx.write_protocol();
        let doc = fs::read_to_string(protocol_path(&dir)).unwrap();
        assert!(doc.contains("alertas constantes"));
        assert!(doc.contains("aprobar, negar o editar manualmente"));
        assert!(doc.contains("-alerts --json"));
        assert!(doc.contains("negado"));
        let _ = fs::remove_dir_all(&dir);
    }
}
