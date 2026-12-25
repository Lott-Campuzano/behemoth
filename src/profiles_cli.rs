//! Subcomandos de perfiles de pruebas para `behemoth -program profile`.
//!
//! Los perfiles personalizados se guardan en `~/.behemoth/profiles.json`
//! (`BEHEMOTH_HOME/profiles.json` si se define esa variable), por lo que los
//! desinstaladores ya eliminan ese estado global. El perfil incorporado
//! `generic` no se puede modificar ni eliminar.

use crate::json::Json;
use crate::plan::DOMAINS;
use crate::profiles::{
    self, Profile, ProfileCommand, DEFAULT_COMMAND_DOMAIN, DEFAULT_COMMAND_TIMEOUT,
    GENERIC_CAPABILITIES, GENERIC_ID, MAX_COMMAND_TIMEOUT,
};
use crate::util::{bold, cyan, dim, green, iso8601_now};
use std::path::Path;

fn profile_help() {
    println!("{}", bold("Perfiles de pruebas (behemoth -program profile <subcomando>):"));
    println!("  list [--json]                     Listar perfiles (incorporado + personalizados)");
    println!("  show <id> [--json]                Ver detalle y comandos de un perfil");
    println!("  create <id> [opciones]            Crear un perfil personalizado");
    println!("  edit <id> [opciones]              Editar nombre, tipos o comandos de un perfil");
    println!("  delete <id>                       Eliminar un perfil personalizado (alias: remove, rm, eliminar, borrar)");
    println!("  reset [generic|all]               Restaurar el perfil incorporado o eliminar todos los personalizados");
    println!("  help                              Esta ayuda");
    println!();
    println!("Opciones de create/edit:");
    println!("  --name <texto>                    Nombre visible (alias: --nombre)");
    println!("  --description <texto>             Descripción (alias: --descripcion)");
    println!("  --kind <tipos>                    Tipos de proyecto separados por coma o repetidos:");
    println!("                                    any, front, back, fullstack, static, library, unknown");
    println!("                                    (si se omite en create: any; alias: --kinds, --tipo)");
    println!("  --command \"<id>=<programa> [args]\"  Añadir o reemplazar un comando de prueba por su id");
    println!("                                    (repetible; alias: --test, --comando, --set-command)");
    println!("  --command '<json>'                Igual que --command pero con el comando completo en JSON:");
    println!("                                    {{\"id\":\"e2e\",\"program\":\"npx\",\"args\":[\"playwright\",\"test\"],");
    println!("                                     \"requirement\":\"server_and_playwright\",\"full\":true,");
    println!("                                     \"timeout\":900,\"domain\":9,\"name\":\"...\",\"what\":\"...\",");
    println!("                                     \"how\":\"...\",\"why\":\"...\"}}");
    println!("  --remove-command <id>             Quitar un comando del perfil (repetible)");
    println!("  --clear-commands                  Quitar todos los comandos del perfil");
    println!("  --rename <nuevo-id>               Cambiar el identificador del perfil (solo edit)");
    println!("  --json                            Salida JSON en cualquier subcomando");
    println!();
    println!("Requisitos de un comando: none, server, playwright, server_and_playwright, node_modules, dist, ffmpeg.");
    println!("Dominios ISO: 1..={}. Tiempo máximo: 1..={} s (por defecto {}).", DOMAINS.len(), MAX_COMMAND_TIMEOUT, DEFAULT_COMMAND_TIMEOUT);
    println!("Al ejecutar: `behemoth -start --profile <id>` añade los comandos del perfil al plan del proyecto.");
    println!("Archivo de perfiles personalizados: {}", profiles::profiles_path().display());
}

fn normalize_subcommand(raw: &str) -> String {
    raw.trim().to_lowercase()
}

fn parse_flag_value(raw: &str) -> Option<(&str, &str)> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('-') {
        return None;
    }
    let (k, v) = trimmed.split_once('=')?;
    Some((k, v))
}

#[derive(Default)]
struct ProfileArgs {
    id: Option<String>,
    json: bool,
    name: Option<String>,
    description: Option<String>,
    kinds_raw: Vec<String>,
    command_specs: Vec<String>,
    remove_commands: Vec<String>,
    clear_commands: bool,
    rename: Option<String>,
}

