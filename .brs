#!/data/data/com.termux/files/usr/bin/env bash
# Launcher server buatan sendiri: SATU perintah buka core server.
#   ~/.brs            -> core server (folder server otomatis)
set -euo pipefail
BR="$HOME/AN-UI/brserver/target/release/brs"
[[ -x "$BR" ]] || BR="/data/data/com.termux/files/home/AN-UI/brserver/target/release/brs"
exec "$BR" core
