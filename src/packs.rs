//! Packs de pruebas incrustados en el binario (sin dependencias externas).
//! Incluye las suites descubiertas en los repositorios públicos del autor:
//! frequencia, filmix, nostalgia-ui y wrench, además de las suites propias
//! de Behemoth (Escáner, QA ISO, contraste dual y benchmark multimedia).

use crate::util::work_dir;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub struct PackFile {
    pub rel: &'static str,
    pub content: &'static str,
}

pub struct Pack {
    pub id: &'static str,
    pub title: &'static str,
    pub files: &'static [PackFile],
    /// Subdirectorios que necesitan overlay propio (p. ej. packages/* de nostalgia-ui).
    pub nested_overlays: &'static [&'static str],
}

macro_rules! pack_file {
    ($rel:expr, $path:expr) => {
        PackFile {
            rel: $rel,
            content: include_str!($path),
        }
    };
}

pub const FREQUENCIA_FILES: &[PackFile] = &[
    pack_file!("scripts/qa-suite.mjs", "../packs/frequencia/scripts/qa-suite.mjs"),
    pack_file!("scripts/unit-tests.mjs", "../packs/frequencia/scripts/unit-tests.mjs"),
    pack_file!("scripts/security-check.mjs", "../packs/frequencia/scripts/security-check.mjs"),
    pack_file!("scripts/load-test.mjs", "../packs/frequencia/scripts/load-test.mjs"),
    pack_file!("scripts/audio-voices-check.mjs", "../packs/frequencia/scripts/audio-voices-check.mjs"),
    pack_file!("scripts/media-benchmark.mjs", "../packs/frequencia/scripts/media-benchmark.mjs"),
    pack_file!("tests/customizer-globals.spec.ts", "../packs/frequencia/tests/customizer-globals.spec.ts"),
    pack_file!("tests/a11y-contrast.spec.ts", "../packs/frequencia/tests/a11y-contrast.spec.ts"),
];

pub const FILMIX_FILES: &[PackFile] = &[
    pack_file!("scripts/qa-suite.mjs", "../packs/filmix/scripts/qa-suite.mjs"),
    pack_file!("scripts/unit-tests.mjs", "../packs/filmix/scripts/unit-tests.mjs"),
    pack_file!("tools/validate.mjs", "../packs/filmix/tools/validate.mjs"),
    pack_file!("tools/catalog.mjs", "../packs/filmix/tools/catalog.mjs"),
    pack_file!("tools/discover-daily.mjs", "../packs/filmix/tools/discover-daily.mjs"),
    pack_file!("tools/check-links.mjs", "../packs/filmix/tools/check-links.mjs"),
    pack_file!("tools/check-media.mjs", "../packs/filmix/tools/check-media.mjs"),
    pack_file!("tools/behemoth/LICENSE", "../packs/filmix/tools/behemoth/LICENSE"),
    pack_file!("tools/behemoth/README.md", "../packs/filmix/tools/behemoth/README.md"),
    pack_file!("tools/behemoth/FLMX.md", "../packs/filmix/tools/behemoth/FLMX.md"),
    pack_file!("tools/behemoth/package.json", "../packs/filmix/tools/behemoth/package.json"),
    pack_file!("tools/behemoth/bin/run-qa.mjs", "../packs/filmix/tools/behemoth/bin/run-qa.mjs"),
    pack_file!("tools/behemoth/bin/scan-malware.mjs", "../packs/filmix/tools/behemoth/bin/scan-malware.mjs"),
    pack_file!("tests/e2e/a11y-contrast.spec.ts", "../packs/filmix/tests/e2e/a11y-contrast.spec.ts"),
    pack_file!("tests/e2e/site-controls.spec.ts", "../packs/filmix/tests/e2e/site-controls.spec.ts"),
    pack_file!("playwright.config.ts", "../packs/filmix/playwright.config.ts"),
];

pub const NOSTALGIA_UI_FILES: &[PackFile] = &[
    pack_file!("tests/presets-wcag-apca.test.ts", "../packs/nostalgia-ui/tests/presets-wcag-apca.test.ts"),
    pack_file!("tests/audaz-engine.test.ts", "../packs/nostalgia-ui/tests/audaz-engine.test.ts"),
    pack_file!("tests/tailwind-engine.test.ts", "../packs/nostalgia-ui/tests/tailwind-engine.test.ts"),
    pack_file!(
        "packages/react-nostalgia/tests/react-nostalgia.test.ts",
        "../packs/nostalgia-ui/packages/react-nostalgia/tests/react-nostalgia.test.ts"
    ),
    pack_file!(
        "packages/nostalgia-css/tests/nostalgia-css.test.mjs",
        "../packs/nostalgia-ui/packages/nostalgia-css/tests/nostalgia-css.test.mjs"
    ),
    pack_file!(
        "packages/nostalgia-css/tests/motion.test.mjs",
        "../packs/nostalgia-ui/packages/nostalgia-css/tests/motion.test.mjs"
    ),
];

