#!/usr/bin/env bash
# Descarga las dependencias de Windows para compilar el instalador.
# Uso: windows/fetch-deps.sh
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p dist/windows-deps
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

echo "Descargando yt-dlp…"
curl -fL --retry 3 -o dist/windows-deps/yt-dlp.exe \
  https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe

echo "Descargando ffmpeg…"
curl -fL --retry 3 -o "$tmp/ffmpeg.zip" \
  https://github.com/BtbN/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-lgpl.zip
unzip -q "$tmp/ffmpeg.zip" -d "$tmp"
src="$(find "$tmp" -maxdepth 1 -type d -name 'ffmpeg-*' -print -quit)"
test -n "$src"
install -m 755 "$src/bin/ffmpeg.exe" dist/windows-deps/ffmpeg.exe
install -m 755 "$src/bin/ffprobe.exe" dist/windows-deps/ffprobe.exe
cp "$src/LICENSE.txt" dist/windows-deps/FFMPEG-LICENSE.txt

ls -lh dist/windows-deps
