# DAFTAR MASALAH PROYEK BRS

Hasil audit menyeluruh (build, test, kode `brserver/src/main.rs` 11.339 baris,
dokumentasi, dan riwayat git). Ditulis: **2026-12-23**.

**Status dasar:** `cargo build --release` lulus, `cargo test` 9/9 lulus, git
bersih dan sinkron dengan `origin/main` (`7471ea6`).

---

## Ringkasan severity

| # | Kategori | Severity | Dampak |
|---|----------|----------|--------|
| 1 | Gameplay tidak hidup (gerakan/blok tidak ditangani) | 🔴 Kritis | Server tidak bisa dimainkan |
| 2 | Dunia tidak persisten | 🔴 Kritis | Perubahan world hilang tiap restart |
| 3 | Auth Web UI rusak di browser | 🔴 Kritis | Semua aksi Web UI balas 401 |
| 4 | Semua pemain otomatis operator + allowlist tidak ditegakkan | 🟠 Tinggi | Keamanan |
| 5 | Belum diuji dengan MCPE asli | 🟠 Tinggi | Protokol belum terbukti |
| 6 | Testing minim + tidak ada CI | 🟠 Tinggi | Regresi mudah lolos |
| 7 | 41 warning compiler + dead code + sisa debug | 🟡 Sedang | Kebersihan kode |
| 8 | Tidak ada TURN/relay + kompresi mati | 🟡 Sedang | Join dari luar LAN terbatas |
| 9 | Dokumentasi tidak sinkron dengan kode | 🟡 Sedang | menyesatkan pengguna |
| 10 | Satu file 11k baris, belum modular | 🟢 Rendah | Pemeliharaan |

---

## 1. Gameplay tidak hidup 🔴

Server hanya bisa **login → masuk dunia**, lalu tidak ada interaksi game sama
sekali. `game_handle()` (main.rs ± baris 6746) hanya menangani:
`NetworkSettings`, `Login`, `Response`, `RequestChunkRadius`, `Text` (chat),
`SubChunkRequest`, `Disconnect`. Sisanya jatuh ke catch-all `_ =>` dan
diabaikan.

| Fitur | Status | Bukti |
|---|---|---|
| Gerakan pemain (`PlayerAuthInput`) | Diterima, **tidak ditangani** | Tidak ada matching packet id di `game_handle` |
| Pecah/pasang blok (`InventoryAction`, `BlockPlayerAction`) | Tidak ada | Paket tidak pernah di-handle |
| Inventory / crafting / entitas / mob | Tidak ada | — |
| Tick loop / siklus siang-malam | Tidak ada | Tidak ada game loop di sisi server |
| Death / respawn | Tidak ada | — |
| Perintah in-game (`/give`, `/tp`, ...) | Tidak ada | `CommandRequest` tidak ditangani |

**Akibat:** pemain bisa join dan melihat dunia, tapi tidak bisa bergerak,
berinteraksi, atau bermain.

---

## 2. Dunia tidak persisten 🔴

- Chunk dibuat **di memori setiap kali pemain join** — hanya lantai batu +
  satu pohon ok (main.rs ± baris 6681, `world_chunk_payload`).
- `NetworkChunkPublisher` dikirim dengan `savedChunks = 0` (± baris 6700).
- `PK_SUBCHUNK_REQUEST` selalu dibalas `success_all_air` (± baris 6853).
- Tidak ada kode yang menulis perubahan world kembali ke `db/` / level format.

**Akibat:** world selalu kembali ke kondisi awal tiap restart; tidak ada
progres pemain yang tersimpan.

---

## 3. Auth Web UI tidak bisa dipakai dari browser 🔴

Implementasi auth (main.rs ± baris 11180–11203, `check_web_auth`):

- Hanya endpoint `/action/*` yang dilindungi.
- Verifikasi **hanya** lewat header `Authorization: Bearer <token>`.
- Tidak ada fallback cookie, session, query parameter, atau form login.

**Masalah:** browser biasa (HP/PC) tidak bisa mengirim header `Authorization`
saat navigasi atau submit form. Jadi semua tombol Web UI — Start/Stop server,
simpan DDNS, edit `server.properties`, aksi world — akan selalu balas
**401 Unauthorized** di browser. Fitur Web UI praktis mati kecuali diakses
via `curl` manual dengan header.

**Saran perbaikan:** tambah login form (set cookie token) atau terima token
via query `?token=...` + redirect, pertimbangkan juga proteksi halaman baca
(`/`, `/worlds`, log) yang saat ini terbuka tanpa auth.

---

## 4. Izin pemain: semua operator, allowlist tidak ditegakkan 🟠

- main.rs ± baris 6489: `put_u8(out, 2); // permissionLevel = operator` —
  **setiap** pemain yang join langsung diberi level operator di `StartGame`.
- `permissions.json` dan `allowlist.json` dibuat oleh `cmd_init` (± baris
  994–995) dan bisa diedit lewat CLI `players`, tapi **tidak pernah dibaca
  saat pemain join** — tidak ada enforcement allow-list maupun permission.
- Tidak ada perintah manajemen `op` / `deop` / ban.
- `server.properties` menulis `allow-list=false` dan
  `default-player-permission-level=member`, tapi keduanya diabaikan core.