pub const WRENCH_FILES: &[PackFile] = &[
    pack_file!("tests/wrench.test.ts", "../packs/wrench/tests/wrench.test.ts"),
];

pub const PACKS: &[Pack] = &[
    Pack {
        id: "frequencia",
        title: "La Freqüencia — QA ISO, unitarias, seguridad HTTP, carga, voces, multimedia y E2E",
        files: FREQUENCIA_FILES,
        nested_overlays: &[],
    },
    Pack {
        id: "filmix",
        title: "Filmix (FLMX) — QA ISO, unitarias, validador de catálogo, enlaces/medios y E2E",
        files: FILMIX_FILES,
        nested_overlays: &[],
    },
    Pack {
        id: "nostalgia-ui",
        title: "Nostalgia UI — presets WCAG/APCA, motores Audaz/Tailwind, React y CSS",
        files: NOSTALGIA_UI_FILES,
        nested_overlays: &["packages/react-nostalgia", "packages/nostalgia-css"],
    },
    Pack {
        id: "wrench",
        title: "Wrench — instalador, doctor y normalización de stack",
        files: WRENCH_FILES,
        nested_overlays: &[],
    },
];

pub fn get_pack(id: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.id == id)
}

pub fn total_embedded_files() -> usize {
    PACKS.iter().map(|p| p.files.len()).sum()
}

