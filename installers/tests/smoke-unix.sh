#!/usr/bin/env bash
# Prueba de humo de los instaladores POSIX de Behemoth (Linux/macOS).
# Usa un HOME, TMPDIR y XDG_STATE_HOME aislados dentro de un sandbox temporal.
# No modifica la instalacion real del usuario; opcionalmente prueba Docker.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TARBALL=""
RUN_FILE=""
TEST_DOCKER=0
KEEP_SANDBOX=0

usage() {
  cat <<'EOF'
Uso: smoke-unix.sh [--tarball RUTA] [--run RUTA] [--test-docker] [--keep-sandbox]
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --tarball)
      [ "$#" -ge 2 ] || { echo "[FAIL] Falta la ruta de --tarball" >&2; exit 2; }
      TARBALL="$2"
      shift 2
      ;;
    --run)
      [ "$#" -ge 2 ] || { echo "[FAIL] Falta la ruta de --run" >&2; exit 2; }
      RUN_FILE="$2"
      shift 2
      ;;
    --test-docker)
      TEST_DOCKER=1
      shift
      ;;
    --keep-sandbox)
      KEEP_SANDBOX=1
      shift
      ;;
    -h|--help)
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

if [ -z "$TARBALL" ]; then
  TARBALL="$(ls -1t "$ROOT"/dist/behemoth-*-linux-*.tar.gz 2>/dev/null | head -n 1 || true)"
fi
if [ -z "$TARBALL" ] || [ ! -f "$TARBALL" ]; then
  echo "[FAIL] No se encontro el .tar.gz de Linux. Ejecuta installers/linux/build-linux.sh o pasa --tarball." >&2
  exit 1
fi
TARBALL="$(cd "$(dirname "$TARBALL")" && pwd)/$(basename "$TARBALL")"

if [ -z "$RUN_FILE" ]; then
  RUN_FILE="$(ls -1t "$ROOT"/dist/behemoth-*-linux-*-installer.run 2>/dev/null | head -n 1 || true)"
fi
if [ -n "$RUN_FILE" ]; then
  if [ ! -f "$RUN_FILE" ]; then
    echo "[FAIL] No se encontro el instalador .run: $RUN_FILE" >&2
    exit 1
  fi
  RUN_FILE="$(cd "$(dirname "$RUN_FILE")" && pwd)/$(basename "$RUN_FILE")"
fi

CHECKS=0
SUCCESS=0
ok() {
  CHECKS=$((CHECKS + 1))
  printf '[OK] %s\n' "$*"
}
info() { printf '[INFO] %s\n' "$*"; }
warn() { printf '[AVISO] %s\n' "$*"; }
fail() {
  printf '[FAIL] %s\n' "$*" >&2
  exit 1
}
assert_removed() {
  path="$1"
  if [ -e "$path" ] || [ -L "$path" ]; then
    fail "Sigue existiendo: $path"
  fi
  ok "Sin rastro: $path"
}
assert_exists() {
  path="$1"
  if [ ! -e "$path" ]; then
    fail "Falta: $path"
  fi
  ok "Existe: $path"
}

SANDBOX="$(mktemp -d "${TMPDIR:-/tmp}/bhm-smoke.XXXXXX")"
HOME_DIR="$SANDBOX/home"
LOCAL_DIR="$HOME_DIR/.local"
BIN_DIR="$LOCAL_DIR/bin"
SHARE_DIR="$LOCAL_DIR/share/behemoth"
WORK_DIR="$SANDBOX/work"
TMP_BASE="$SANDBOX/tmp"
XDG_DIR="$SANDBOX/xdg"
ONEDRIVE_DIR="$SANDBOX/OneDrive"
CUSTOM_HOME="$SANDBOX/extra/behemoth-home"
CUSTOM_LOGS="$SANDBOX/custom-logs/behemoth/logs"
CUSTOM_LOGS_PARENT="$SANDBOX/custom-logs/behemoth"
OUTSIDE_PROJECT="$SANDBOX/outside-project"
OUTSIDE_CWD="$OUTSIDE_PROJECT/sub/deep"
EXTRA_ROOT="$SANDBOX/extra-projects"
EXTRA_PROJECT="$EXTRA_ROOT/app"
PRUNED_FILE="$HOME_DIR/projects/demo/node_modules/pkg/.behemoth/keep.txt"
RC_ORIGINAL="$SANDBOX/rc-original"
DOCKER_ACTIVE=0
DOCKER_ORIGINAL_EXISTED=0
DOCKER_PRESERVE_TAG=""
DOCKER_TEST_IMAGE=""
DOCKER_CONTAINER="behemoth-smoke-unix-room"

