#!/usr/bin/env bash
# Download CEF (once), build cefsimple, bundle a .app, open Chromium.
set -euo pipefail
cd "$(dirname "$0")"

CEF_PATH="${CEF_PATH:-$HOME/.local/share/cef}"
export CEF_PATH
export DYLD_FALLBACK_LIBRARY_PATH="${CEF_PATH}:${CEF_PATH}/Chromium Embedded Framework.framework/Libraries${DYLD_FALLBACK_LIBRARY_PATH:+:$DYLD_FALLBACK_LIBRARY_PATH}"

if [[ ! -d "$CEF_PATH/Chromium Embedded Framework.framework" ]]; then
  echo "[cef-chromium] downloading CEF into $CEF_PATH …"
  if ! command -v export-cef-dir >/dev/null 2>&1; then
    cargo install export-cef-dir --locked
  fi
  export-cef-dir --force "$CEF_PATH"
else
  echo "[cef-chromium] using existing CEF at $CEF_PATH"
fi

echo "[cef-chromium] bundling cefsimple.app …"
rm -rf target/bundle
cargo run --bin bundle_app -- target/bundle

APP="target/bundle/cefsimple.app"
if [[ ! -d "$APP" ]]; then
  # Some layouts nest under the output dir differently — accept either.
  APP="$(find target/bundle -maxdepth 2 -name 'cefsimple.app' -type d | head -1 || true)"
fi
if [[ -z "${APP}" || ! -d "$APP" ]]; then
  echo "[cef-chromium] bundle missing under target/bundle"
  exit 1
fi

URL="${1:-chrome://version/}"
echo "[cef-chromium] opening $APP ($URL) …"
open "$APP" --args --url="$URL"
