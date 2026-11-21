#!/usr/bin/env bash
# Instala los hooks del repo (core.hooksPath = .githooks).
set -eu
cd "$(dirname "$0")/.."
git config core.hooksPath .githooks
echo "Hooks instalados: core.hooksPath = .githooks (pre-push corre fmt, clippy y tests)."
