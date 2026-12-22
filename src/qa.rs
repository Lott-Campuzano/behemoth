//! Runner reutilizable de los 13 Dominios de Calidad y Seguridad
//! alineado con ISO/IEC 25010 e ISO/IEC 27001 (`behemoth qa`).
//! Puerto fiel de `bin/run-qa.mjs`.

use crate::json::Json;
use crate::scanner::scan_project_supply_chain;
use crate::util::{iso8601_now, run_command, CommandSpec, CmdOutput, OUTPUT_TAIL_LIMIT};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct QaCheck {
    pub name: String,
    pub ok: bool,
    pub detail: String,
    pub extra: Vec<(String, Json)>,
}

pub struct QaReport {
    pub target: PathBuf,
    pub executed_at: String,
    pub checks: Vec<QaCheck>,
    pub passed: bool,
}

impl QaReport {
    pub fn to_json(&self) -> Json {
        let checks_json: Vec<Json> = self
            .checks
            .iter()
            .map(|c| {
                let mut pairs: Vec<(String, Json)> = vec![
                    ("name".to_string(), Json::s(c.name.clone())),
                    ("status".to_string(), Json::s(if c.ok { "PASS" } else { "FAIL" })),
                    ("detail".to_string(), Json::s(c.detail.clone())),
                ];
                pairs.extend(c.extra.iter().cloned());
                Json::Obj(pairs)
            })
            .collect();
        let total = self.checks.len() as i64;
        let passed = self.checks.iter().filter(|c| c.ok).count() as i64;
        Json::obj(vec![
            (
                "standard",
                Json::Arr(vec![
                    Json::s("ISO/IEC 25010:2023"),
                    Json::s("ISO/IEC 27001:2022"),
                ]),
            ),
            ("target", Json::s(self.target.to_string_lossy().to_string())),
            ("executedAt", Json::s(self.executed_at.clone())),
            ("checks", Json::Arr(checks_json)),
            (
                "summary",
                Json::obj(vec![
                    ("total", Json::Int(total)),
                    ("passed", Json::Int(passed)),
                    ("failed", Json::Int(total - passed)),
                ]),
            ),
            ("passed", Json::Bool(self.passed)),
        ])
    }
}

fn record(report: &mut QaReport, name: &str, ok: bool, detail: &str, extra: Vec<(String, Json)>) {
    println!("  [{}] {} — {}", if ok { "PASS" } else { "FAIL" }, name, detail);
    if !ok {
        report.passed = false;
    }
    report.checks.push(QaCheck {
        name: name.to_string(),
        ok,
        detail: detail.to_string(),
        extra,
    });
}

fn run_node_suite(script_path: &Path, target_dir: &Path) -> CmdOutput {
    let args = vec![script_path.to_string_lossy().to_string()];
    let spec = CommandSpec::new("node", &args, target_dir).timeout(Duration::from_secs(15 * 60));
    let result = run_command(&spec);
    if !result.stdout.is_empty() {
        print!("{}", result.stdout);
        if !result.stdout.ends_with('\n') {
            println!();
        }
    }
    if !result.stderr.is_empty() {
        eprint!("{}", result.stderr);
        if !result.stderr.ends_with('\n') {
            eprintln!();
        }
    }
    result
}

fn failure_detail(prefix: &str, run: &CmdOutput) -> String {
    let reason = if let Some(err) = &run.error {
        format!("error de ejecución: {}", err)
    } else if run.timed_out {
        "tiempo de espera agotado".to_string()
    } else if let Some(signal) = &run.signal {
        format!("terminado por señal {}", signal)
    } else {
        format!("exit code {}", run.exit_code.unwrap_or(-1))
    };
    format!("{} ({}, {} ms)", prefix, reason, run.duration_ms)
}

fn suite_extra(run: &CmdOutput) -> Vec<(String, Json)> {
    vec![
        ("exitCode".to_string(), Json::opt_i(run.exit_code.map(|c| c as i64))),
        ("signal".to_string(), Json::opt_s(run.signal.clone())),
        ("durationMs".to_string(), Json::Int(run.duration_ms as i64)),
        ("outputTail".to_string(), Json::s(run.output_tail())),
    ]
}

