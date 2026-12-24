#!/usr/bin/env bash
# Prueba de humo del paquete .deb de Behemoth.
# Debe ejecutarse como root en un entorno desechable (contenedor, CI o WSL):
# instala el .deb con dpkg, comprueba el binario y lo desinstala con
# behemoth-uninstall verificando que no queden archivos ni recibos dpkg.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DEB="${1:-}"
if [ -z "$DEB" ]; then
  DEB="$(ls -1t "$ROOT"/dist/behemoth_*_amd64.deb 2>/dev/null | head -n 1 || true)"
fi
if [ -z "$DEB" ] || [ ! -f "$DEB" ]; then
  echo "[FAIL] No se encontro el .deb. Ejecuta installers/linux/build-linux.sh o pasa la ruta." >&2
  exit 1
fi
DEB="$(cd "$(dirname "$DEB")" && pwd)/$(basename "$DEB")"

fail() {
  printf '[FAIL] %s\n' "$*" >&2
  exit 1
}
ok() { printf '[OK] %s\n' "$*"; }

[ "$(id -u)" -eq 0 ] || fail "Ejecuta esta prueba como root (sudo) en un entorno desechable"
for tool in dpkg dpkg-deb dpkg-query; do
  command -v "$tool" >/dev/null 2>&1 || fail "Falta la herramienta requerida: $tool"
done

if [ -n "$(dpkg-query -W -f='${Status}' behemoth 2>/dev/null || true)" ]; then
  fail "El paquete behemoth ya existe en dpkg; desinstalalo antes de esta prueba"
fi
for existing in /usr/bin/behemoth /usr/bin/behemoth-uninstall /usr/share/behemoth /usr/share/doc/behemoth; do
  if [ -e "$existing" ] || [ -L "$existing" ]; then
    fail "Ya existe $existing; esta prueba requiere un sistema limpio"
  fi
done

SANDBOX="$(mktemp -d /tmp/bhm-deb-smoke.XXXXXX)"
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
LOCAL_DIR="$HOME_DIR/.local"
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
printf '[]\n' > "$XDG_DIR/behemoth/alerts.json"
printf 'tmp\n' > "$TMP_DIR/behemoth/junk.txt"
printf 'tmp\n' > "$TMP_DIR/behemoth-test-123/junk.txt"
printf 'conservar\n' > "$TMP_DIR/unrelated.tmp"
printf 'log\n' > "$OUTSIDE_PROJECT/.behemoth/logs/proyecto.log"
printf '{}\n' > "$EXTRA_PROJECT/.behemoth/room.json"

contents="$(dpkg-deb -c "$DEB")"
for expected in /usr/bin/behemoth /usr/bin/behemoth-uninstall /usr/share/behemoth/uninstall.sh /usr/share/doc/behemoth/INSTALACION.txt; do
  printf '%s\n' "$contents" | grep -Fq "$expected" || fail "El .deb no contiene $expected"
done
ok "Contenido del .deb verificado"

dpkg -i "$DEB" >/dev/null || fail "dpkg -i fallo"
version_out="$(/usr/bin/behemoth --version 2>&1 || true)"
printf '%s\n' "$version_out" | grep -Eq '^behemoth [0-9]' || fail "behemoth --version no respondio tras dpkg -i: $version_out"
[ -x /usr/bin/behemoth-uninstall ] || fail "Falta /usr/bin/behemoth-uninstall"
[ -f /usr/share/behemoth/uninstall.sh ] || fail "Falta /usr/share/behemoth/uninstall.sh"
[ -f /usr/share/doc/behemoth/INSTALACION.txt ] || fail "Falta la guia en /usr/share/doc/behemoth"
[ -n "$(dpkg-query -W -f='${Status}' behemoth 2>/dev/null || true)" ] || fail "dpkg no registro el paquete"
ok "Paquete .deb instalado y binario operativo ($version_out)"

set +e
dry_out="$(cd "$OUTSIDE_CWD" && /usr/bin/behemoth-uninstall --dry-run --search-root "$EXTRA_ROOT" 2>&1)"
dry_rc=$?
set -e
if [ "$dry_rc" -ne 0 ] || ! printf '%s\n' "$dry_out" | grep -Fq '[DRY-RUN]'; then
  printf '%s\n' "$dry_out"
  fail "behemoth-uninstall --dry-run fallo (codigo $dry_rc)"
fi
[ -x /usr/bin/behemoth ] || fail "El dry-run elimino /usr/bin/behemoth"
[ -f "$HOME_DIR/.behemoth/unbox.json" ] || fail "El dry-run elimino el estado del usuario"
[ -f "$OUTSIDE_PROJECT/.behemoth/logs/proyecto.log" ] || fail "El dry-run elimino datos del proyecto"
[ -n "$(dpkg-query -W -f='${Status}' behemoth 2>/dev/null || true)" ] || fail "El dry-run elimino el registro dpkg"
ok "behemoth-uninstall --dry-run no modifico nada"

set +e
uninstall_out="$(cd "$OUTSIDE_CWD" && /usr/bin/behemoth-uninstall --keep-docker --search-root "$EXTRA_ROOT" 2>&1)"
uninstall_rc=$?
set -e
if [ "$uninstall_rc" -ne 0 ] || printf '%s\n' "$uninstall_out" | grep -Fq '[FAIL]'; then
  printf '%s\n' "$uninstall_out"
  fail "behemoth-uninstall fallo (codigo $uninstall_rc)"
fi
ok "behemoth-uninstall termino con codigo 0"

[ ! -e /usr/bin/behemoth ] || fail "Quedo /usr/bin/behemoth"
[ ! -e /usr/bin/behemoth-uninstall ] || fail "Quedo /usr/bin/behemoth-uninstall"
[ ! -e /usr/share/behemoth ] || fail "Quedo /usr/share/behemoth"
[ ! -e /usr/share/doc/behemoth ] || fail "Quedo /usr/share/doc/behemoth"
ok "Archivos instalados por el .deb eliminados"

if [ -n "$(dpkg-query -W -f='${Status}' behemoth 2>/dev/null || true)" ]; then
  fail "Quedo el registro del paquete en dpkg"
fi
remaining_dpkg="$(find /var/lib/dpkg/info -maxdepth 1 -name 'behemoth*' -print 2>/dev/null || true)"
if [ -n "$remaining_dpkg" ]; then
  fail "Quedaron recibos dpkg: $remaining_dpkg"
fi
ok "Registro dpkg del paquete purgado sin recibos"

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
ok "Estado, logs, temporales, Docker omitido y .behemoth de proyectos limpiados"

SUCCESS=1
printf '[OK] Prueba de humo del .deb completada.\n'
