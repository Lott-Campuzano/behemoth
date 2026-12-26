#!/usr/bin/env bash
# Empaqueta el binario release de Behemoth para Linux: .tar.gz, instalador .run y .deb.
set -euo pipefail
umask 022

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
VERSION="${VERSION:-$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n 1)}"
if [ -z "$VERSION" ]; then
  echo "ERROR: no se pudo leer la version de Cargo.toml" >&2
  exit 1
fi

BIN="${1:-$ROOT/target/release/behemoth}"
OUT="${2:-$ROOT/dist}"
ARCH="${ARCH:-x86_64}"
DEB_ARCH="${DEB_ARCH:-amd64}"

if [ ! -f "$BIN" ]; then
  echo "ERROR: no se encontro el binario release: $BIN" >&2
  echo "Compila primero con: cargo build --release" >&2
  exit 1
fi
if [ ! -f "$ROOT/installers/common/install-unix.sh" ] || [ ! -f "$ROOT/installers/common/uninstall-unix.sh" ]; then
  echo "ERROR: faltan installers/common/install-unix.sh o uninstall-unix.sh" >&2
  exit 1
fi

mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
STAGE="$OUT/.stage-linux"
cleanup() {
  if [ -n "${STAGE:-}" ] && [ -d "$STAGE" ]; then
    rm -rf "$STAGE" 2>/dev/null || true
  fi
}
trap cleanup EXIT HUP INT TERM
rm -rf "$STAGE"
PKG_NAME="behemoth-$VERSION-linux-$ARCH"
PKG_DIR="$STAGE/$PKG_NAME"
mkdir -p "$PKG_DIR"

install -m 0755 "$BIN" "$PKG_DIR/behemoth"
install -m 0755 "$ROOT/installers/common/install-unix.sh" "$PKG_DIR/install.sh"
install -m 0755 "$ROOT/installers/common/uninstall-unix.sh" "$PKG_DIR/uninstall.sh"
install -m 0644 "$ROOT/installers/common/INSTALACION.txt" "$PKG_DIR/INSTALACION.txt"
install -m 0644 "$ROOT/LICENSE" "$PKG_DIR/LICENSE"

TARBALL="$OUT/$PKG_NAME.tar.gz"
tar -C "$STAGE" -czf "$TARBALL" "$PKG_NAME"
echo "[OK] Linux tar.gz: $TARBALL"

# Instalador autocontenido .run: script POSIX + carga tar.gz al final.
RUN_FILE="$OUT/$PKG_NAME-installer.run"
HEADER="$STAGE/run-header.sh"
cat > "$HEADER" <<'EOF'
#!/bin/sh
# Instalador autocontenido de Behemoth para Linux.
set -eu
PAYLOAD_LINE=__PAYLOAD_LINE__
PACKAGE_DIR=__PACKAGE_DIR__
RUN_TMP=$(mktemp -d)
cleanup() { rm -rf "$RUN_TMP"; }
trap cleanup EXIT HUP INT TERM
tail -n +"$PAYLOAD_LINE" "$0" | tar -xzf - -C "$RUN_TMP"
DIR="$RUN_TMP/$PACKAGE_DIR"
STATUS=0
if [ "${1:-}" = "--uninstall" ] || [ "${1:-}" = "uninstall" ]; then
  shift
  "$DIR/uninstall.sh" "$@" || STATUS=$?
else
  "$DIR/install.sh" "$@" || STATUS=$?
fi
exit "$STATUS"
EOF
HEADER_LINES="$(wc -l < "$HEADER" | tr -d ' ')"
PAYLOAD_LINE=$((HEADER_LINES + 1))
sed -e "s/__PAYLOAD_LINE__/$PAYLOAD_LINE/" -e "s/__PACKAGE_DIR__/$PKG_NAME/" "$HEADER" > "$RUN_FILE"
cat "$TARBALL" >> "$RUN_FILE"
chmod 0755 "$RUN_FILE"
echo "[OK] Linux instalador .run: $RUN_FILE"

if command -v dpkg-deb >/dev/null 2>&1; then
  DEBROOT="$STAGE/deb"
  mkdir -p "$DEBROOT/DEBIAN" "$DEBROOT/usr/bin" "$DEBROOT/usr/share/behemoth" "$DEBROOT/usr/share/doc/behemoth"
  chmod 0755 "$DEBROOT" "$DEBROOT/DEBIAN" "$DEBROOT/usr" "$DEBROOT/usr/bin" \
    "$DEBROOT/usr/share" "$DEBROOT/usr/share/behemoth" "$DEBROOT/usr/share/doc" \
    "$DEBROOT/usr/share/doc/behemoth"
  install -m 0755 "$BIN" "$DEBROOT/usr/bin/behemoth"
  install -m 0755 "$ROOT/installers/common/uninstall-unix.sh" "$DEBROOT/usr/bin/behemoth-uninstall"
  install -m 0755 "$ROOT/installers/common/uninstall-unix.sh" "$DEBROOT/usr/share/behemoth/uninstall.sh"
  install -m 0644 "$ROOT/installers/common/INSTALACION.txt" "$DEBROOT/usr/share/doc/behemoth/INSTALACION.txt"
  install -m 0644 "$ROOT/LICENSE" "$DEBROOT/usr/share/doc/behemoth/copyright"
  cat > "$DEBROOT/DEBIAN/control" <<EOF
Package: behemoth
Version: $VERSION
Section: devel
Priority: optional
Architecture: $DEB_ARCH
Maintainer: Lott Campuzano <126848354+Lott-Campuzano@users.noreply.github.com>
Homepage: https://github.com/Lott-Campuzano/behemoth
Description: CLI unificado de pruebas, calidad y seguridad
 Behemoth detecta el stack del proyecto, prepara la room de pruebas
 (local o Docker) y ejecuta suites de calidad y seguridad con
 trazabilidad completa, fail-fast y reportes para CI.
EOF
  DEB_FILE="$OUT/behemoth_${VERSION}_${DEB_ARCH}.deb"
  dpkg-deb --build --root-owner-group "$DEBROOT" "$DEB_FILE" >/dev/null
  echo "[OK] Linux .deb: $DEB_FILE"
else
  echo "[AVISO] dpkg-deb no disponible; se omite el paquete .deb"
fi

echo "[OK] Paquetes Linux generados en $OUT"
