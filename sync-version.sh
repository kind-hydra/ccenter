#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# Core version: hash of everything esbuild bundles into docs/core.js,
# excluding the constant file itself and the non-core modules.
mapfile -t corefiles < <(find frontend/src -maxdepth 1 -name '*.mjs' \
  ! -name 'coreversion.mjs' ! -name 'version.mjs' \
  ! -name 'main.mjs' ! -name 'app.mjs' ! -name 'sync.mjs' | sort)
ch=$(cat "${corefiles[@]}" | sha256sum | cut -c1-16)
printf 'export const CORE_VERSION = "%s";\n' "$ch" > frontend/src/coreversion.mjs
printf '%s\n' "$ch" > core.version
echo "core version: $ch"

# App hash: all sources except version.mjs (includes the fresh coreversion.mjs).
mapfile -t files < <(find frontend/src -maxdepth 1 -name '*.mjs' ! -name 'version.mjs' | sort)
h=$(cat "${files[@]}" | sha256sum | cut -c1-16)
printf 'export const APP_HASH = "%s";\n' "$h" > frontend/src/version.mjs
printf '%s\n' "$h" > version.hash
echo "app hash: $h"
