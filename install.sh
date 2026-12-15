#!/usr/bin/env bash
# RIX-AGENT UNSECURED installer — Termux / Android arm64 (and Linux x64 fallback).
set -e

REPO="mohrix/RixAgent"
BASE="https://github.com/${REPO}/releases/latest/download"

arch="$(uname -m)"
case "$arch" in
  aarch64|arm64) BIN="rixagent-aarch64-linux-android" ;;
  x86_64)        BIN="rixagent-x86_64-linux" ;;
  *) echo "unsupported arch: $arch" >&2; exit 1 ;;
esac

DEST="${PREFIX:-/data/data/com.termux/files/home/.local}/bin"
mkdir -p "$DEST"

echo "[*] downloading ${BIN} ..."
curl -fL --progress-bar -o "${DEST}/rixagent.tmp" "${BASE}/${BIN}"
chmod +x "${DEST}/rixagent.tmp"
mv "${DEST}/rixagent.tmp" "${DEST}/rixagent"

echo "[✓] installed to ${DEST}/rixagent"
"${DEST}/rixagent" --version || true
echo "[*] run: rixagent"
