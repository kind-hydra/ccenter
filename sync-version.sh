#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
mapfile -t files < <(find frontend/src -maxdepth 1 -name '*.mjs' ! -name 'version.mjs' | sort)
h=$(cat "${files[@]}" | sha256sum | cut -c1-16)
printf 'export const APP_HASH = "%s";\n' "$h" > frontend/src/version.mjs
printf '%s\n' "$h" > version.hash
echo "app hash: $h"