fn parse_profile_args(args: &[String], allow_edit_flags: bool) -> Result<ProfileArgs, String> {
    let mut out = ProfileArgs::default();
    let mut i = 0;
    while i < args.len() {
        let raw = args[i].as_str();
        let (flag, inline_value) = match parse_flag_value(raw) {
            Some((k, v)) => (k, Some(v.to_string())),
            None => (raw, None),
        };
        let mut take_value = |flag_name: &str| -> Result<String, String> {
            if let Some(v) = inline_value.clone() {
                if v.trim().is_empty() {
                    return Err(format!("Falta el valor para {}", flag_name));
                }
                return Ok(v);
            }
            match args.get(i + 1) {
                Some(v) if !v.trim().is_empty() => {
                    i += 1;
                    Ok(v.clone())
                }
                _ => Err(format!("Falta el valor para {}", flag_name)),
            }
        };
        match flag {
            "--json" => {
                if inline_value.is_some() {
                    return Err("La opción --json no lleva valor.".to_string());
                }
                out.json = true;
            }
            "--name" | "--nombre" => out.name = Some(take_value(flag)?),
            "--description" | "--descripcion" | "--descripción" | "--desc" => {
                out.description = Some(take_value(flag)?);
            }
            "--kind" | "--kinds" | "--tipo" | "--tipos" => out.kinds_raw.push(take_value(flag)?),
            "--command" | "--comando" | "--test" | "--prueba" | "--set-command" | "--set-comando" => {
                out.command_specs.push(take_value(flag)?);
            }
            "--remove-command" | "--quitar-comando" | "--delete-command" | "--eliminar-comando" => {
                if !allow_edit_flags {
                    return Err("--remove-command solo se usa con `behemoth -program profile edit`.".to_string());
                }
                out.remove_commands.push(take_value(flag)?);
            }
            "--clear-commands" | "--sin-comandos" | "--clear-comandos" => {
                if inline_value.is_some() {
                    return Err("La opción --clear-commands no lleva valor.".to_string());
                }
                if !allow_edit_flags {
                    return Err("--clear-commands solo se usa con `behemoth -program profile edit`.".to_string());
                }
                out.clear_commands = true;
            }
            "--rename" | "--renombrar" | "--new-id" | "--nuevo-id" => {
                if !allow_edit_flags {
                    return Err("--rename solo se usa con `behemoth -program profile edit`.".to_string());
                }
                out.rename = Some(take_value(flag)?);
            }
            other if other.starts_with('-') => {
                return Err(format!("Opción no reconocida: '{}'. Usa `behemoth -program profile help`.", other));
            }
            positional => {
                if out.id.is_none() {
                    out.id = Some(positional.to_string());
                } else {
                    return Err(format!("Argumento sobrante: '{}'.", positional));
                }
            }
        }
        i += 1;
    }
    Ok(out)
}

/// Divide una línea de comando simple respetando comillas simples/dobles.
fn split_command(raw: &str) -> Result<Vec<String>, String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut has_token = false;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if in_single {
            if c == '\'' {
                in_single = false;
            } else {
                current.push(c);
            }
            continue;
        }
        if in_double {
            match c {
                '"' => in_double = false,
                '\\' => match chars.peek() {
                    Some('"') | Some('\\') => {
                        current.push(chars.next().unwrap());
                    }
                    _ => current.push('\\'),
                },
                _ => current.push(c),
            }
            continue;
        }
        match c {
            '\'' => {
                in_single = true;
                has_token = true;
            }
            '"' => {
                in_double = true;
                has_token = true;
            }
            '\\' => {
                match chars.peek() {
                    Some(next) if next.is_whitespace() || matches!(next, '"' | '\'' | '\\') => {
                        current.push(chars.next().unwrap());
                    }
                    _ => current.push('\\'),
                }
                has_token = true;
            }
            _ if c.is_whitespace() => {
                if has_token || !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            _ => {
                current.push(c);
                has_token = true;
            }
        }
    }
    if in_single || in_double {
        return Err("Comilla sin cerrar en el comando.".to_string());
    }
    if has_token || !current.is_empty() {
        tokens.push(current);
    }
    Ok(tokens)
}

