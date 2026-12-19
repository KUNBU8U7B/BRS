# BRS

Server Minecraft Bedrock buatan sendiri, ditulis ulang dalam Rust **tanpa
dependensi pihak ketiga**. Fokus: ringan di HP/Termux, protokol NetherNet
(WebRTC/DTLS/SCTP), login Bedrock, TUI penuh layar, Web UI, console, DDNS.

## Versi didukung

**Minecraft 1.26.60 – 1.26.71.1** (protocol **2225** dan **2259**).

## Mulai cepat

```sh
cd brserver && cargo build --release
~/.brs                    # TUI + Web UI dalam satu perintah
brs c                     # server langsung (folder ~/mcserver otomatis)
brs ip                    # cek IP LAN + IP publik + status NAT
brs stop                  # matikan server
```

Perintah singkat lain: `brs go`, `brs t`, `brs w`, `brs all`, `brs help`.

## Isi repository

| Path | Isi |
|---|---|
| `brserver/src/main.rs` | seluruh kode server (satu file, std-only) |
| `brserver/Cargo.toml` | manifest, `[dependencies]` kosong |
| `dokumentasi-server.md` | dokumentasi pembuatan server + protokol |
| `dokumentasi-ui-mc.md` | analisis UI/UX Minecraft Bedrock (terpisah) |
| `dokumentasi.md` | indeks dua dokumentasi di atas |
| `.brs`, `.mcserver` | launcher singkat |

##Status

Kode buatan sendiri, nol crate eksternal. Protokol dipelajari dari analisa
statis APK/BDS dan skema protokol publik, lalu ditulis ulang.
