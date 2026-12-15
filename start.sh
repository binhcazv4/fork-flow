#!/usr/bin/env bash
set -euo pipefail
here=$(cd -- "$(dirname -- "$0")" && pwd)
export FLOW_ROOT=${FLOW_ROOT:-$HOME/.local/share/flow}
export FLOW_USAGE_SCRIPT="$here/flow-wgpu-native/tools/usage.mjs"
export PATH="$here/claude-tools:$PATH"
exec bash "$here/flow-wgpu-native/run.sh" "$@"
