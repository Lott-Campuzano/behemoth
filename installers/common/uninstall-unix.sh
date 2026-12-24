#!/bin/sh
# Desinstalador POSIX de Behemoth para Linux y macOS (sin Wrench).
# Elimina el binario, lanzadores, documentacion instalada, entradas PATH,
# estado del usuario, logs globales, recursos Docker y directorios .behemoth.
set -u

DRY_RUN=0
KEEP_PROJECT_DATA=0
KEEP_DOCKER=0
PREFIX_ARG=""
SEARCH_ROOT_ARG=""

usage() {
  cat <<'EOF'
Uso: behemoth-uninstall [opciones]   (o ./install.sh --uninstall / .run --uninstall)

Desinstala Behemoth y elimina todos sus rastros: binario, lanzador
behemoth-uninstall, documentacion, bloques PATH, estado ~/.behemoth,
alertas fuera de proyecto, logs globales, temporales, contenedores/imagen
Docker de Behemoth y directorios .behemoth de proyectos bajo el home.

Opciones:
  --prefix <ruta>       Prefijo donde se instalo Behemoth (se detecta solo)
  --search-root <ruta>  Ruta adicional donde buscar directorios .behemoth
  --keep-project-data   Conserva los directorios .behemoth de los proyectos
  --keep-docker         No elimina contenedores ni imagen Docker de Behemoth
  --dry-run             Muestra lo que se eliminaria sin modificar nada
  -h, --help            Muestra esta ayuda

Si la instalacion es del sistema (/usr/local o /usr), ejecuta con sudo:
  sudo behemoth-uninstall
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --keep-project-data)
      KEEP_PROJECT_DATA=1
      shift
      ;;
    --keep-docker)
      KEEP_DOCKER=1
      shift
      ;;
    --prefix)
      if [ "$#" -lt 2 ]; then
        echo "[FAIL] Falta la ruta despues de --prefix" >&2
        exit 2
      fi
      PREFIX_ARG="$2"
      shift 2
      ;;
    --prefix=*)
      PREFIX_ARG="${1#--prefix=}"
      shift
      ;;
    --search-root)
      if [ "$#" -lt 2 ]; then
        echo "[FAIL] Falta la ruta despues de --search-root" >&2
        exit 2
      fi
      if [ -z "$SEARCH_ROOT_ARG" ]; then
        SEARCH_ROOT_ARG="$2"
      else
        SEARCH_ROOT_ARG="$SEARCH_ROOT_ARG
$2"
      fi
      shift 2
      ;;
    --search-root=*)
      val="${1#--search-root=}"
      if [ -z "$SEARCH_ROOT_ARG" ]; then
        SEARCH_ROOT_ARG="$val"
      else
        SEARCH_ROOT_ARG="$SEARCH_ROOT_ARG
$val"
      fi
      shift
      ;;
    -h|--help|help)
      usage
      exit 0
      ;;
    *)
      echo "[FAIL] Opcion no reconocida: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
SELF_PATH="$SCRIPT_DIR/$(basename "$0")"
FAILED=0
SEEN_PREFIXES=""
SEEN_DOCS=""

say_ok() { printf '[OK] %s\n' "$*"; }
say_info() { printf '[INFO] %s\n' "$*"; }
say_warn() { printf '[AVISO] %s\n' "$*" >&2; }
say_dry() { printf '[DRY-RUN] Se eliminaria: %s\n' "$*"; }
say_fail() {
  printf '[FAIL] %s\n' "$*" >&2
  FAILED=1
}

# Home del usuario real aunque el desinstalador se ejecute con sudo.
REAL_HOME="${HOME:-}"
TARGET_HOME="$REAL_HOME"
TARGET_USER="${SUDO_USER:-}"
if [ -n "$TARGET_USER" ] && [ "$TARGET_USER" != "root" ]; then
  H=""
  if command -v getent >/dev/null 2>&1; then
    H=$(getent passwd "$TARGET_USER" 2>/dev/null | cut -d: -f6 || true)
  fi
  if [ -z "$H" ] && command -v dscl >/dev/null 2>&1; then
    H=$(dscl . -read "/Users/$TARGET_USER" NFSHomeDirectory 2>/dev/null | awk '{print $2}' || true)
  fi
  if [ -n "$H" ]; then
    TARGET_HOME="$H"
  fi