fn parse_command_spec(raw: &str) -> Result<ProfileCommand, String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err("El comando no puede estar vacío.".to_string());
    }
    if t.starts_with('{') {
        let v = Json::parse(t).map_err(|e| format!("JSON de comando inválido: {}", e))?;
        return ProfileCommand::from_json(&v);
    }
    let (raw_id, raw_cmd) = t
        .split_once('=')
        .ok_or_else(|| "Formato de comando inválido: usa `id=programa [args]` o un objeto JSON.".to_string())?;
    let id = profiles::normalize_command_id(raw_id)?;
    let tokens = split_command(raw_cmd.trim())?;
    if tokens.is_empty() {
        return Err(format!("El comando '{}' no indica ningún programa.", id));
    }
    let program = tokens[0].clone();
    let args = tokens[1..].to_vec();
    Ok(ProfileCommand {
        id: id.clone(),
        name: id,
        program,
        args,
        requirement: "none".to_string(),
        requires_full: false,
        timeout_secs: DEFAULT_COMMAND_TIMEOUT,
        domain: DEFAULT_COMMAND_DOMAIN,
        what: String::new(),
        how: String::new(),
        why: String::new(),
    })
}

fn fail(msg: &str, code: i32) -> i32 {
    eprintln!("[FAIL] {}", msg);
    code
}

fn load_custom() -> Result<Vec<Profile>, i32> {
    let path = profiles::profiles_path();
    profiles::load_custom_from(&path).map_err(|e| {
        eprintln!("[FAIL] {}", e);
        1
    })
}

fn save_custom(profiles_list: &[Profile], action: &str, quiet: bool) -> Result<(), i32> {
    let path = profiles::profiles_path();
    match profiles::save_custom_to(&path, profiles_list) {
        Ok(()) => {
            if !quiet {
                println!("{} {}", green("[OK]"), action);
                println!("  Guardado en: {}", path.display());
            }
            Ok(())
        }
        Err(e) => Err(fail(&e, 1)),
    }
}

fn print_command(cmd: &ProfileCommand, index: usize) {
    println!(
        "  {}. {} · {}",
        index,
        cmd.effective_name(),
        dim(&format!("[{}]", cmd.id))
    );
    println!("     Comando: {}", cmd.command_line());
    println!(
        "     Dominio: {} · requisito: {} · timeout: {} s · solo --full: {}",
        DOMAINS[cmd.domain.saturating_sub(1).min(DOMAINS.len() - 1)],
        cmd.requirement,
        cmd.timeout_secs,
        if cmd.requires_full { "sí" } else { "no" }
    );
    println!("     Qué busca: {}", cmd.effective_what());
    println!("     Cómo se evalúa: {}", cmd.effective_how());
    println!("     Por qué se evalúa así: {}", cmd.effective_why());
}

fn print_profile_human(p: &Profile, path: &Path) {
    println!("{}", bold(&format!("=== BEHEMOTH — PERFIL DE PRUEBAS '{}' ===", p.id)));
    println!("  Nombre: {}", p.effective_name());
    println!("  Descripción: {}", if p.description.trim().is_empty() { "(sin descripción)" } else { p.description.trim() });
    println!("  Tipos de proyecto: {}", p.kinds_label());
    println!("  Origen: {} ({})", p.source_label(), if p.builtin { GENERIC_ID } else { &p.id });
    println!("  Actualizado: {}", p.updated_at.clone().unwrap_or_else(|| "(incorporado al binario)".to_string()));
    println!("  Archivo: {}", path.display());
    println!();
    if p.is_generic() {
        println!("{}", cyan("── Pruebas del perfil incorporado ──"));
        for (title, detail) in GENERIC_CAPABILITIES {
            println!("  - {}: {}", title, detail);
        }
        println!("  - Además añade los comandos de perfiles personalizados cuando se usa `--profile <id>`.");
    }
    println!("{}", cyan(&format!("── Comandos propios del perfil ({}) ──", p.commands.len())));
    if p.commands.is_empty() {
        if p.is_generic() {
            println!("  (ninguno; el perfil incorporado usa la detección genérica del proyecto)");
        } else {
            println!("  (ninguno; añade comandos con `behemoth -program profile edit {} --command \"id=programa args\"`)", p.id);
        }
    } else {
        for (i, cmd) in p.commands.iter().enumerate() {
            print_command(cmd, i + 1);
        }
    }
    if !p.is_generic() {
        println!();
        println!("  Para ejecutarlo: behemoth -start --profile {}", p.id);
    }
}

