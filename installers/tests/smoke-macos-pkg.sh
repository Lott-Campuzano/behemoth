#!/usr/bin/env bash
# Prueba de humo del paquete .pkg de macOS.
# Debe ejecutarse como root en un macOS desechable (CI): instala el .pkg con
# installer, comprueba el binario y desinstala con behemoth-uninstall
# verificando archivos, datos y recibo pkgutil.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PKG="${1:-}"
if [ -z "$PKG" ]; then
  PKG="$(ls -1t "$ROOT"/dist/behemoth-*-macos-universal.pkg 2>/dev/null | head -n 1 || true)"
fi
if [ -z "$PKG" ] || [ ! -f "$PKG" ]; then
  echo "[FAIL] No se encontro el .pkg. Ejecuta installers/macos/build-macos.sh o pasa la ruta." >&2
  exit 1
fi
PKG="$(cd "$(dirname "$PKG")" && pwd)/$(basename "$PKG")"
RECEIPT="com.lottcampuzano.behemoth"

fail() {
  printf '[FAIL] %s\n' "$*" >&2
  exit 1
}
ok() { printf '[OK] %s\n' "$*"; }

[ "$(id -u)" -eq 0 ] || fail "Ejecuta esta prueba como root (sudo) en un macOS desechable"
for tool in installer pkgutil; do
  command -v "$tool" >/dev/null 2>&1 || fail "Falta la herramienta requerida: $tool"
done

if pkgutil --pkgs 2>/dev/null | grep -Fxq "$RECEIPT"; then
  fail "El recibo $RECEIPT ya existe; desinstala antes de esta prueba"
fi
for existing in /usr/local/bin/behemoth /usr/local/bin/behemoth-uninstall /usr/local/share/behemoth; do
  if [ -e "$existing" ] || [ -L "$existing" ]; then
    fail "Ya existe $existing; esta prueba requiere un sistema limpio"
  fi
done

SANDBOX="$(mktemp -d /tmp/bhm-pkg-smoke.XXXXXX)"
SUCCESS=0
cleanup() {
  if [ "$SUCCESS" -eq 1 ]; then
    rm -rf "$SANDBOX"
  else
    printf '[INFO] Sandbox conservado para diagnostico: %s\n' "$SANDBOX"
  fi
}
trap cleanup EXIT

HOME_DIR="$SANDBOX/home"
TMP_DIR="$SANDBOX/tmp"
XDG_DIR="$SANDBOX/xdg"
ONEDRIVE_DIR="$SANDBOX/OneDrive"
CUSTOM_HOME="$SANDBOX/extra/behemoth-home"
CUSTOM_LOGS="$SANDBOX/custom-logs/behemoth/logs"
OUTSIDE_PROJECT="$SANDBOX/outside-project"
OUTSIDE_CWD="$OUTSIDE_PROJECT/sub/deep"
EXTRA_ROOT="$SANDBOX/extra-projects"
EXTRA_PROJECT="$EXTRA_ROOT/app"
PRUNED_FILE="$HOME_DIR/projects/demo/node_modules/pkg/.behemoth/keep.txt"

export HOME="$HOME_DIR"
export TMPDIR="$TMP_DIR"
export XDG_STATE_HOME="$XDG_DIR"
export OneDrive="$ONEDRIVE_DIR"
export BEHEMOTH_HOME="$CUSTOM_HOME"
export BEHEMOTH_GLOBAL_LOGS_DIR="$CUSTOM_LOGS"
unset SUDO_USER BEHEMOTH_PREFIX LOCALAPPDATA || true

mkdir -p \
  "$HOME_DIR/.behemoth" \
  "$HOME_DIR/projects/demo/.behemoth" \
  "$HOME_DIR/projects/demo/node_modules/pkg/.behemoth" \
  "$HOME_DIR/Documents/Behemoth/logs" \
  "$HOME_DIR/.local/state/behemoth/ai-outside-project" \
  "$ONEDRIVE_DIR/Documents/Behemoth/logs" \
  "$XDG_DIR/behemoth" \
  "$TMP_DIR/behemoth" \
  "$TMP_DIR/behemoth-test-123" \
  "$CUSTOM_HOME" \
  "$CUSTOM_LOGS" \
  "$OUTSIDE_CWD" \
  "$OUTSIDE_PROJECT/.behemoth/logs" \
  "$EXTRA_PROJECT/.behemoth"