---

## 5. Belum diuji dengan klien MCPE asli 🟠

Diakui sendiri di README ("Batasan yang Jujur") dan `dokumentasi-server.md`
(XXXI.7):

- Protokol login terverifikasi lewat probe buatan sendiri, **belum pernah**
  diuji join penuh dari aplikasi Minecraft Bedrock di HP.
- Format chunk (`LevelChunk` paletted, runtime id blok) belum dikonfirmasi
  klien asli menerima/menolaknya.
- UUID pemain di `PlayerList` memakai nol + nama (bukan UUID asli).

**Ini langkah paling berdampak menurut dokumentasi sendiri** — semua asumsi
format paket lain bergantung padanya.

---

## 6. Testing minim, tidak ada CI 🟠

- Hanya **9 unit test** untuk 11.339 baris kode — mayoritas menguji NBT,
  zip, JSON, varint, dan bentuk payload chunk; **tidak ada** test alur
  protokol game (login sequence, DTLS handshake, SCTP).
- Tidak ada folder `brserver/tests/` (integration test).
- Tidak ada `.github/workflows` — tidak ada CI sama sekali, padahal README
  meminta pelapor menyertakan `cargo test --release`.

---

## 7. Kebersihan kode 🟡

`cargo build --release` menghasilkan **41 warning**:

- 9× "variable does not need to be mutable"
- 2× "unreachable expression", 1× "unreachable pattern"
- Banyak dead code: `powmod`, `tag_i64`, `tag_i32`, `tag_f32`, `hex`, `nbten`,
  `copy_dir`, `flat_chunk_payload`, `players_names`, `box2_h`, method
  `header`/`add`, konstanta `SDP_OFFER`/`CHUNK_SHUTDOWN`/`CHUNK_ABORT`,
  field `sc_*` di `UiState` yang tidak pernah dibaca, variabel
  `web_ip`/`uuid`/`rss`/`players`/`pad`/`logs`/`follow`.
- 1× "suspicious definition of the runtime `read` symbol" (menimpa simbol
  runtime std — potensi masalah nyata, bukan sekadar gaya).
- Sisa debug di kode produksi:
  - main.rs ± baris 1821: `eprintln!("DEBUG: main started");`
  - main.rs ± baris 2513: `eprintln!("DEBUG: cmd_core called");`

Perbaikan cepat: `cargo fix --bin "brs" -p brs` (19 suggestion otomatis),
sisanya manual.

---

## 8. Jaringan: tanpa relay/TURN, tanpa kompresi 🟡

- **WebRTC relay/TURN belum ada** — koneksi dari luar LAN hanya bekerja jika
  port forward TCP 19132 + UDP 19140 benar. Pengguna CGNAT (mayoritas operator
  seluler) tidak bisa diakses dari luar tanpa VPS/relay.
- Kompresi paket dimatikan (compression threshold = 0, ± baris 6766).

---

## 9. Dokumentasi tidak sinkron dengan kode 🟡

Beberapa klaim di dokumentasi sudah basi setelah commit `1961a21`
("Isi ItemRegistry + pohon ok di dunia"):

| Lokasi | Klaim basi | Kenyataan |
|---|---|---|
| README.md, "Batasan yang Jujur" | "ItemRegistry masih minimal (kosong)" | Sudah diisi (`item_entries`, `item_registry_payload`) |
| README.md, Struktur Repository | "src/main.rs (~8.600 baris)" | Aktual 11.339 baris |
| dokumentasi-server.md XXXI.7 | "ItemRegistry kosong" | Sudah terisi |

---

## 10. Arsitektur: satu file raksasa 🟢

Seluruh server (NBT, DTLS, SCTP, WebRTC, signaling, TUI, Web UI, DDNS, CLI)
ada di satu `brserver/src/main.rs` 11.339 baris. Sulit dinavigasi dan di-test.

**Saran:** pecah jadi modul, mis. `nbt.rs`, `crypto.rs` (U256/DTLS),
`sctp.rs`, `game.rs` (paket + world), `tui.rs`, `web.rs`, `ddns.rs`,
`cli.rs` — tetap std-only tanpa dependensi.

---

## Urutan prioritas yang disarankan

1. **Uji join dari MCPE asli** (langkah berdampak tertinggi menurut dokumentasi
   sendiri; perbaiki format chunk bila klien menolak).
2. **Tangani `PlayerAuthInput`** + broadcast posisi ke pemain lain, lalu
   `InventoryAction`/pecah-pasang blok — supaya dunia bisa dimainkan.
3. **Perbaiki auth Web UI** (login form/cookie) — fitur Web UI saat ini mati
   di browser.
4. **Persistensi world** (simpan perubahan blok) + tegakkan
   `allowlist.json`/`permissions.json` + set `permissionLevel` per pemain.
5. **Bersihkan 41 warning** + hapus sisa debug + modularisasi file.
6. **Tambah CI** GitHub Actions (`cargo build --release && cargo test`).
7. Perbarui dokumentasi yang basi (bagian 9).

---

*Dokumen ini dihasilkan dari audit kode pada commit `7471ea6`. Nomor baris
bersifat perkiraan (±) karena kode berkembang; gunakan pencarian teks sebagai
acuan utama.*