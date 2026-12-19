#!/data/data/com.termux/files/usr/bin/env bash
# Launcher server buatan sendiri: SATU perintah buka TUI + Web UI.
#   ~/.brs            -> TUI + Web UI (folder server otomatis)
#   ~/.brs ~/DIR      -> TUI + Web UI untuk folder itu
#   ~/.brs help       -> tampilkan bantuan
set -euo pipefail
BR="$HOME/AN-UI/brserver/target/release/brs"
[[ -x "$BR" ]] || BR="/data/data/com.termux/files/home/AN-UI/brserver/target/release/brs"
if [[ "${1:-}" == "help" || "${1:-}" == "-h" ]]; then
  exec "$BR" help
fi
exec "$BR" all "$@"
