#!/bin/sh
# Instalador POSIX de Behemoth para Linux y macOS (sin Wrench).
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
BIN_SRC="$SCRIPT_DIR/behemoth"
UNINSTALL_SRC="$SCRIPT_DIR/uninstall.sh"
PREFIX="${BEHEMOTH_PREFIX:-}"

if [ "${1:-}" = "--uninstall" ] || [ "${1:-}" = "uninstall" ]; then
  shift
  if [ ! -f "$UNINSTALL_SRC" ]; then
    echo "ERROR: no se encontro uninstall.sh junto a install.sh ($UNINSTALL_SRC)" >&2
    exit 1
  fi
  exec sh "$UNINSTALL_SRC" "$@"
fi

usage() {
  cat <<'EOF'
Uso: ./install.sh [--prefix <ruta>]
     ./install.sh --uninstall [opciones de desinstalacion]

Instala el binario release de Behemoth, su desinstalador y lo deja disponible en el PATH.
  --prefix <ruta>   Prefijo de instalacion (por defecto: ~/.local, o /usr/local como root)
  --uninstall ...   Delega en uninstall.sh para eliminar Behemoth y todos sus rastros

Variables:
  BEHEMOTH_PREFIX   Equivalente a --prefix
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --prefix)
      if [ "$#" -lt 2 ]; then
        echo "ERROR: falta la ruta despues de --prefix" >&2
        exit 2
      fi
      PREFIX="$2"
      shift 2
      ;;
    --prefix=*)
      PREFIX="${1#--prefix=}"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "ERROR: opcion desconocida: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [ ! -f "$BIN_SRC" ]; then
  echo "ERROR: no se encontro el binario de Behemoth junto a install.sh ($BIN_SRC)" >&2
  exit 1
fi
if [ ! -f "$UNINSTALL_SRC" ]; then
  echo "ERROR: no se encontro uninstall.sh junto a install.sh ($UNINSTALL_SRC)" >&2
  exit 1
fi

if [ -z "$PREFIX" ]; then
  if [ "$(id -u)" -eq 0 ]; then
    PREFIX="/usr/local"
  else
    PREFIX="$HOME/.local"
  fi
fi

# Normaliza una barra final para no dejar entradas duplicadas en el PATH.
PREFIX="${PREFIX%/}"
if [ -z "$PREFIX" ]; then
  PREFIX="/"
fi
BIN_DIR="$PREFIX/bin"
SHARE_DIR="$PREFIX/share/behemoth"
DEST="$BIN_DIR/behemoth"
UNINSTALLER_BIN="$BIN_DIR/behemoth-uninstall"

mkdir -p "$BIN_DIR" "$SHARE_DIR"
cp "$BIN_SRC" "$DEST"
chmod 0755 "$DEST"
cp "$UNINSTALL_SRC" "$SHARE_DIR/uninstall.sh"
chmod 0755 "$SHARE_DIR/uninstall.sh"
cp "$UNINSTALL_SRC" "$UNINSTALLER_BIN"
chmod 0755 "$UNINSTALLER_BIN"
if [ -f "$SCRIPT_DIR/INSTALACION.txt" ]; then
  cp "$SCRIPT_DIR/INSTALACION.txt" "$SHARE_DIR/INSTALACION.txt"
  chmod 0644 "$SHARE_DIR/INSTALACION.txt"
fi
if [ -f "$SCRIPT_DIR/LICENSE" ]; then
  cp "$SCRIPT_DIR/LICENSE" "$SHARE_DIR/LICENSE"
  chmod 0644 "$SHARE_DIR/LICENSE"
fi
printf '%s\n' "$PREFIX" > "$SHARE_DIR/install-prefix"
chmod 0644 "$SHARE_DIR/install-prefix"

# Verificacion real de que el binario instalado funciona.
VERSION_OUTPUT=$("$DEST" --version 2>&1)
if [ -z "$VERSION_OUTPUT" ]; then
  echo "ERROR: el binario instalado no respondio a --version" >&2
  exit 1
fi
echo "[OK] Behemoth instalado en $DEST"
echo "     $VERSION_OUTPUT"

PATH_UPDATED=0
case ":$PATH:" in
  *":$BIN_DIR:"*)
    PATH_OK=1
    ;;
  *)
    PATH_OK=0
    ;;
esac

if [ "$PATH_OK" -eq 0 ] && [ "$PREFIX" = "$HOME/.local" ]; then
  case "${SHELL:-}" in
    *zsh) RC_FILE="$HOME/.zshrc" ;;
    *bash) RC_FILE="$HOME/.bashrc" ;;
    *) RC_FILE="$HOME/.profile" ;;
  esac
  if ! grep -Fq "# behemoth-path" "$RC_FILE" 2>/dev/null; then
    {
      printf '\n# behemoth-path\n'
      printf 'export PATH="%s:$PATH"\n' "$BIN_DIR"
    } >> "$RC_FILE"
    echo "[OK] $BIN_DIR agregado al PATH en $RC_FILE"
    PATH_UPDATED=1
  fi
fi

if [ "$PATH_OK" -eq 0 ]; then
  if [ "$PATH_UPDATED" -eq 1 ]; then
    echo "Abre una terminal nueva o ejecuta: . \"$RC_FILE\""
  else
    echo "Aviso: $BIN_DIR no esta en el PATH actual."
    echo "Agrega esta linea a tu perfil de shell:"
    echo "  export PATH=\"$BIN_DIR:\$PATH\""
  fi
fi

cat <<EOF

Desinstalacion completa (binario, datos, logs, PATH y Docker de Behemoth):
  $UNINSTALLER_BIN
  # o si el prefijo requiere permisos: sudo $UNINSTALLER_BIN
  # opciones: --dry-run, --keep-project-data, --keep-docker

Siguiente paso recomendado para dejar listo el entorno de pruebas:
  behemoth -unbox -nd    # No tienes Docker: lo instala y crea la room por defecto
  behemoth -unbox -hd    # Ya tienes Docker: descarga la imagen y crea la room
Comprueba la instalacion con: behemoth --version
EOF