/// Ejecuta la compuerta QA ISO sobre `target_dir` y devuelve el reporte.
/// Si `print` es false no imprime la salida de las suites hijas (útil en tests).
pub fn build_qa_report(target_dir: &Path, print: bool) -> QaReport {
    let mut report = QaReport {
        target: target_dir.to_path_buf(),
        executed_at: iso8601_now(),
        checks: Vec::new(),
        passed: true,
    };

    if print {
        println!("=== BEHEMOTH — SEGURIDAD Y QA (ISO/IEC 25010 / ISO/IEC 27001) ===\nObjetivo: {}\n", target_dir.display());
    }

    // 1. Escaneo Anti-Malware y Supply Chain
    let supply_findings = scan_project_supply_chain(target_dir);
    let supply_detail = if supply_findings.is_empty() {
        "Sin scripts/binarios sospechosos ni hooks peligrosos".to_string()
    } else {
        supply_findings.join("; ")
    };
    record(
        &mut report,
        "Anti-Malware, Doble Extensión y Supply-Chain",
        supply_findings.is_empty(),
        &supply_detail,
        vec![("findings".to_string(), Json::str_arr(&supply_findings))],
    );

    // 2. Política de seguridad
    let has_security_doc = target_dir.join("SECURITY.md").is_file();
    record(
        &mut report,
        "Política de seguridad (SECURITY.md)",
        has_security_doc,
        if has_security_doc { "Presente" } else { "Falta SECURITY.md" },
        vec![],
    );

    // 3. CodeRabbit
    let has_coderabbit = target_dir.join(".coderabbit.yaml").is_file();
    record(
        &mut report,
        "Revisión automatizada (.coderabbit.yaml)",
        has_coderabbit,
        if has_coderabbit {
            "Configurado"
        } else {
            "Recomendado copiar templates/.coderabbit.yaml"
        },
        vec![],
    );

    // 4. Suite 13 dominios del proyecto
    let project_qa = target_dir.join("scripts").join("qa-suite.mjs");
    if project_qa.is_file() {
        let run = run_node_suite(&project_qa, target_dir);
        let ok = run.ok;
        let detail = if ok {
            format!("13/13 dominios aprobados ({} ms)", run.duration_ms)
        } else {
            failure_detail("Al menos un dominio falló; bloqueado pase a producción", &run)
        };
        record(&mut report, "Suite de 13 dominios ISO del proyecto", ok, &detail, suite_extra(&run));
    } else {
        record(
            &mut report,
            "Suite específica scripts/qa-suite.mjs",
            true,
            "No aplica (modo genérico)",
            vec![],
        );
    }

    // 5. Pruebas unitarias si existen
    let unit_tests = target_dir.join("scripts").join("unit-tests.mjs");
    if unit_tests.is_file() {
        let run = run_node_suite(&unit_tests, target_dir);
        let ok = run.ok;
        let detail = if ok {
            format!("100% aprobadas ({} ms)", run.duration_ms)
        } else {
            failure_detail("Fallo en pruebas unitarias", &run)
        };
        record(
            &mut report,
            "Pruebas unitarias de seguridad y negocio",
            ok,
            &detail,
            suite_extra(&run),
        );
    }

    report
}

/// Implementación del subcomando `behemoth qa`.
pub fn qa_cli(args: &[String]) -> i32 {
    let target = args
        .iter()
        .position(|a| a == "--target")
        .and_then(|i| args.get(i + 1))
        .map(|t| {
            let p = PathBuf::from(t);
            if p.is_absolute() {
                p
            } else {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(p)
            }
        })
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let json_out = args
        .iter()
        .position(|a| a == "--json" || a == "--report")
        .and_then(|i| args.get(i + 1))
        .map(|j| {
            let p = PathBuf::from(j);
            if p.is_absolute() {
                p
            } else {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(p)
            }
        });

    let report = build_qa_report(&target, true);

    if let Some(json_path) = &json_out {
        if let Some(parent) = json_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::write(json_path, format!("{}\n", report.to_json().to_string_pretty())) {
            Ok(()) => println!("\nReporte JSON guardado en: {}", json_path.display()),
            Err(e) => eprintln!("[FAIL] No se pudo escribir el reporte {}: {}", json_path.display(), e),
        }
    }

    let total = report.checks.len();
    let passed = report.checks.iter().filter(|c| c.ok).count();
    println!(
        "\nResumen: {}/{} comprobaciones aprobadas.\nDICTAMEN FINAL: {}",
        passed,
        total,
        if report.passed {
            "APROBADO (apto para promover desde test)"
        } else {
            "BLOQUEADO EN RAMA test"
        }
    );
    if report.passed {
        0
    } else {
        1
    }
}

/// Expone el límite usado para pruebas de integración.
#[allow(dead_code)]
pub const QA_OUTPUT_TAIL_LIMIT: usize = OUTPUT_TAIL_LIMIT;