fn list_profiles(as_json: bool) -> i32 {
    let all = match profiles::list_profiles() {
        Ok(v) => v,
        Err(e) => return fail(&e, 1),
    };
    let path = profiles::profiles_path();
    if as_json {
        let doc = Json::obj(vec![
            ("storePath", Json::s(path.to_string_lossy().to_string())),
            ("profiles", Json::Arr(all.iter().map(|p| p.to_json()).collect())),
        ]);
        println!("{}", doc.to_string_pretty());
        return 0;
    }
    println!("{}", bold("=== BEHEMOTH — PERFILES DE PRUEBAS ==="));
    println!("Archivo de perfiles personalizados: {}", path.display());
    println!();
    for p in &all {
        println!(
            "  - {} [{}] · {} · tipos: {} · {} comando(s)",
            p.id,
            p.source_label(),
            p.effective_name(),
            p.kinds_label(),
            p.commands.len()
        );
        if !p.description.trim().is_empty() {
            println!("      {}", p.description.trim());
        }
    }
    println!();
    println!("Crea un perfil con: behemoth -program profile create <id> --kind <tipos> --command \"id=programa args\"");
    println!("Detalle de uno: behemoth -program profile show <id> · Ayuda: behemoth -program profile help");
    0
}

fn show_profile(args: &[String]) -> i32 {
    let as_json = args.iter().any(|a| a == "--json");
    let id = args.iter().find(|a| !a.starts_with('-')).map(|s| s.as_str());
    let Some(raw_id) = id else {
        return fail("Falta el identificador del perfil. Uso: behemoth -program profile show <id> [--json]", 2);
    };
    match profiles::find_profile(raw_id) {
        Ok(Some(p)) => {
            if as_json {
                println!("{}", p.to_json().to_string_pretty());
            } else {
                print_profile_human(&p, &profiles::profiles_path());
            }
            0
        }
        Ok(None) => fail(
            &format!(
                "No existe el perfil '{}'. Lista los disponibles con `behemoth -program profile list`.",
                raw_id
            ),
            1,
        ),
        Err(e) => fail(&e, 1),
    }
}

fn create_profile(args: &[String]) -> i32 {
    let parsed = match parse_profile_args(args, false) {
        Ok(p) => p,
        Err(e) => return fail(&e, 2),
    };
    let Some(raw_id) = parsed.id.as_deref() else {
        return fail("Falta el identificador del perfil. Uso: behemoth -program profile create <id> [opciones]", 2);
    };
    let id = match profiles::normalize_profile_id(raw_id) {
        Ok(id) => id,
        Err(e) => return fail(&e, 2),
    };
    let mut custom = match load_custom() {
        Ok(v) => v,
        Err(code) => return code,
    };
    if custom.iter().any(|p| p.id == id) {
        return fail(
            &format!(
                "Ya existe el perfil '{}'. Edítalo con `behemoth -program profile edit {}` o elige otro id.",
                id, id
            ),
            1,
        );
    }
    let kinds = if parsed.kinds_raw.is_empty() {
        vec!["any".to_string()]
    } else {
        match profiles::normalize_kinds(&parsed.kinds_raw) {
            Ok(k) => k,
            Err(e) => return fail(&e, 2),
        }
    };
    let mut commands: Vec<ProfileCommand> = Vec::new();
    for spec in &parsed.command_specs {
        let cmd = match parse_command_spec(spec) {
            Ok(c) => c,
            Err(e) => return fail(&e, 2),
        };
        upsert_command(&mut commands, cmd);
    }
    let profile = Profile {
        id: id.clone(),
        name: parsed.name.clone().unwrap_or_else(|| id.clone()),
        description: parsed.description.clone().unwrap_or_default(),
        kinds,
        commands,
        updated_at: Some(iso8601_now()),
        builtin: false,
    };
    custom.push(profile.clone());
    if let Err(code) = save_custom(&custom, &format!("Perfil '{}' creado.", id), parsed.json) {
        return code;
    }
    if parsed.json {
        println!("{}", profile.to_json().to_string_pretty());
    } else {
        println!("  Tipos: {} · comandos: {}", profile.kinds_label(), profile.commands.len());
        println!("  Para ejecutarlo: behemoth -start --profile {}", profile.id);
    }
    0
}