printf '{}\n' > "$HOME_DIR/.behemoth/unbox.json"
printf '{}\n' > "$HOME_DIR/projects/demo/.behemoth/room.json"
printf 'preservar\n' > "$PRUNED_FILE"
printf 'log\n' > "$HOME_DIR/Documents/Behemoth/logs/global.log"
printf 'log\n' > "$ONEDRIVE_DIR/Documents/Behemoth/logs/global.log"
printf 'log\n' > "$CUSTOM_LOGS/global.log"
printf '{}\n' > "$CUSTOM_HOME/unbox.json"
printf 'tmp\n' > "$TMP_DIR/behemoth/junk.txt"
printf 'tmp\n' > "$TMP_DIR/behemoth-test-123/junk.txt"
printf 'conservar\n' > "$TMP_DIR/unrelated.tmp"
printf 'log\n' > "$OUTSIDE_PROJECT/.behemoth/logs/proyecto.log"
printf '{}\n' > "$EXTRA_PROJECT/.behemoth/room.json"

installer -pkg "$PKG" -target / >/dev/null || fail "installer -pkg fallo"
version_out="$(/usr/local/bin/behemoth --version 2>&1 || true)"
printf '%s\n' "$version_out" | grep -Eq '^behemoth [0-9]' || fail "behemoth --version no respondio tras instalar: $version_out"
[ -x /usr/local/bin/behemoth-uninstall ] || fail "Falta /usr/local/bin/behemoth-uninstall"
[ -f /usr/local/share/behemoth/uninstall.sh ] || fail "Falta /usr/local/share/behemoth/uninstall.sh"
[ -f /usr/local/share/behemoth/INSTALACION.txt ] || fail "Falta la guia instalada"
[ -f /usr/local/share/behemoth/LICENSE ] || fail "Falta la licencia instalada"
pkgutil --pkgs 2>/dev/null | grep -Fxq "$RECEIPT" || fail "pkgutil no registro $RECEIPT"
ok "Paquete .pkg instalado, recibo presente y binario operativo ($version_out)"

set +e
dry_out="$(cd "$OUTSIDE_CWD" && /usr/local/bin/behemoth-uninstall --dry-run --search-root "$EXTRA_ROOT" 2>&1)"
dry_rc=$?
set -e
if [ "$dry_rc" -ne 0 ] || ! printf '%s\n' "$dry_out" | grep -Fq '[DRY-RUN]'; then
  printf '%s\n' "$dry_out"
  fail "behemoth-uninstall --dry-run fallo (codigo $dry_rc)"
fi
[ -x /usr/local/bin/behemoth ] || fail "El dry-run elimino el binario"
[ -f "$HOME_DIR/.behemoth/unbox.json" ] || fail "El dry-run elimino el estado del usuario"
pkgutil --pkgs 2>/dev/null | grep -Fxq "$RECEIPT" || fail "El dry-run elimino el recibo pkgutil"
ok "behemoth-uninstall --dry-run no modifico nada"

set +e
uninstall_out="$(cd "$OUTSIDE_CWD" && /usr/local/bin/behemoth-uninstall --keep-docker --search-root "$EXTRA_ROOT" 2>&1)"
uninstall_rc=$?
set -e
if [ "$uninstall_rc" -ne 0 ] || printf '%s\n' "$uninstall_out" | grep -Fq '[FAIL]'; then
  printf '%s\n' "$uninstall_out"
  fail "behemoth-uninstall fallo (codigo $uninstall_rc)"
fi
ok "behemoth-uninstall termino con codigo 0"

[ ! -e /usr/local/bin/behemoth ] || fail "Quedo /usr/local/bin/behemoth"
[ ! -e /usr/local/bin/behemoth-uninstall ] || fail "Quedo /usr/local/bin/behemoth-uninstall"
[ ! -e /usr/local/share/behemoth ] || fail "Quedo /usr/local/share/behemoth"
if pkgutil --pkgs 2>/dev/null | grep -Fxq "$RECEIPT"; then
  fail "Quedo el recibo pkgutil $RECEIPT"
fi
ok "Archivos instalados y recibo pkgutil eliminados"

for gone in \
  "$HOME_DIR/.behemoth" \
  "$HOME_DIR/.local/state/behemoth" \
  "$HOME_DIR/projects/demo/.behemoth" \
  "$HOME_DIR/Documents/Behemoth" \
  "$ONEDRIVE_DIR/Documents/Behemoth" \
  "$XDG_DIR/behemoth" \
  "$TMP_DIR/behemoth" \
  "$TMP_DIR/behemoth-test-123" \
  "$CUSTOM_HOME" \
  "$CUSTOM_LOGS" \
  "$OUTSIDE_PROJECT/.behemoth" \
  "$EXTRA_PROJECT/.behemoth"; do
  if [ -e "$gone" ] || [ -L "$gone" ]; then
    fail "Quedo un rastro de Behemoth: $gone"
  fi
done
[ -f "$PRUNED_FILE" ] || fail "Se elimino .behemoth dentro de node_modules"
[ -f "$TMP_DIR/unrelated.tmp" ] || fail "Se elimino un temporal ajeno"
ok "Estado, logs, temporales y .behemoth de proyectos limpiados"

SUCCESS=1
printf '[OK] Prueba de humo del .pkg completada.\n'