#[cfg(windows)]
fn link_dir(src: &Path, dst: &Path) -> bool {
    if dst.exists() {
        return true;
    }
    // Junctions NTFS no requieren privilegios de administrador.
    let status = std::process::Command::new("cmd")
        .args([
            "/C",
            "mklink",
            "/J",
            &dst.to_string_lossy().to_string(),
            &src.to_string_lossy().to_string(),
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    matches!(status, Ok(s) if s.success()) && dst.exists()
}

#[cfg(unix)]
fn link_dir(src: &Path, dst: &Path) -> bool {
    if dst.exists() {
        return true;
    }
    std::os::unix::fs::symlink(src, dst).is_ok()
}

#[cfg(not(any(windows, unix)))]
fn link_dir(_src: &Path, _dst: &Path) -> bool {
    false
}

fn copy_dir_recursive(src: &Path, dst: &Path, depth: usize) -> Result<(), String> {
    if depth > 6 {
        return Ok(());
    }
    fs::create_dir_all(dst).map_err(|e| format!("no se pudo crear {}: {}", dst.display(), e))?;
    let entries = fs::read_dir(src).map_err(|e| format!("no se pudo leer {}: {}", src.display(), e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name == "node_modules" || name == ".git" {
            continue;
        }
        let to = dst.join(&name);
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.is_dir() {
            if !link_dir(&path, &to) {
                copy_dir_recursive(&path, &to, depth + 1)?;
            }
        } else if meta.is_file() {
            let _ = fs::copy(&path, &to);
        }
    }
    Ok(())
}

/// Refleja el contenido de `src_dir` dentro de `ws_dir` mediante enlaces/copias,
/// sin sobrescribir archivos propios del pack. `skip` contiene nombres a omitir.
fn overlay_dir(src_dir: &Path, ws_dir: &Path, skip: &[&str]) -> Result<(), String> {
    if !src_dir.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(ws_dir).map_err(|e| format!("no se pudo crear {}: {}", ws_dir.display(), e))?;
    let entries = fs::read_dir(src_dir).map_err(|e| format!("no se pudo leer {}: {}", src_dir.display(), e))?;
    for entry in entries.flatten() {
        let name_os = entry.file_name();
        let name = name_os.to_string_lossy().to_string();
        if skip.iter().any(|s| *s == name) {
            continue;
        }
        let src = entry.path();
        let dst = ws_dir.join(&name_os);
        if dst.exists() {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&src) else { continue };
        if meta.is_dir() {
            if !link_dir(&src, &dst) {
                copy_dir_recursive(&src, &dst, 0)?;
            }
        } else if meta.is_file() {
            let _ = fs::copy(&src, &dst);
        }
    }
    Ok(())
}

#[cfg(windows)]
fn is_link_like(meta: &fs::Metadata, path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 || meta.file_type().is_symlink() || path.is_symlink()
}

#[cfg(unix)]
fn is_link_like(meta: &fs::Metadata, _path: &Path) -> bool {
    meta.file_type().is_symlink()
}

#[cfg(not(any(windows, unix)))]
fn is_link_like(meta: &fs::Metadata, _path: &Path) -> bool {
    meta.file_type().is_symlink()
}

fn remove_link_only(path: &Path, is_dir: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        if is_dir {
            let status = std::process::Command::new("cmd")
                .args(["/C", "rmdir", &path.to_string_lossy().to_string()])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            if matches!(status, Ok(s) if s.success()) {
                return Ok(());
            }
        }
        fs::remove_file(path).map_err(|e| format!("no se pudo quitar enlace {}: {}", path.display(), e))
    }
    #[cfg(not(windows))]
    {
        let _ = is_dir;
        fs::remove_file(path).map_err(|e| format!("no se pudo quitar enlace {}: {}", path.display(), e))
    }
}

fn remove_dir_safe_inner(dir: &Path) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("no se pudo leer {}: {}", dir.display(), e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if is_link_like(&meta, &path) {
            let looks_dir = meta.is_dir() || path.is_dir();
            remove_link_only(&path, looks_dir)?;
        } else if meta.is_dir() {
            remove_dir_safe_inner(&path)?;
            let _ = fs::remove_dir(&path);
        } else {
            let _ = fs::remove_file(&path);
        }
    }
    Ok(())
}

/// Elimina un directorio de trabajo sin seguir enlaces simbólicos ni junctions
/// (nunca toca el contenido real del proyecto auditado).
pub fn remove_dir_safe(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let meta = fs::symlink_metadata(dir).map_err(|e| format!("no se pudo inspeccionar {}: {}", dir.display(), e))?;
    if is_link_like(&meta, dir) {
        return remove_link_only(dir, true);
    }
    remove_dir_safe_inner(dir)?;
    fs::remove_dir(dir).map_err(|e| format!("no se pudo eliminar {}: {}", dir.display(), e))
}

/// Materializa un pack en `<target>/.behemoth/work/packs/<id>` con los archivos
/// incrustados y un overlay del proyecto objetivo para resolver rutas relativas.
pub fn materialize_pack(pack: &Pack, target: &Path) -> Result<PathBuf, String> {
    let ws = work_dir(target).join("packs").join(pack.id);
    if ws.exists() {
        let _ = remove_dir_safe(&ws);
    }
    fs::create_dir_all(&ws).map_err(|e| format!("no se pudo crear {}: {}", ws.display(), e))?;
    for file in pack.files {
        let dest = ws.join(file.rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("no se pudo crear {}: {}", parent.display(), e))?;
        }
        fs::write(&dest, file.content).map_err(|e| format!("no se pudo escribir {}: {}", dest.display(), e))?;
    }
    overlay_dir(
        target,
        &ws,
        &[".git", ".behemoth", "node_modules", "target", "dist", "build"],
    )?;
    for nested in pack.nested_overlays {
        let src = target.join(nested);
        let dst = ws.join(nested);
        overlay_dir(&src, &dst, &["tests", "node_modules"])?;
    }
    Ok(ws)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_incrustados_tienen_archivos_esperados() {
        assert_eq!(PACKS.len(), 4);
        assert!(total_embedded_files() >= 25);
        let freq = get_pack("frequencia").unwrap();
        assert!(freq.files.iter().any(|f| f.rel == "scripts/qa-suite.mjs"));
        assert!(freq.files.iter().any(|f| f.rel == "scripts/unit-tests.mjs"));
        let filmix = get_pack("filmix").unwrap();
        assert!(filmix.files.iter().any(|f| f.rel == "tools/validate.mjs"));
        let nost = get_pack("nostalgia-ui").unwrap();
        assert!(nost.files.iter().any(|f| f.rel == "tests/presets-wcag-apca.test.ts"));
        let wrench = get_pack("wrench").unwrap();
        assert!(wrench.files.iter().any(|f| f.rel == "tests/wrench.test.ts"));
        for pack in PACKS {
            for file in pack.files {
                assert!(!file.content.is_empty(), "{}/{} vacío", pack.id, file.rel);
            }
        }
    }
}
