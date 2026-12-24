#!/usr/bin/env bash
# Empaqueta el binario release universal de Behemoth para macOS: .pkg y .tar.gz.
set -euo pipefail
umask 022

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
VERSION="${VERSION:-$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n 1)}"
if [ -z "$VERSION" ]; then
  echo "ERROR: no se pudo leer la version de Cargo.toml" >&2
  exit 1
fi

BIN="${1:-$ROOT/target/release/behemoth-universal}"
OUT="${2:-$ROOT/dist}"

if [ ! -f "$BIN" ]; then
  echo "ERROR: no se encontro el binario release universal: $BIN" >&2
  echo "Compila ambos targets y unelos con lipo (ver .github/workflows/installers.yml)." >&2
  exit 1
fi
if [ ! -f "$ROOT/installers/common/uninstall-unix.sh" ]; then
  echo "ERROR: falta installers/common/uninstall-unix.sh" >&2
  exit 1
fi
if ! command -v pkgbuild >/dev/null 2>&1; then
  echo "ERROR: pkgbuild no esta disponible; este empaquetado debe ejecutarse en macOS" >&2
  exit 1
fi

mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
STAGE="$OUT/.stage-macos"
cleanup() {
  if [ -n "${STAGE:-}" ] && [ -d "$STAGE" ]; then
    rm -rf "$STAGE" 2>/dev/null || true
  fi
}
trap cleanup EXIT HUP INT TERM
rm -rf "$STAGE"
PKG_NAME="behemoth-$VERSION-macos-universal"

# 1) .pkg con instalacion en /usr/local/bin, desinstalador y verificacion postinstall.
ROOT_DIR="$STAGE/pkg-root"
SCRIPTS_DIR="$STAGE/pkg-scripts"
BIN_DIR="$ROOT_DIR/usr/local/bin"
SHARE_DIR="$ROOT_DIR/usr/local/share/behemoth"
mkdir -p "$BIN_DIR" "$SCRIPTS_DIR" "$SHARE_DIR"
install -m 0755 "$BIN" "$BIN_DIR/behemoth"
install -m 0755 "$ROOT/installers/common/uninstall-unix.sh" "$BIN_DIR/behemoth-uninstall"
install -m 0755 "$ROOT/installers/common/uninstall-unix.sh" "$SHARE_DIR/uninstall.sh"
install -m 0644 "$ROOT/LICENSE" "$SHARE_DIR/LICENSE"
install -m 0644 "$ROOT/installers/common/INSTALACION.txt" "$SHARE_DIR/INSTALACION.txt"

cat > "$SCRIPTS_DIR/postinstall" <<'EOF'
#!/bin/sh
set -eu
/usr/local/bin/behemoth --version
[ -x /usr/local/bin/behemoth-uninstall ]
echo "Behemoth instalado en /usr/local/bin/behemoth"
echo "Desinstalacion completa: sudo behemoth-uninstall"
echo "Siguiente paso: behemoth -unbox -nd (sin Docker) o behemoth -unbox -hd (con Docker)."
exit 0
EOF
chmod 0755 "$SCRIPTS_DIR/postinstall"

PKG_FILE="$OUT/$PKG_NAME.pkg"
pkgbuild \
  --root "$ROOT_DIR" \
  --scripts "$SCRIPTS_DIR" \
  --identifier "com.lottcampuzano.behemoth" \
  --version "$VERSION" \
  --install-location "/" \
  "$PKG_FILE" >/dev/null
echo "[OK] macOS .pkg: $PKG_FILE"

# 2) .tar.gz portable con el mismo install.sh POSIX que Linux.
TAR_STAGE="$STAGE/tar"
TAR_DIR="$TAR_STAGE/$PKG_NAME"
mkdir -p "$TAR_DIR"
install -m 0755 "$BIN" "$TAR_DIR/behemoth"
install -m 0755 "$ROOT/installers/common/install-unix.sh" "$TAR_DIR/install.sh"
install -m 0755 "$ROOT/installers/common/uninstall-unix.sh" "$TAR_DIR/uninstall.sh"
install -m 0644 "$ROOT/installers/common/INSTALACION.txt" "$TAR_DIR/INSTALACION.txt"
install -m 0644 "$ROOT/LICENSE" "$TAR_DIR/LICENSE"
TARBALL="$OUT/$PKG_NAME.tar.gz"
COPYFILE_DISABLE=1 tar -C "$TAR_STAGE" -czf "$TARBALL" "$PKG_NAME"
echo "[OK] macOS tar.gz: $TARBALL"

if command -v lipo >/dev/null 2>&1; then
  echo "[INFO] Arquitecturas del binario: $(lipo -archs "$BIN")"
fi
echo "[OK] Paquetes macOS generados en $OUT"