fi

remove_path() {
  raw="$1"
  label="${2:-$raw}"
  [ -n "$raw" ] || return 0
  if [ ! -e "$raw" ] && [ ! -L "$raw" ]; then
    return 0
  fi
  case "$raw" in
    "/"|"."|".."|"")
      say_fail "Ruta rechazada por seguridad: '$raw'"
      return 1
      ;;
  esac
  if [ "$DRY_RUN" -eq 1 ]; then
    say_dry "$label"
    return 0
  fi
  if rm -rf "$raw" 2>/dev/null && [ ! -e "$raw" ] && [ ! -L "$raw" ]; then
    say_ok "Eliminado: $label"
  else
    say_fail "No se pudo eliminar: $label (si requiere permisos, ejecuta con sudo)"
  fi
}

is_behemoth_bin() {
  bin="$1"
  [ -f "$bin" ] && [ -x "$bin" ] || return 1
  ver=$("$bin" --version 2>/dev/null | head -n 1 || true)
  case "$ver" in
    behemoth\ *) return 0 ;;
    *) return 1 ;;
  esac
}

is_our_uninstaller_file() {
  f="$1"
  [ -f "$f" ] || return 1
  grep -Fq "Desinstalador POSIX de Behemoth" "$f" 2>/dev/null
}

clean_rc_file() {
  rc="$1"
  [ -f "$rc" ] || return 0
  if ! grep -Fq "# behemoth-path" "$rc" 2>/dev/null; then
    return 0
  fi
  if [ "$DRY_RUN" -eq 1 ]; then
    say_dry "bloque PATH de Behemoth en $rc"
    return 0
  fi
  tmp="${rc}.behemoth-tmp.$$"
  if awk '
    { lines[NR] = $0; n = NR }
    END {
      for (i = 1; i <= n; i++) {
        if (lines[i] == "# behemoth-path" && i + 1 <= n && lines[i + 1] ~ /^export PATH=/) {
          skip[i] = 1
          skip[i + 1] = 1
          if (i > 1 && lines[i - 1] == "") skip[i - 1] = 1
        }
      }
      for (i = 1; i <= n; i++) if (!(i in skip)) print lines[i]
    }
  ' "$rc" > "$tmp" 2>/dev/null; then
    if [ ! -s "$tmp" ]; then
      if rm -f "$rc" 2>/dev/null; then
        say_ok "Bloque PATH eliminado de $rc (archivo vacio retirado)"
      else
        say_fail "No se pudo retirar $rc"
      fi
    elif cat "$tmp" > "$rc" 2>/dev/null; then
      say_ok "Bloque PATH eliminado de $rc"
    else
      say_fail "No se pudo actualizar $rc"
    fi
  else
    say_fail "No se pudo preparar la limpieza de $rc"
  fi
  rm -f "$tmp" 2>/dev/null || true
}

clean_path_blocks() {
  [ -n "$TARGET_HOME" ] || return 0
  for rc in \
    "$TARGET_HOME/.profile" \
    "$TARGET_HOME/.bashrc" \
    "$TARGET_HOME/.bash_profile" \
    "$TARGET_HOME/.bash_login" \
    "$TARGET_HOME/.zshrc" \
    "$TARGET_HOME/.zprofile"; do
    clean_rc_file "$rc"
  done
}

