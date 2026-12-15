#!/usr/bin/env bash
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
[[ -x "$here/target/release/flow-wgpu-native" ]] || { echo 'Build first: bash install.sh'; exit 1; }
export FLOW_ORIGIN=${FLOW_ORIGIN:-http://127.0.0.1:4310}
export FLOW_ROOT=${FLOW_ROOT:-$HOME/flow}
export PATH="$HOME/.local/bin:$PATH"
# Demo/benchmark does not start the server or spend credits.
for arg in "$@"; do if [[ "$arg" == '--demo' || "$arg" == '--bench' ]]; then exec "$here/target/release/flow-wgpu-native" "$@"; fi; done
if ! curl -fsS --max-time 2 "$FLOW_ORIGIN/api/health" >/dev/null 2>&1; then
  if [[ ! -f "$FLOW_ROOT/shared/graph.mjs" || ! -f "$FLOW_ROOT/package.json" ]]; then
    echo 'Flow backend is not running. Set FLOW_ROOT to your existing Flow checkout.' >&2; exit 1
  fi
  if [[ ! -d "$FLOW_ROOT/node_modules" ]]; then
    echo 'Existing backend dependencies missing. Run npm ci in FLOW_ROOT first.' >&2; exit 1
  fi
  if [[ "$FLOW_ORIGIN" != 'http://127.0.0.1:4310' && "$FLOW_ORIGIN" != 'http://localhost:4310' ]]; then
    echo 'Custom backend origin is offline; start it manually.' >&2; exit 1
  fi
  mkdir -p "${XDG_STATE_HOME:-$HOME/.local/state}/flow-wgpu-native"
  log="${XDG_STATE_HOME:-$HOME/.local/state}/flow-wgpu-native/backend.log"
  if command -v flock >/dev/null; then
    (
      flock -x 9
      if ! curl -fsS --max-time 2 "$FLOW_ORIGIN/api/health" >/dev/null 2>&1; then
        cd "$FLOW_ROOT"; nohup npm run serve </dev/null >>"$log" 2>&1 9>&- &
        for ((i=0;i<50;i++)); do if curl -fsS --max-time 1 "$FLOW_ORIGIN/api/health" >/dev/null 2>&1; then exit 0; fi; sleep .3; done
        echo "Flow did not become ready. See $log" >&2; exit 1
      fi
    ) 9>"${XDG_STATE_HOME:-$HOME/.local/state}/flow-wgpu-native/start.lock"
  else
    echo 'flock required for safe automatic backend launch; start npm run serve manually.' >&2; exit 1
  fi
fi
exec "$here/target/release/flow-wgpu-native" "$@"
