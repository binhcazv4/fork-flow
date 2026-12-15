#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")"
command -v cargo >/dev/null || { echo 'Rust/Cargo required. On CachyOS: sudo pacman -S --needed rust base-devel pkgconf'; exit 1; }
command -v node >/dev/null || { echo 'Node.js required for the existing Flow backend and Agent Bridge.'; exit 1; }
python3 tools/prepare-font.py "${FLOW_ROOT:-$HOME/flow}" || echo "Optional Figtree conversion skipped; default font used (install python-fonttools and python-brotli if desired)."
node --test tools/agent-bridge.test.mjs
# This is a separate project. No patching or overwriting the existing GPUI app.
if command -v rustfmt >/dev/null; then cargo fmt --all; fi
if [[ ! -f Cargo.lock ]]; then cargo generate-lockfile; fi
cargo check --locked
cargo test --locked
cargo build --release --locked
printf '\nBuild succeeded. Launch: %s/run.sh\n' "$PWD"
if [[ "${1:-}" == '--launch' ]]; then exec ./run.sh; fi