clean_state_data() {
  # Estado de -unbox: ~/.behemoth (o BEHEMOTH_HOME)
  if [ -n "$TARGET_HOME" ]; then
    remove_path "$TARGET_HOME/.behemoth" "$TARGET_HOME/.behemoth"
  fi
  if [ -n "${BEHEMOTH_HOME:-}" ]; then
    custom_home="${BEHEMOTH_HOME%/}"
    if [ -n "$custom_home" ] && [ "$custom_home" != "$TARGET_HOME/.behemoth" ]; then
      remove_path "$custom_home" "$custom_home (BEHEMOTH_HOME)"
    fi
  fi

  # Alertas de IA fuera de proyecto y estado XDG.
  if [ -n "${LOCALAPPDATA:-}" ]; then
    remove_path "${LOCALAPPDATA%/}/behemoth" "${LOCALAPPDATA%/}/behemoth"
  fi
  if [ -n "${XDG_STATE_HOME:-}" ]; then
    remove_path "${XDG_STATE_HOME%/}/behemoth" "${XDG_STATE_HOME%/}/behemoth"
  fi
  if [ -n "$TARGET_HOME" ]; then
    remove_path "$TARGET_HOME/.local/state/behemoth" "$TARGET_HOME/.local/state/behemoth"
  fi

  # Carpeta global de logs: <Documentos>/Behemoth/logs.
  if [ -n "${BEHEMOTH_GLOBAL_LOGS_DIR:-}" ]; then
    custom_logs="${BEHEMOTH_GLOBAL_LOGS_DIR%/}"
    if [ -n "$custom_logs" ]; then
      remove_path "$custom_logs" "$custom_logs (BEHEMOTH_GLOBAL_LOGS_DIR)"
      parent=$(dirname "$custom_logs" 2>/dev/null || true)
      if [ -n "$parent" ] && [ -d "$parent" ] && [ "$(basename "$parent" 2>/dev/null | tr '[:upper:]' '[:lower:]')" = "behemoth" ]; then
        if [ "$DRY_RUN" -eq 0 ] && [ -z "$(ls -A "$parent" 2>/dev/null)" ]; then
          remove_path "$parent" "$parent"
        fi
      fi
    fi
  fi

  docs_list=""
  if [ -n "${OneDrive:-}" ]; then
    docs_list="${OneDrive%/}/Documents
${OneDrive%/}/Documentos"
  fi
  xdg_docs_file=""
  if [ -n "$TARGET_HOME" ]; then
    xdg_docs_file="$TARGET_HOME/.config/user-dirs.dirs"
    docs_list="$docs_list
$TARGET_HOME/OneDrive/Documents
$TARGET_HOME/OneDrive/Documentos
$TARGET_HOME/Documents
$TARGET_HOME/Documentos"
  fi
  if [ -n "$xdg_docs_file" ] && [ -f "$xdg_docs_file" ]; then
    xdg_docs=$(awk -F'"' '/^[[:space:]]*XDG_DOCUMENTS_DIR="/ { print $2; exit }' "$xdg_docs_file" 2>/dev/null || true)
    if [ -n "$xdg_docs" ]; then
      xdg_docs=$(printf '%s\n' "$xdg_docs" | sed "s|\\\$HOME|$TARGET_HOME|g")
      docs_list="$docs_list
$xdg_docs"
    fi
  fi

  while IFS= read -r doc; do
    [ -n "$doc" ] || continue
    doc="${doc%/}"
    [ -n "$doc" ] || continue
    case "
$SEEN_DOCS
" in
      *"
$doc
"*) continue ;;
    esac
    SEEN_DOCS="$SEEN_DOCS
$doc"
    logs="$doc/Behemoth/logs"
    if [ -e "$logs" ] || [ -L "$logs" ]; then
      remove_path "$logs" "$logs"
    fi
    base="$doc/Behemoth"
    if [ -d "$base" ]; then
      if [ "$DRY_RUN" -eq 1 ]; then
        if [ ! -e "$logs" ]; then
          # Solo se anuncia si quedo vacia tras quitar logs.
          entries=$(ls -A "$base" 2>/dev/null | wc -l | tr -d ' ')
          if [ "$entries" -eq 0 ]; then
            say_dry "$base"
          fi
        elif [ -z "$(ls -A "$base" 2>/dev/null | grep -vx 'logs' || true)" ]; then
          say_dry "$base"
        fi
      elif [ -z "$(ls -A "$base" 2>/dev/null)" ]; then
        remove_path "$base" "$base"
      fi
    fi
  done <<EOF
$docs_list
EOF

  # Temporales propios (make_temp_dir crea behemoth-* y el fallback de IA crea behemoth/).
  tmp_base="${TMPDIR:-/tmp}"
  tmp_base="${tmp_base%/}"
  [ -n "$tmp_base" ] || tmp_base="/"
  if [ "$tmp_base" = "/" ]; then
    tmp_glob_prefix="/"
  else
    tmp_glob_prefix="$tmp_base/"
  fi
  for p in "${tmp_glob_prefix}behemoth" "${tmp_glob_prefix}"behemoth-*; do
    if [ -e "$p" ] || [ -L "$p" ]; then
      remove_path "$p" "$p (temporal)"
    fi
  done
}