fn edit_profile(args: &[String]) -> i32 {
    let parsed = match parse_profile_args(args, true) {
        Ok(p) => p,
        Err(e) => return fail(&e, 2),
    };
    let Some(raw_id) = parsed.id.as_deref() else {
        return fail("Falta el identificador del perfil. Uso: behemoth -program profile edit <id> [opciones]", 2);
    };
    let id = match profiles::lookup_id(raw_id) {
        id if id == GENERIC_ID => {
            return fail(
                "El perfil incorporado 'generic' no se puede editar. Crea un perfil personalizado con `behemoth -program profile create`.",
                2,
            )
        }
        _ => match profiles::normalize_profile_id(raw_id) {
            Ok(id) => id,
            Err(e) => return fail(&e, 2),
        },
    };
    let mut custom = match load_custom() {
        Ok(v) => v,
        Err(code) => return code,
    };
    let Some(pos) = custom.iter().position(|p| p.id == id) else {
        return fail(
            &format!("No existe el perfil '{}'. Créalo con `behemoth -program profile create {}`.", id, id),
            1,
        );
    };
    let mut changed = false;
    if let Some(rename_raw) = parsed.rename.as_deref() {
        let new_id = match profiles::normalize_profile_id(rename_raw) {
            Ok(v) => v,
            Err(e) => return fail(&e, 2),
        };
        if new_id != id {
            if custom.iter().any(|p| p.id == new_id) {
                return fail(&format!("Ya existe el perfil '{}'; elige otro identificador.", new_id), 1);
            }
            custom[pos].id = new_id;
            changed = true;
        }
    }
    let profile = &mut custom[pos];
    if let Some(name) = parsed.name.clone() {
        profile.name = name;
        changed = true;
    }
    if let Some(desc) = parsed.description.clone() {
        profile.description = desc;
        changed = true;
    }
    if !parsed.kinds_raw.is_empty() {
        match profiles::normalize_kinds(&parsed.kinds_raw) {
            Ok(k) => {
                profile.kinds = k;
                changed = true;
            }
            Err(e) => return fail(&e, 2),
        }
    }
    if parsed.clear_commands {
        profile.commands.clear();
        changed = true;
    }
    for raw_cmd_id in &parsed.remove_commands {
        let cmd_id = match profiles::normalize_command_id(raw_cmd_id) {
            Ok(c) => c,
            Err(e) => return fail(&e, 2),
        };
        let before = profile.commands.len();
        profile.commands.retain(|c| c.id != cmd_id);
        if profile.commands.len() == before {
            eprintln!("[AVISO] El comando '{}' no existía en el perfil '{}'.", cmd_id, profile.id);
        } else {
            changed = true;
        }
    }
    for spec in &parsed.command_specs {
        let cmd = match parse_command_spec(spec) {
            Ok(c) => c,
            Err(e) => return fail(&e, 2),
        };
        upsert_command(&mut profile.commands, cmd);
        changed = true;
    }
    if !changed {
        return fail("Nada que editar: indica --name, --description, --kind, --command, --remove-command, --clear-commands o --rename.", 2);
    }
    profile.updated_at = Some(iso8601_now());
    let final_profile = profile.clone();
    if let Err(code) = save_custom(&custom, &format!("Perfil '{}' actualizado.", final_profile.id), parsed.json) {
        return code;
    }
    if parsed.json {
        println!("{}", final_profile.to_json().to_string_pretty());
    } else {
        println!("  Tipos: {} · comandos: {}", final_profile.kinds_label(), final_profile.commands.len());
    }
    0
}

