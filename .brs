#!/data/data/com.termux/files/usr/bin/env bash
# Launcher server buatan sendiri: SATU perintah buka Core server + TUI.
#   ~/.brs            -> Core server di latar belakang + TUI di depan
set -euo pipefail
BR="$HOME/AN-UI/brserver/target/release/brs"
[[ -x "$BR" ]] || BR="/data/data/com.termux/files/home/AN-UI/brserver/target/release/brs"
exec "$BR" all