clean_project_data() {
  if [ "$KEEP_PROJECT_DATA" -eq 1 ]; then
    say_info "Datos .behemoth de proyectos conservados (--keep-project-data)"
    return 0
  fi

  # Proyecto actual y directorios superiores.
  cur=$(pwd 2>/dev/null || true)
  while [ -n "$cur" ]; do
    cand="$cur/.behemoth"
    if [ -e "$cand" ] || [ -L "$cand" ]; then
      remove_path "$cand" "datos de proyecto $cand"
    fi
    [ "$cur" = "/" ] && break
    parent=$(dirname "$cur" 2>/dev/null || true)
    [ -n "$parent" ] || break
    [ "$parent" = "$cur" ] && break
    cur="$parent"
  done

  roots=""
  if [ -n "$TARGET_HOME" ]; then
    roots="$TARGET_HOME"
  fi
  if [ -n "$SEARCH_ROOT_ARG" ]; then
    roots="$roots
$SEARCH_ROOT_ARG"
  fi
  if [ -z "$roots" ]; then
    return 0
  fi

  while IFS= read -r root; do
    [ -n "$root" ] || continue
    [ -d "$root" ] || continue
    found=$(find "$root" \
      \( -type d \( -name node_modules -o -name .git -o -name target -o -name vendor \
        -o -name Library -o -name .cache -o -name .cargo -o -name .rustup \
        -o -name .npm -o -name .nvm -o -name .gradle -o -name .m2 \
        -o -name .vscode -o -name AppData -o -name .local -o -name .Trash \
        -o -name ".Trash-*" -o -name "System Volume Information" \) -prune \) \
      -o \( -type d -name .behemoth -prune -print \) 2>/dev/null || true)
    while IFS= read -r hit; do
      [ -n "$hit" ] || continue
      remove_path "$hit" "datos de proyecto $hit"
    done <<EOF
$found
EOF
  done <<EOF
$roots
EOF
}

clean_docker() {
  if [ "$KEEP_DOCKER" -eq 1 ]; then
    say_info "Recursos Docker de Behemoth conservados (--keep-docker)"
    return 0
  fi
  if ! command -v docker >/dev/null 2>&1; then
    return 0
  fi
  if [ "$DRY_RUN" -eq 1 ]; then
    say_dry "contenedores Docker con label behemoth.room=true e imagen behemoth-room:local (si Docker esta activo)"
    return 0
  fi
  if ! docker info >/dev/null 2>&1; then
    return 0
  fi
  ids=$(docker ps -aq --filter "label=behemoth.room=true" 2>/dev/null | tr -d '\r' || true)
  if [ -n "$ids" ]; then
    old_ifs=$IFS
    IFS='
'
    removed=0
    for cid in $ids; do
      [ -n "$cid" ] || continue
      if docker rm -f "$cid" >/dev/null 2>&1; then
        removed=$((removed + 1))
      fi
    done
    IFS=$old_ifs
    if [ "$removed" -gt 0 ]; then
      say_ok "Contenedores Docker de Behemoth eliminados: $removed"
    else
      say_warn "No se pudieron eliminar los contenedores Docker de Behemoth"
    fi
  fi
  if docker image inspect behemoth-room:local >/dev/null 2>&1; then
    if docker image rm -f behemoth-room:local >/dev/null 2>&1; then
      say_ok "Imagen Docker eliminada: behemoth-room:local"
    else
      say_warn "No se pudo eliminar la imagen Docker behemoth-room:local"
    fi
  fi
}

is_our_uninstaller_install() {
  prefix="$1"
  [ -d "$prefix/share/behemoth" ] && return 0
  [ -d "$prefix/share/doc/behemoth" ] && return 0
  [ -f "$prefix/bin/behemoth-uninstall" ] && is_our_uninstaller_file "$prefix/bin/behemoth-uninstall" && return 0
  return 1
}