fn delete_profile(args: &[String]) -> i32 {
    let as_json = args.iter().any(|a| a == "--json");
    let Some(raw_id) = args.iter().find(|a| !a.starts_with('-')).map(|s| s.as_str()) else {
        return fail("Falta el identificador del perfil. Uso: behemoth -program profile delete <id>", 2);
    };
    if profiles::lookup_id(raw_id) == GENERIC_ID {
        return fail(
            "El perfil incorporado 'generic' no se puede eliminar; siempre está disponible para cualquier proyecto.",
            2,
        );
    }
    let id = match profiles::normalize_profile_id(raw_id) {
        Ok(id) => id,
        Err(e) => return fail(&e, 2),
    };
    let mut custom = match load_custom() {
        Ok(v) => v,
        Err(code) => return code,
    };
    let before = custom.len();
    custom.retain(|p| p.id != id);
    if custom.len() == before {
        return fail(&format!("No existe el perfil '{}'.", id), 1);
    }
    if let Err(code) = save_custom(&custom, &format!("Perfil '{}' eliminado.", id), as_json) {
        return code;
    }
    if as_json {
        let doc = Json::obj(vec![
            ("deleted", Json::Bool(true)),
            ("id", Json::s(id)),
            (
                "profiles",
                Json::Arr(profiles::list_profiles().unwrap_or_default().iter().map(|p| p.to_json()).collect()),
            ),
        ]);
        println!("{}", doc.to_string_pretty());
    }
    0
}

fn reset_profiles(args: &[String]) -> i32 {
    let as_json = args.iter().any(|a| a == "--json");
    let target_arg = args.iter().find(|a| !a.starts_with('-')).map(|s| s.to_lowercase());
    let custom = match load_custom() {
        Ok(v) => v,
        Err(code) => return code,
    };
    match target_arg.as_deref() {
        None => {
            if let Err(code) = save_custom(&custom, &format!("Perfil incorporado '{}' restaurado a su definición de fábrica.", GENERIC_ID), as_json) {
                return code;
            }
            if as_json {
                let g = profiles::generic_profile();
                println!("{}", g.to_json().to_string_pretty());
            } else {
                println!("  El perfil incorporado '{}' siempre se carga desde el binario y no se puede sobrescribir.", GENERIC_ID);
            }
            0
        }
        Some("all") | Some("todo") | Some("todos") | Some("todas") | Some("*") => {
            let removed = custom.len();
            if let Err(code) = save_custom(&[], &format!("Perfiles personalizados eliminados: {} (el incorporado '{}' sigue disponible).", removed, GENERIC_ID), as_json) {
                return code;
            }
            if as_json {
                let doc = Json::obj(vec![
                    ("reset", Json::s("all")),
                    ("removed", Json::Int(removed as i64)),
                    ("generic", profiles::generic_profile().to_json()),
                ]);
                println!("{}", doc.to_string_pretty());
            }
            0
        }
        Some(raw) => {
            if profiles::lookup_id(raw) == GENERIC_ID {
                if let Err(code) = save_custom(&custom, &format!("Perfil incorporado '{}' restaurado a su definición de fábrica.", GENERIC_ID), as_json) {
                    return code;
                }
                if as_json {
                    println!("{}", profiles::generic_profile().to_json().to_string_pretty());
                }
                0
            } else {
                fail(
                    &format!(
                        "Solo se puede restablecer el perfil incorporado ('reset' o 'reset generic') o eliminar todos los personalizados ('reset all'). Para '{}' usa `behemoth -program profile delete {}` o edítalo.",
                        raw, raw
                    ),
                    2,
                )
            }
        }
    }
}

fn upsert_command(commands: &mut Vec<ProfileCommand>, cmd: ProfileCommand) {
    if let Some(existing) = commands.iter_mut().find(|c| c.id == cmd.id) {
        *existing = cmd;
    } else {
        commands.push(cmd);
    }
}

