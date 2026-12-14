#!/bin/sh
# vaak one-line Linux installer (no sudo required)
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/amlan-pattnayak/vaak/main/scripts/install.sh | sh
# Options:
#   --version <tag>   Install a specific release tag (e.g. v0.2.0-alpha.1)
#   --dir <path>      Install directory (default: ~/.local/share/vaak)
#   --autostart       Create ~/.config/autostart/vaak.desktop
#   --no-launch       Do not launch vaak-settings after install

set -eu

REPO="amlan-pattnayak/vaak"
INSTALL_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/vaak"
BIN_DIR="$HOME/.local/bin"
APPS_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONS_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
AUTOSTART_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
TAG=""
AUTOSTART=0
NO_LAUNCH=0

while [ $# -gt 0 ]; do
  case "$1" in
    --version)
      TAG="${2:-}"
      shift 2
      ;;
    --dir)
      INSTALL_DIR="${2:-}"
      shift 2
      ;;
    --autostart)
      AUTOSTART=1
      shift
      ;;
    --no-launch)
      NO_LAUNCH=1
      shift
      ;;
    -h|--help)
      sed -n '2,9p' "$0"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

ARCH="$(uname -m)"
if [ "$ARCH" != "x86_64" ] && [ "$ARCH" != "amd64" ]; then
  echo "Error: vaak Linux prebuilt archives currently support x86_64 (detected: $ARCH)." >&2
  exit 1
fi

for cmd in curl tar sha256sum; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "Error: required command '$cmd' not found. Please install it and retry." >&2
    exit 1
  fi
done

resolve_latest_tag() {
  # Resolve newest non-draft release containing vaak-linux-x64.tar.gz via Atom feed (no API rate limit)
  tags="$(curl -fsSL "https://github.com/$REPO/releases.atom" \
    | sed -n 's|.*href="https://github\.com/'"$REPO"'/releases/tag/\([^"]*\)".*|\1|p')"
  for candidate in $tags; do
    if curl -fsSLI "https://github.com/$REPO/releases/download/$candidate/vaak-linux-x64.tar.gz" >/dev/null 2>&1; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

if [ -z "$TAG" ]; then
  echo "Resolving latest vaak Linux release..."
  TAG="$(resolve_latest_tag || true)"
  if [ -z "$TAG" ]; then
    echo "Error: no published vaak-linux-x64.tar.gz release found yet at https://github.com/$REPO/releases" >&2
    exit 1
  fi
fi

BASE_URL="https://github.com/$REPO/releases/download/$TAG"
ARCHIVE_NAME="vaak-linux-x64.tar.gz"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT INT TERM

echo "Downloading vaak $TAG ($ARCHIVE_NAME)..."
curl -fsSL "$BASE_URL/$ARCHIVE_NAME" -o "$TMP_DIR/$ARCHIVE_NAME"
curl -fsSL "$BASE_URL/SHA256SUMS.txt" -o "$TMP_DIR/SHA256SUMS.txt"

EXPECTED="$(awk -v name="$ARCHIVE_NAME" '$2 == name { print tolower($1); exit }' "$TMP_DIR/SHA256SUMS.txt")"
if [ -z "$EXPECTED" ]; then
  echo "Error: SHA256SUMS.txt does not contain an entry for $ARCHIVE_NAME. Aborting." >&2
  exit 1
fi
ACTUAL="$(sha256sum "$TMP_DIR/$ARCHIVE_NAME" | awk '{ print tolower($1) }')"
if [ "$ACTUAL" != "$EXPECTED" ]; then
  echo "Error: SHA-256 checksum mismatch for $ARCHIVE_NAME!" >&2
  echo "  expected: $EXPECTED" >&2
  echo "  actual:   $ACTUAL" >&2
  exit 1
fi
echo "SHA-256 verified."

# Stop any running vaak instances installed in INSTALL_DIR before replacing files
pkill -f "$INSTALL_DIR/vaak run" >/dev/null 2>&1 || true
pkill -f "$INSTALL_DIR/vaak-settings" >/dev/null 2>&1 || true
pkill -f "$INSTALL_DIR/vaak-stt-onnx" >/dev/null 2>&1 || true
sleep 0.3

mkdir -p "$INSTALL_DIR" "$BIN_DIR" "$APPS_DIR" "$ICONS_DIR"
tar -xzf "$TMP_DIR/$ARCHIVE_NAME" -C "$INSTALL_DIR"
chmod +x "$INSTALL_DIR/vaak" "$INSTALL_DIR/vaak-settings" "$INSTALL_DIR/vaak-stt-onnx" 2>/dev/null || true

ln -sf "$INSTALL_DIR/vaak" "$BIN_DIR/vaak"
ln -sf "$INSTALL_DIR/vaak-settings" "$BIN_DIR/vaak-settings"

if [ -f "$INSTALL_DIR/vaak.svg" ]; then
  cp "$INSTALL_DIR/vaak.svg" "$ICONS_DIR/vaak.svg"
fi

cat > "$APPS_DIR/vaak.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=vaak
Comment=Private, offline voice dictation
Exec="$INSTALL_DIR/vaak-settings"
Icon=vaak
Terminal=false
Categories=Utility;AudioVideo;
EOF

if [ "$AUTOSTART" -eq 1 ]; then
  mkdir -p "$AUTOSTART_DIR"
  cat > "$AUTOSTART_DIR/vaak.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=vaak
Comment=Private, offline voice dictation
Exec="$INSTALL_DIR/vaak" run
Icon=vaak
Terminal=false
X-GNOME-Autostart-enabled=true
EOF
fi

echo ""
echo "vaak $TAG installed to $INSTALL_DIR"
echo "  CLI:      $BIN_DIR/vaak"
echo "  Settings: $BIN_DIR/vaak-settings"
echo "  App menu: $APPS_DIR/vaak.desktop"

case ":${PATH:-}:" in
  *":$BIN_DIR:"*) ;;
  *)
    echo ""
    echo "Note: $BIN_DIR is not in your PATH. Add this to ~/.bashrc or ~/.zshrc:"
    echo "  export PATH=\"\$HOME/.local/bin:\$PATH\""
    ;;
esac

if ! id -nG 2>/dev/null | tr ' ' '\n' | grep -qx "input"; then
  echo ""
  echo "Tip (Wayland & global Right Alt hotkey): add your user to the 'input' group and log out/in:"
  echo "  sudo usermod -aG input \$USER"
fi

if [ -n "${WAYLAND_DISPLAY:-}" ]; then
  if ! command -v wl-copy >/dev/null 2>&1; then
    echo "Tip (Wayland clipboard): install 'wl-clipboard' (wl-copy / wl-paste)."
  fi
  if ! command -v wtype >/dev/null 2>&1 && ! command -v ydotool >/dev/null 2>&1; then
    echo "Tip (Wayland auto-paste): install 'wtype' (Hyprland/Sway/wlroots) or 'ydotool' (GNOME/KDE)."
  fi
elif [ -n "${DISPLAY:-}" ]; then
  if ! command -v xclip >/dev/null 2>&1 && ! command -v xsel >/dev/null 2>&1; then
    echo "Tip (X11 clipboard): install 'xclip' or 'xsel'."
  fi
fi

if [ "$NO_LAUNCH" -eq 0 ] && [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
  echo ""
  echo "Launching vaak Settings..."
  nohup "$INSTALL_DIR/vaak-settings" >/dev/null 2>&1 &
fi