RUN_OUT=""
RUN_RC=0
run_capture() {
  set +e
  RUN_OUT=$("$@" 2>&1)
  RUN_RC=$?
  set -e
}
run_capture_in() {
  dir="$1"
  shift
  set +e
  RUN_OUT=$(cd "$dir" && "$@" 2>&1)
  RUN_RC=$?
  set -e
}
expect_ok() {
  desc="$1"
  shift
  run_capture "$@"
  if [ "$RUN_RC" -ne 0 ]; then
    printf '%s\n' "$RUN_OUT"
    fail "$desc (codigo $RUN_RC)"
  fi
  if printf '%s\n' "$RUN_OUT" | grep -Fq '[FAIL]'; then
    printf '%s\n' "$RUN_OUT"
    fail "$desc produjo mensajes [FAIL]"
  fi
  ok "$desc"
}
expect_ok_in() {
  dir="$1"
  desc="$2"
  shift 2
  run_capture_in "$dir" "$@"
  if [ "$RUN_RC" -ne 0 ]; then
    printf '%s\n' "$RUN_OUT"
    fail "$desc (codigo $RUN_RC)"
  fi
  if printf '%s\n' "$RUN_OUT" | grep -Fq '[FAIL]'; then
    printf '%s\n' "$RUN_OUT"
    fail "$desc produjo mensajes [FAIL]"
  fi
  ok "$desc"
}
run_stdout() { printf '%s\n' "$RUN_OUT"; }

