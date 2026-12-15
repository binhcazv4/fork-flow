#!/usr/bin/env bash
set -euo pipefail
here=$(cd -- "$(dirname -- "$0")" && pwd)
root=${FLOW_ROOT:-$HOME/.local/share/flow}
cd "$root"
test -f server/graph.mjs && test -f shared/graph.mjs || { echo 'Kiểm tra FLOW_ROOT'; exit 1; }
patch="$here/flow-backend.patch"
if git apply --reverse --check "$patch" 2>/dev/null; then echo 'Đã áp dụng bản vá.'; exit 0; fi
git apply --check "$patch"
git apply "$patch"
echo 'Đã cập nhật. Khởi động lại backend.'
