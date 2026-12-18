#!/usr/bin/env sh
set -e

# LLMZIP Agent Automatic Installer for Linux & macOS
REPO="kaohaoyi/LLMZIP"
INSTALL_DIR="${LLMZIP_INSTALL_DIR:-$HOME/.local/bin}"

mkdir -p "$INSTALL_DIR"

OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"

case "$OS" in
  linux)
    TARGET="x86_64-unknown-linux-gnu"
    ;;
  darwin)
    if [ "$ARCH" = "arm64" ] || [ "$ARCH" = "aarch64" ]; then
      TARGET="aarch64-apple-darwin"
    else
      TARGET="x86_64-apple-darwin"
    fi
    ;;
  *)
    echo "[!] Unsupported OS: $OS. Please install via 'cargo install llmzip-cli'." >&2
    exit 1
    ;;
esac

TAG="${LLMZIP_VERSION:-v0.3.0}"
ASSET="llmzip-${TAG}-${TARGET}.tar.gz"
SUMS_ASSET="SHA256SUMS-${TARGET}.txt"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
URL="${BASE_URL}/${ASSET}"
SUMS_URL="${BASE_URL}/${SUMS_ASSET}"

TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TMPDIR"' EXIT

download_file() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$2" "$1"
  else
    echo "[!] Neither curl nor wget found." >&2
    return 1
  fi
}

echo "[*] Downloading LLMZIP (${ASSET}) and checksums for ${TARGET}..."
if ! download_file "$URL" "${TMPDIR}/${ASSET}" || ! download_file "$SUMS_URL" "${TMPDIR}/${SUMS_ASSET}"; then
  echo "[!] Prebuilt binary or checksum file not available on release. Falling back to compiling via cargo git..." >&2
  cargo install --git "https://github.com/${REPO}.git" llmzip-cli --locked
  exit 0
fi

echo "[*] Verifying SHA-256 checksum..."
EXPECTED_HASH="$(grep "  ${ASSET}\$" "${TMPDIR}/${SUMS_ASSET}" | awk '{print $1}' | tr -d '\r')"
if [ -z "$EXPECTED_HASH" ]; then
  echo "[!] Checksum entry for ${ASSET} not found in ${SUMS_ASSET}." >&2
  exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL_HASH="$(sha256sum "${TMPDIR}/${ASSET}" | awk '{print $1}')"
elif command -v shasum >/dev/null 2>&1; then
  ACTUAL_HASH="$(shasum -a 256 "${TMPDIR}/${ASSET}" | awk '{print $1}')"
else
  echo "[!] Neither sha256sum nor shasum found; cannot verify archive integrity." >&2
  exit 1
fi

if [ "$ACTUAL_HASH" != "$EXPECTED_HASH" ]; then
  echo "[!] SHA-256 mismatch for ${ASSET}! Expected: ${EXPECTED_HASH}, Actual: ${ACTUAL_HASH}" >&2
  exit 1
fi

tar -xzf "${TMPDIR}/${ASSET}" -C "$INSTALL_DIR" llmzip
chmod +x "$INSTALL_DIR/llmzip"

echo "[✓] LLMZIP verified and installed successfully to $INSTALL_DIR/llmzip"
if ! echo "$PATH" | grep -q "$INSTALL_DIR"; then
  echo "[i] Note: Add '$INSTALL_DIR' to your PATH if not already included."
fi