list_tmp() {
  for p in "$TMP_BASE"/* "$TMP_BASE"/.[!.]* "$TMP_BASE"/..?*; do
    [ -e "$p" ] || [ -L "$p" ] || continue
    basename "$p"
  done | sort
}

cleanup_docker() {
  [ "$DOCKER_ACTIVE" -eq 1 ] || return 0
  docker rm -f "$DOCKER_CONTAINER" >/dev/null 2>&1 || true
  if [ "$DOCKER_ORIGINAL_EXISTED" -eq 1 ]; then
    if [ -n "$DOCKER_PRESERVE_TAG" ] && docker image inspect "$DOCKER_PRESERVE_TAG" >/dev/null 2>&1; then
      docker tag "$DOCKER_PRESERVE_TAG" "behemoth-room:local" >/dev/null 2>&1 || true
      docker image rm -f "$DOCKER_PRESERVE_TAG" >/dev/null 2>&1 || true
    fi
  else
    docker image rm -f "behemoth-room:local" >/dev/null 2>&1 || true
  fi
}

cleanup() {
  cleanup_docker || true
  if [ "$SUCCESS" -eq 1 ] && [ "$KEEP_SANDBOX" -eq 0 ]; then
    rm -rf "$SANDBOX"
  else
    printf '[INFO] Sandbox conservado para diagnostico: %s\n' "$SANDBOX"
  fi
}
trap cleanup EXIT

cleanup_docker_on_signal() {
  cleanup_docker || true
  exit 130
}
trap cleanup_docker_on_signal INT TERM

prepare_docker() {
  [ "$TEST_DOCKER" -eq 1 ] || return 0
  if ! command -v docker >/dev/null 2>&1; then
    warn "Docker no esta instalado; se omite la prueba de limpieza Docker"
    return 0
  fi
  if ! docker info >/dev/null 2>&1; then
    info "Docker no esta activo; se omite la prueba de limpieza Docker"
    return 0
  fi
  DOCKER_ACTIVE=1
  DOCKER_PRESERVE_TAG="behemoth-room:smoke-preserve-$$"
  if docker image inspect "behemoth-room:local" >/dev/null 2>&1; then
    DOCKER_ORIGINAL_EXISTED=1
    docker tag "behemoth-room:local" "$DOCKER_PRESERVE_TAG" >/dev/null || fail "No se pudo preservar la imagen behemoth-room:local"
    DOCKER_TEST_IMAGE="behemoth-room:local"
  else
    DOCKER_ORIGINAL_EXISTED=0
    first_image="$(docker images -q | head -n 1 || true)"
    if [ -z "$first_image" ]; then
      warn "Docker no tiene imagenes locales; se omite la prueba de limpieza Docker"
      DOCKER_ACTIVE=0
      return 0
    fi
    DOCKER_TEST_IMAGE="$first_image"
    docker tag "$first_image" "behemoth-room:local" >/dev/null || fail "No se pudo crear behemoth-room:local para la prueba"
  fi
  docker rm -f "$DOCKER_CONTAINER" >/dev/null 2>&1 || true
  if docker run -d --name "$DOCKER_CONTAINER" --label behemoth.room=true "$DOCKER_TEST_IMAGE" sleep 600 >/dev/null 2>&1; then
    ok "Docker de prueba preparado (imagen $DOCKER_TEST_IMAGE)"
  else
    warn "No se pudo crear el contenedor Docker de prueba; se omite la prueba Docker"
    cleanup_docker || true
    DOCKER_ACTIVE=0
  fi
}

assert_docker_preserved() {
  [ "$DOCKER_ACTIVE" -eq 1 ] || return 0
  docker image inspect "behemoth-room:local" >/dev/null 2>&1 || fail "[$1] --keep-docker no conservo la imagen behemoth-room:local"
  ok "[$1] --keep-docker conserva la imagen behemoth-room:local"
  ctrs="$(docker ps -aq --filter 'label=behemoth.room=true' || true)"
  if [ -z "$ctrs" ]; then
    fail "[$1] --keep-docker no conservo el contenedor Docker de Behemoth"
  fi
  ok "[$1] --keep-docker conserva contenedores Docker de Behemoth"
}

assert_docker_removed() {
  [ "$DOCKER_ACTIVE" -eq 1 ] || return 0
  if docker image inspect "behemoth-room:local" >/dev/null 2>&1; then
    fail "[$1] La imagen behemoth-room:local no fue eliminada"
  fi
  ok "[$1] Imagen Docker behemoth-room:local eliminada"
  ctrs="$(docker ps -aq --filter 'label=behemoth.room=true' || true)"
  if [ -n "$ctrs" ]; then
    fail "[$1] Quedaron contenedores Docker con label behemoth.room=true"
  fi
  ok "[$1] Contenedores Docker con label behemoth.room=true eliminados"
}

new_fixtures() {
  mkdir -p \
    "$HOME_DIR/.behemoth" \
    "$HOME_DIR/projects/demo/.behemoth" \
    "$HOME_DIR/projects/demo/node_modules/pkg/.behemoth" \
    "$HOME_DIR/Documents/Behemoth/logs" \
    "$HOME_DIR/OneDrive/Documents/Behemoth/logs" \
    "$HOME_DIR/.local/state/behemoth/ai-outside-project" \
    "$ONEDRIVE_DIR/Documents/Behemoth/logs" \
    "$XDG_DIR/behemoth/ai-outside-project" \
    "$TMP_BASE/behemoth" \
    "$TMP_BASE/behemoth-test-123" \
    "$CUSTOM_HOME" \
    "$CUSTOM_LOGS" \
    "$OUTSIDE_PROJECT/.behemoth/logs" \
    "$OUTSIDE_CWD" \
    "$EXTRA_PROJECT/.behemoth"
  printf '{}\n' > "$HOME_DIR/.behemoth/unbox.json"
  printf 'log\n' > "$HOME_DIR/.behemoth/unbox.log"
  printf '[]\n' > "$HOME_DIR/.local/state/behemoth/ai-outside-project/alerts.json"
  printf '{}\n' > "$HOME_DIR/projects/demo/.behemoth/room.json"
  printf 'preservar\n' > "$PRUNED_FILE"
  printf 'log\n' > "$HOME_DIR/Documents/Behemoth/logs/global.log"
  printf 'log\n' > "$HOME_DIR/OneDrive/Documents/Behemoth/logs/global.log"
  printf 'log\n' > "$ONEDRIVE_DIR/Documents/Behemoth/logs/global.log"
  printf 'log\n' > "$CUSTOM_LOGS/global.log"
  printf '{}\n' > "$CUSTOM_HOME/unbox.json"
  printf 'log\n' > "$CUSTOM_HOME/unbox.log"
  printf '[]\n' > "$XDG_DIR/behemoth/ai-outside-project/alerts.json"
  printf 'tmp\n' > "$TMP_BASE/behemoth/junk.txt"
  printf 'tmp\n' > "$TMP_BASE/behemoth-test-123/junk.txt"
  printf 'conservar\n' > "$TMP_BASE/unrelated.tmp"
  printf 'log\n' > "$OUTSIDE_PROJECT/.behemoth/logs/proyecto.log"
  printf '{}\n' > "$EXTRA_PROJECT/.behemoth/room.json"
}

assert_installed() {
  stage="$1"
  [ -x "$BIN_DIR/behemoth" ] || fail "[$stage] Falta el binario instalado"
  [ -x "$BIN_DIR/behemoth-uninstall" ] || fail "[$stage] Falta behemoth-uninstall"
  [ -f "$SHARE_DIR/uninstall.sh" ] || fail "[$stage] Falta share/behemoth/uninstall.sh"
  [ -f "$SHARE_DIR/INSTALACION.txt" ] || fail "[$stage] Falta INSTALACION.txt"
  [ -f "$SHARE_DIR/LICENSE" ] || fail "[$stage] Falta LICENSE"
  [ ! -e "$BIN_DIR/install.sh" ] || fail "[$stage] install.sh no debe quedar instalado"
  run_capture "$BIN_DIR/behemoth" --version
  if [ "$RUN_RC" -ne 0 ] || ! printf '%s\n' "$RUN_OUT" | grep -Eq '^behemoth [0-9]'; then
    fail "[$stage] El binario instalado no respondio --version: $RUN_OUT"
  fi
  ok "[$stage] Instalacion POSIX completa y --version operativo ($RUN_OUT)"
  grep -Fq '# behemoth-path' "$HOME_DIR/.bashrc" || fail "[$stage] Falta el bloque PATH en .bashrc"
  grep -Fq "export PATH=\"$BIN_DIR:" "$HOME_DIR/.bashrc" || fail "[$stage] Bloque PATH incorrecto en .bashrc"
  ok "[$stage] Bloque PATH agregado a .bashrc"
}

assert_install_gone() {
  stage="$1"
  assert_removed "$BIN_DIR/behemoth"
  assert_removed "$BIN_DIR/behemoth-uninstall"
  assert_removed "$SHARE_DIR"
  if grep -Fq '# behemoth-path' "$HOME_DIR/.bashrc" 2>/dev/null; then
    fail "[$stage] Quedo el bloque PATH en .bashrc"
  fi
  ok "[$stage] Bloque PATH eliminado de .bashrc"
  if ! cmp -s "$RC_ORIGINAL" "$HOME_DIR/.bashrc"; then
    fail "[$stage] .bashrc no quedo exactamente como antes de instalar"
  fi
  ok "[$stage] .bashrc restaurado exactamente"
}

assert_data_gone() {
  stage="$1"
  assert_removed "$HOME_DIR/.behemoth"
  assert_removed "$HOME_DIR/.local/state/behemoth"
  assert_removed "$HOME_DIR/Documents/Behemoth"
  assert_removed "$HOME_DIR/OneDrive/Documents/Behemoth"
  assert_removed "$ONEDRIVE_DIR/Documents/Behemoth"
  assert_removed "$XDG_DIR/behemoth"
  assert_removed "$CUSTOM_HOME"
  assert_removed "$CUSTOM_LOGS"
  assert_removed "$CUSTOM_LOGS_PARENT"
  assert_removed "$TMP_BASE/behemoth"
  assert_removed "$TMP_BASE/behemoth-test-123"
  if [ ! -e "$TMP_BASE/unrelated.tmp" ]; then
    fail "[$stage] Se elimino un temporal ajeno"
  fi
  ok "[$stage] Temporal ajeno conservado"
}

assert_project_data_gone() {
  stage="$1"
  assert_removed "$HOME_DIR/projects/demo/.behemoth"
  assert_removed "$OUTSIDE_PROJECT/.behemoth"
  assert_removed "$EXTRA_PROJECT/.behemoth"
  if [ ! -e "$PRUNED_FILE" ]; then
    fail "[$stage] Se elimino .behemoth dentro de node_modules"
  fi
  ok "[$stage] .behemoth dentro de node_modules conservado"
}

assert_tmp_clean() {
  stage="$1"
  remaining="$(list_tmp)"
  if [ "$remaining" != "unrelated.tmp" ]; then
    fail "[$stage] Quedaron restos temporales: [$remaining]"
  fi
  ok "[$stage] Sin restos temporales de Behemoth en TMPDIR"
}

assert_fixtures_gone() {
  stage="$1"
  assert_data_gone "$stage"
  assert_project_data_gone "$stage"
  assert_tmp_clean "$stage"
}

# Entorno aislado para todos los procesos hijos.
mkdir -p "$HOME_DIR" "$LOCAL_DIR" "$WORK_DIR" "$TMP_BASE" "$XDG_DIR" "$ONEDRIVE_DIR" "$OUTSIDE_CWD"
printf '# rc original\nexport EDITOR=vi\n' > "$HOME_DIR/.bashrc"
cp "$HOME_DIR/.bashrc" "$RC_ORIGINAL"

export HOME="$HOME_DIR"
export TMPDIR="$TMP_BASE"
export XDG_STATE_HOME="$XDG_DIR"
export OneDrive="$ONEDRIVE_DIR"
export BEHEMOTH_HOME="$CUSTOM_HOME"
export BEHEMOTH_GLOBAL_LOGS_DIR="$CUSTOM_LOGS"
export SHELL="/bin/bash"
unset BEHEMOTH_PREFIX SUDO_USER LOCALAPPDATA || true
if printf ':%s:' "$PATH" | grep -Fq ":$BIN_DIR:"; then
  fail "El PATH inicial ya contiene el prefijo del sandbox: $BIN_DIR"
fi

prepare_docker

EXTRACT_DIR="$SANDBOX/extract-tar"
mkdir -p "$EXTRACT_DIR"
tar -xzf "$TARBALL" -C "$EXTRACT_DIR"
PKG_DIR=""
for cand in "$EXTRACT_DIR"/*; do
  if [ -d "$cand" ]; then PKG_DIR="$cand"; break; fi
done
if [ -z "$PKG_DIR" ] || [ ! -x "$PKG_DIR/install.sh" ] || [ ! -x "$PKG_DIR/uninstall.sh" ] || [ ! -x "$PKG_DIR/behemoth" ]; then
  fail "El .tar.gz no contiene el paquete POSIX esperado"
fi
ok "Contenido del .tar.gz verificado"

# --- Ciclo 1: install.sh + behemoth-uninstall ---
new_fixtures
expect_ok "install.sh del tar.gz instala correctamente" "$PKG_DIR/install.sh" --prefix "$LOCAL_DIR"
run_stdout | grep -Fq '[OK] Behemoth instalado' || fail "install.sh no confirmo la instalacion"
assert_installed "Ciclo 1"

expect_ok_in "$OUTSIDE_CWD" "behemoth-uninstall --dry-run termina con codigo 0" \
  "$BIN_DIR/behemoth-uninstall" --dry-run --search-root "$EXTRA_ROOT"
run_stdout | grep -Fq '[DRY-RUN]' || fail "El dry-run no mostro acciones simuladas"
[ -x "$BIN_DIR/behemoth" ] || fail "El dry-run elimino el binario"
[ -f "$HOME_DIR/.behemoth/unbox.json" ] || fail "El dry-run elimino el estado del usuario"
[ -f "$OUTSIDE_PROJECT/.behemoth/logs/proyecto.log" ] || fail "El dry-run elimino datos del proyecto actual"
grep -Fq '# behemoth-path' "$HOME_DIR/.bashrc" || fail "El dry-run modifico .bashrc"
ok "El dry-run no modifico archivos ni PATH"

expect_ok_in "$OUTSIDE_CWD" "behemoth-uninstall --keep-docker termina con codigo 0" \
  "$BIN_DIR/behemoth-uninstall" --keep-docker --search-root "$EXTRA_ROOT"
assert_docker_preserved "Ciclo 1"
assert_install_gone "Ciclo 1"
assert_fixtures_gone "Ciclo 1"

# --- Ciclo 2: instalador .run autocontenido ---
if [ -n "$RUN_FILE" ]; then
  new_fixtures
  before_tmp="$(list_tmp)"
  expect_ok "Instalador .run instala correctamente" "$RUN_FILE" --prefix "$LOCAL_DIR"
  run_stdout | grep -Fq '[OK] Behemoth instalado' || fail "El .run no confirmo la instalacion"
  assert_installed "Ciclo 2 (.run)"

  expect_ok_in "$OUTSIDE_CWD" ".run --uninstall --dry-run termina con codigo 0" \
    "$RUN_FILE" --uninstall --prefix "$LOCAL_DIR" --dry-run --search-root "$EXTRA_ROOT"
  run_stdout | grep -Fq '[DRY-RUN]' || fail "El .run --dry-run no mostro acciones simuladas"
  [ -x "$BIN_DIR/behemoth" ] || fail "El .run --dry-run elimino el binario"
  [ -f "$HOME_DIR/.behemoth/unbox.json" ] || fail "El .run --dry-run elimino el estado del usuario"
  after_dry_tmp="$(list_tmp)"
  [ "$before_tmp" = "$after_dry_tmp" ] || fail "El .run dejo temporales tras el dry-run: [$after_dry_tmp]"
  ok ".run --uninstall --dry-run no modifico archivos ni dejo temporales"

  expect_ok_in "$OUTSIDE_CWD" ".run --uninstall termina con codigo 0" \
    "$RUN_FILE" --uninstall --prefix "$LOCAL_DIR" --keep-docker --search-root "$EXTRA_ROOT"
  assert_docker_preserved "Ciclo 2"
  assert_install_gone "Ciclo 2 (.run)"
  assert_fixtures_gone "Ciclo 2 (.run)"
else
  warn "No se encontro instalador .run; se omite el ciclo 2"
fi

# --- Ciclo 3: install.sh --uninstall, --keep-project-data y limpieza Docker ---
new_fixtures
expect_ok "Tercera instalacion POSIX correcta" "$PKG_DIR/install.sh" --prefix "$LOCAL_DIR"
assert_installed "Ciclo 3"

expect_ok_in "$OUTSIDE_CWD" "install.sh --uninstall --keep-project-data termina con codigo 0" \
  "$PKG_DIR/install.sh" --uninstall --prefix "$LOCAL_DIR" --keep-project-data --search-root "$EXTRA_ROOT"
assert_install_gone "Ciclo 3"
assert_data_gone "Ciclo 3"
assert_tmp_clean "Ciclo 3"
if [ ! -f "$HOME_DIR/projects/demo/.behemoth/room.json" ] \
  || [ ! -f "$OUTSIDE_PROJECT/.behemoth/logs/proyecto.log" ] \
  || [ ! -f "$EXTRA_PROJECT/.behemoth/room.json" ]; then
  fail "[Ciclo 3] --keep-project-data no conservo los .behemoth de proyectos"
fi
ok "[Ciclo 3] --keep-project-data conserva los .behemoth de proyectos"
assert_docker_removed "Ciclo 3"

SUCCESS=1
printf '[OK] Prueba de humo POSIX completada: %s comprobaciones superadas.\n' "$CHECKS"