/// `behemoth -program profile <subcomando>` (alias en español: `perfil`).
pub fn profile_cli(args: &[String]) -> i32 {
    let wants_help = args
        .first()
        .map(|f| matches!(f.as_str(), "help" | "ayuda" | "--help" | "-h" | "-help"))
        .unwrap_or(false)
        || args.iter().any(|a| matches!(a.as_str(), "--help" | "-h" | "-help"));
    if wants_help {
        profile_help();
        return 0;
    }
    let Some(first) = args.first() else {
        return list_profiles(false);
    };
    if first == "--json" && args.len() == 1 {
        return list_profiles(true);
    }
    let cmd = normalize_subcommand(first);
    let rest = &args[1..];
    match cmd.as_str() {
        "list" | "ls" | "listar" | "show-all" | "todos" => {
            list_profiles(rest.iter().any(|a| a == "--json"))
        }
        "show" | "info" | "ver" | "mostrar" | "detail" | "detalle" => show_profile(rest),
        "create" | "new" | "add" | "crear" | "nuevo" | "anadir" | "añadir" => create_profile(rest),
        "edit" | "update" | "set" | "editar" | "actualizar" | "modificar" => edit_profile(rest),
        "delete" | "remove" | "rm" | "del" | "eliminar" | "borrar" | "quitar" => delete_profile(rest),
        "reset" | "restore" | "restaurar" | "restablecer" => reset_profiles(rest),
        "path" | "ruta" => {
            println!("{}", profiles::profiles_path().display());
            0
        }
        other => {
            eprintln!("[FAIL] Subcomando de perfil no reconocido: '{}'.", other);
            profile_help();
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divide_comandos_con_comillas() {
        assert_eq!(split_command("npm run lint").unwrap(), vec!["npm", "run", "lint"]);
        assert_eq!(
            split_command("node -e \"console.log('hola mundo')\"").unwrap(),
            vec!["node", "-e", "console.log('hola mundo')"]
        );
        assert!(split_command("npm \"sin cerrar").is_err());
    }

    #[test]
    fn parsea_comando_shorthand_y_json() {
        let cmd = parse_command_spec("lint=npm run lint").unwrap();
        assert_eq!(cmd.id, "lint");
        assert_eq!(cmd.program, "npm");
        assert_eq!(cmd.args, vec!["run", "lint"]);
        assert_eq!(cmd.requirement, "none");
        assert_eq!(cmd.domain, DEFAULT_COMMAND_DOMAIN);
        assert!(parse_command_spec("sin-igual").is_err());
        assert!(parse_command_spec("=npm test").is_err());
        let json = parse_command_spec(r#"{"id":"unit","program":"cargo","args":["test"],"requirement":"none","domain":2,"timeout":120}"#).unwrap();
        assert_eq!(json.program, "cargo");
        assert_eq!(json.timeout_secs, 120);
    }

    #[test]
    fn upsert_reemplaza_por_id() {
        let mut cmds = vec![parse_command_spec("lint=npm run lint").unwrap()];
        upsert_command(&mut cmds, parse_command_spec("lint=npm run lint:fix").unwrap());
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0].args, vec!["run", "lint:fix"]);
        upsert_command(&mut cmds, parse_command_spec("test=npm test").unwrap());
        assert_eq!(cmds.len(), 2);
    }

    #[test]
    fn parsea_argumentos_de_perfil() {
        let args: Vec<String> = vec![
            "api".to_string(),
            "--name".to_string(),
            "API".to_string(),
            "--kind=back,fullstack".to_string(),
            "--command".to_string(),
            "unit=cargo test".to_string(),
            "--json".to_string(),
        ];
        let p = parse_profile_args(&args, false).unwrap();
        assert_eq!(p.id.as_deref(), Some("api"));
        assert_eq!(p.name.as_deref(), Some("API"));
        assert_eq!(p.kinds_raw, vec!["back,fullstack"]);
        assert_eq!(p.command_specs, vec!["unit=cargo test"]);
        assert!(p.json);
        let bad = parse_profile_args(&["x".to_string(), "--rename".to_string(), "y".to_string()], false);
        assert!(bad.is_err());
        let bad2 = parse_profile_args(&["x".to_string(), "--desconocido".to_string()], true);
        assert!(bad2.is_err());
    }

    #[test]
    fn constantes_del_perfil_generico() {
        assert_eq!(crate::profiles::ALL_KINDS.len(), 6);
        assert!(!GENERIC_CAPABILITIES.is_empty());
    }
}