process_prefix() {
  raw="$1"
  [ -n "$raw" ] || return 0
  p="${raw%/}"
  [ -n "$p" ] || p="/"
  case "
$SEEN_PREFIXES
" in
    *"
$p
"*) return 0 ;;
  esac
  SEEN_PREFIXES="$SEEN_PREFIXES
$p"

  bin="$p/bin/behemoth"
  if [ -e "$bin" ] || [ -L "$bin" ]; then
    if is_behemoth_bin "$bin" || is_our_uninstaller_install "$p"; then
      remove_path "$bin" "binario $bin"
    else
      say_info "No se elimina $bin: no parece el binario de Behemoth"
    fi
  fi

  uninstaller_bin="$p/bin/behemoth-uninstall"
  if [ -e "$uninstaller_bin" ] || [ -L "$uninstaller_bin" ]; then
    if is_our_uninstaller_file "$uninstaller_bin" || is_our_uninstaller_install "$p"; then
      remove_path "$uninstaller_bin" "desinstalador $uninstaller_bin"
    fi
  fi

  remove_path "$p/share/behemoth" "archivos instalados $p/share/behemoth"
  remove_path "$p/share/doc/behemoth" "documentacion $p/share/doc/behemoth"
  remove_path "$p/share/behemoth-LICENSE" "licencia $p/share/behemoth-LICENSE"
  remove_path "$p/share/behemoth-INSTALACION.txt" "guia $p/share/behemoth-INSTALACION.txt"
}

# Prefijo implicito segun donde vive este script.
DETECTED_PREFIX=""
case "$SCRIPT_DIR" in
  */share/behemoth)
    DETECTED_PREFIX="${SCRIPT_DIR%/share/behemoth}"
    ;;
esac
case "$SELF_PATH" in
  */bin/behemoth-uninstall)
    DETECTED_PREFIX="${SELF_PATH%/bin/behemoth-uninstall}"
    ;;
esac

clean_state_data
clean_project_data
clean_docker
clean_path_blocks

prefix_list="$PREFIX_ARG
$DETECTED_PREFIX
${BEHEMOTH_PREFIX:-}
$TARGET_HOME/.local
/usr/local
/usr"
while IFS= read -r pref; do
  [ -n "$pref" ] || continue
  process_prefix "$pref"
done <<EOF
$prefix_list
EOF

# Recibo del instalador .pkg de macOS.
if command -v pkgutil >/dev/null 2>&1; then
  if pkgutil --pkgs 2>/dev/null | grep -Fxq "com.lottcampuzano.behemoth"; then
    if [ "$DRY_RUN" -eq 1 ]; then
      say_dry "recibo macOS com.lottcampuzano.behemoth (pkgutil --forget)"
    elif pkgutil --forget "com.lottcampuzano.behemoth" >/dev/null 2>&1; then
      say_ok "Recibo de macOS eliminado: com.lottcampuzano.behemoth"
    else
      say_warn "No se pudo olvidar el recibo macOS; ejecuta: sudo pkgutil --forget com.lottcampuzano.behemoth"
    fi
  fi
fi

# Registro del paquete .deb de Linux.
if command -v dpkg-query >/dev/null 2>&1; then
  dpkg_status=$(dpkg-query -W -f='${Status}' behemoth 2>/dev/null || true)
  case "$dpkg_status" in
    *"install ok installed"*)
      if [ "$DRY_RUN" -eq 1 ]; then
        say_dry "registro dpkg del paquete behemoth (dpkg --purge)"
      elif [ "$(id -u)" -eq 0 ]; then
        if dpkg --purge behemoth >/dev/null 2>&1; then
          say_ok "Registro dpkg del paquete behemoth purgado"
        else
          say_warn "No se pudo purgar el paquete dpkg; ejecuta: sudo dpkg --purge behemoth"
        fi
      else
        say_warn "Queda el registro dpkg del paquete; ejecuta: sudo dpkg --purge behemoth"
      fi
      ;;
  esac
fi

if [ "$FAILED" -ne 0 ]; then
  echo "[FAIL] La desinstalacion termino con errores. Revisa los mensajes anteriores." >&2
  exit 1
fi
if [ "$DRY_RUN" -eq 1 ]; then
  echo "[OK] Simulacion completada. No se modifico nada."
else
  echo "[OK] Behemoth desinstalado sin rastros."
fi
