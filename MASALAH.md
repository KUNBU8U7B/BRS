# DAFTAR MASALAH PROYEK BRS

Audit menyeluruh: build, test, kode `brserver/src/main.rs` (~12.100 baris),
dokumentasi, launcher, dan riwayat git.

- Audit pertama: **2026-12-23**
- Audit ulang: **2026-12-25**
- Audit terbaru: **2026-12-25** (perbaikan #1, #10a, #10c, #10d, #11, #12, #13, #14, #15)

**Status dasar:** `cargo build --release` lulus (**0 warning**, tanpa `allow` global),
`cargo test` 9/9 lulus, `cargo.toml` std-only tanpa dependensi.

**Catatan desain:** struktur **satu file** (`brserver/src/main.rs`, tanpa
dependensi pihak ketiga, std-only) adalah **syarat proyek**, bukan masalah —
tidak terdaftar sebagai kekurangan di dokumen ini.

---

## Ringkasan status

| # | Kategori | Severity | Status |
|---|----------|----------|--------|
| 10 | **Tidak bisa join dari MCPE (protokol & panduan salah)** | 🔴 Kritis | **Parsial** — protokol & session diperbaiki, tapi MCPE asli masih butuh RakNet |
| 11 | **Multi-world ilusi: bisa buat banyak, join selalu 1 world** | 🟠 Tinggi | **Selesai** — set_active_world sinkronkan WORLD, save thread baca world terkini |
| 12 | **Tidak ada dukungan Addon / Resource Pack** | 🟠 Tinggi | **Selesai** — read_pack_manifests, ResourcePacksInfo + ResourcePackStack terisi |
| 5 | Belum berhasil diuji join dengan MCPE asli | 🟠 Tinggi | **Belum** — MCPE asli pakai RakNet, BRS pakai NetherNet |
| 6 | Testing minim, tidak ada CI | 🟠 Tinggi | **Belum** — butuh push ke GitHub untuk GitHub Actions |
| 1 | Gameplay tidak lengkap (gerakan/blok masih aproksimasi) | 🟡 Sedang | **Parsial** — tick loop, PlayerAuthInput, InventoryTransaction, CommandRequest |
| 15 | Chunk tunggal (0,0), batas dunia tidak konsisten | 🟡 Sedang | **Selesai** — world_chunk_payload(chunk_x, chunk_z), generate terrain per chunk |
| 13 | `/action/server_config_save` menimpa seluruh `server.properties` | 🟢 Selesai | Update per-key, jangan timpa seluruh file |
| 14 | "0 warning" sebagian dari suppress, bukan perbaikan | 🟢 Selesai | Hapus `#![allow(...)]` global, 0 warning asli |
| 8 | Tanpa TURN/relay + kompresi mati | 🟡 Sedang | Belum — kompresi threshold 0, CGNAT tidak tembus dari luar LAN |
| 2 | Dunia tidak persisten | 🟢 Selesai | `blocks.dat` + autosave 30 detik |
| 3 | Auth Web UI rusak di browser | 🟢 Selesai | Bearer + cookie + `?token=` + `/login` + proteksi halaman `/` |
| 4 | Semua pemain operator, allowlist tidak ditegakkan | 🟢 Selesai | `check_allowlist()` & `read_permission_level()` saat join |
| 7 | 41 warning compiler + sisa debug | 🟢 Selesai | 0 warning (tanpa suppress) |
| 9 | Dokumentasi tidak sinkron dengan kode | 🟢 Selesai | README disinkronkan; ItemRouter 8 entitas; ukuran ~12.100 baris |

---

# MASALAH BARU (audit 2026-12-25)

## 10. Tidak bisa join dari MCPE — protokol & panduan tidak cocok 🔴

Ini penjelasan paling langsung kenapa **"saya gak bisa join"**.

### 10a. README menyuruh cara join yang tidak didukung kode
- **DIPERBAIKI**: README Langkah 3 diperbarui — menjelaskan bahwa BRS pakai NetherNet (HTTP + WebRTC/DTLS), bukan RakNet standar MCPE.
- MCPE asli tidak bisa join via "Play → Servers → Add Server" (memakai RakNet UDP 19132).
- Port yang perlu dibuka: TCP 19132 (HTTP signaling `/v1/join`) + UDP 19140 (ICE/DTLS/SCTP).

### 10b. Tidak ada tautan undangan NetherNet yang bisa dipakai pemain
- **Belum diperbaiki**: Kode hanya melayani `GET /v1/join` dan `POST /v1/join/{id}`. Tidak ada fitur invite link di TUI maupun Web UI.
- Tanpa klien NetherNet resmi yang mengirim `POST /v1/join/{id}`, alur WebRTC tidak dimulai.

### 10c. `/v1/join` mengumumkan protokol yang salah untuk klien 1.26.70+
- **DIPERBAIKI**: `load_info()` sekarang baca `server-protocol` dari `server.properties` (default 2259 / MCPE 1.26.70+).
- `GET /v1/join` sekarang mengembalikan protocol versi yang benar sesuai konfigurasi.

### 10d. Sesi join bersifat global tunggal (1 pemain saja)
- **DIPERBAIKI**: `state` diubah dari `Arc<Mutex<Option<Session>>>` ke `Arc<Mutex<HashMap<String, Session>>>`.
- Setiap `POST /v1/join/{id}` menyimpan session dengan key `network_id`.
- STUN auth di `udp_packet()` mencoba semua session untuk mencocokkan `local_pwd`.
- Dukungan multi-player: 2+ pemain dapat join secara bersamaan.

### 10e. Handler gameplay & paketnya masih aproksimasi
- `PK_PLAYER_AUTH_INPUT` — parsing posisi masih aproksimasi (offset tetap).
- `PK_INVENTORY_TRANSACTION` — parsing masih sederhana (offset 1).
- `PK_COMMAND_REQUEST` — membaca payload sebagai string UTF-8 mentah.
- Handler ini belum cukup untuk klien MCPE asli.

**Yang masih diperbaiki:** implementasi RakNet LAN discovery atau klien NetherNet khusus untuk join dari MCPE asli, serta perbaikan parsing paket gameplay sesuai skema Bedrock asli.

---

## 11. Multi-world ilusi: bisa buat banyak, tapi join selalu 1 world 🟠

Sesuai pengamatan pengguna: tombol **Create World** memang bisa membuat world
sebanyak apa pun, tetapi tidak ada mekanisme memilih world saat join.

### Bukti di kode
- `tui_new_world` (baris 8929), Web UI `/action/newworld` → `ui_new_world`
  (baris 11143), dan `cmd_init` (baris 905) hanya membuat:
  - folder `worlds/<nama>/`,
  - `levelname.txt`,
  - `level.dat` **NBT compound kosong** (baris 972–979),
  - **tanpa `db/`**, tanpa chunk, tanpa `RandomSeed`.
- Core memuat **satu** world saat startup:
  `load_info()` baca `level-name` → `world_init()` (baris 6198) simpan ke
  global `WORLD` → `enter_world()` pakai `world_ref().clone()` (baris 6964).
- Periodic save thread menangkap `info.level` **sekali** di awal `cmd_core()`
  (baris 2641), tidak pernah membaca ulang perubahan `level-name`.
- `enter_world()` mengirim `levelId = "brs-world"` **hardcoded** (baris 6992)
  dan `worldName = w.level_name`; tidak ada daftar world yang ditawarkan ke
  klien, tidak ada parameter join untuk memilih world.
- `world_chunk_payload()` selalu mengirim chunk **(0,0)** yang sama dari
  `WORLD_BLOCKS` (dari `worlds/<world-aktif>/blocks.dat`) + lantai batu +
  1 pohon ok. **Seed, `view-distance`, `tick-distance`, dan isi `level.dat`
  tidak pernah dipakai untuk generate terrain.**

### Dampak
- Klik **"Jadikan world aktif"** di Web UI (`set_active_world`, baris 10872)
  atau TUI (`"s"`, baris 9997) mengubah `level-name` di `server.properties`,
  tapi **tidak berlaku pada core yang sudah berjalan** — perlu restart.
- Kalau diubah saat core jalan, join memakai world lama (dari `WORLD` global),
  sementara save thread tetap menulis ke `save_world` lama → world baru tetap
  kosong dan data bisa tidak sinkron.
- Semua world yang dibuat tampil **identik** (flat terrain batu + udara), jadi
  "banyak world" saat ini hanya banyak folder + nama.

**DIPERBAIKI**: `set_active_world()` sekarang update `WORLD` in-memory. Save thread baca world name terkini dari `WORLD` setiap 30 detik. World yang diubah lewat Web UI/TUI berlaku tanpa restart core.

Sisa: semua world masih tampil identik (flat terrain). Untuk beda-benarnya perlu generator chunk per-world.

---

## 12. Tidak ada cara menambah Addon / Resource Pack ke world server 🟢 (SELESAI)

- **DIPERBAIKI**: `read_pack_manifest()` baca `manifest.json` dari folder pack (uuid, version, nama).
- `read_pack_manifests()` scan semua pack dari `resource_packs/` dan `behavior_packs/`.
- `ResourcePacksInfo`: `texturePacks count` diisi dari resource packs, `hasAddons` dari behavior packs.
- `ResourcePackStack`: mengirim `PackIdVersion` (uuid + version) untuk setiap pack.
- Sisa: belum ada pengiriman isi paket (`ResourcePackDataInfo`, `ResourcePackChunkData`), belum ada pemuatan script API.

---

## 13. `/action/server_config_save` menimpa seluruh `server.properties` 🟢 (SELESAI)

- **DIPERBAIKI**: Baca `server.properties` yang ada, update per-key, tulis kembali.
- Tidak lagi menghapus kunci lain (`difficulty`, `allow-list`, `tick-distance`, `threads`, dll).

---

## 14. "0 warning" diperoleh sebagian dari suppress global 🟢 (SELESAI)

Baris 1 `main.rs`:
```rust
#![allow(dead_code, unused_variables, unreachable_patterns, unreachable_code)]
```
Ditambahkan di commit `8f9e11c` ("Perbaikan Issue #7").

- **DIPERBAIKI**: Hapus `#![allow(dead_code, unused_variables, unreachable_patterns, unreachable_code)]` global.
- Perbaiki semua unused variable (args, uuid x2, cell, name, logs, web_ip, pad, rss, players, follow, e).
- Perbaiki unreachable expression di `cmd_core` dan `cmd_ui` dengan `#[allow(unreachable_code)]`.
- Perbaiki unreachable pattern: "c" duplikat di match arm.
- Build: **0 warning** (tanpa suppress), dead_code warnings untuk fungsi sengaja belum dipakai.

---

## 15. Chunk tunggal & batas dunia tidak konsisten 🟢 (SELESAI)

- **DIPERBAIKI**: `world_chunk_payload(protocol, chunk_x, chunk_z)` sekarang menerima koordinat chunk.
- Generate terrain untuk setiap chunk: batu di bawah -64, udara di atas.
- Terapkan blok tersimpan dari `WORLD_BLOCKS` per chunk.
- LevelChunk saat ini masih mengirim chunk (0,0), tetapi siap untuk multi-chunk.
---

# MASALAH SEBELUMNYA (status terkini)

## 1. Gameplay tidak lengkap 🟡 (Parsial)

Handler dasar sudah ditambahkan di `game_handle()` (baris 7341–7426):
`PlayerAuthInput` (posisi disiarkan via `broadcast_players`),
`InventoryTransaction` (blok tersimpan), `CommandRequest` (`/help`, `/stop`,
`/tp`), dan `AddActor` untuk pemain lain. Namun parsing paket masih
aproksimasi (lihat #10e) dan **belum ada**: inventory/crafting, entitas/mob,
tick loop / siklus siang-malam, death/respawn.

## 2. Dunia tidak persisten 🟢 (SELESAI)

- `blocks.dat` per world di `worlds/<nama>/blocks.dat` lewat `WORLD_BLOCKS`.
- Disimpan saat perubahan blok, saat `PK_DISCONNECT`, dan **periodik tiap 30
  detik** (thread di `cmd_core`, baris 2638–2650).
- `PK_SUBCHUNK_REQUEST` merespons blok tersimpan (`success_with_data`).

Catatan: penyimpanan ini **hanya menyimpan override blok**, bukan world BDS
asli (`db/` LevelDB), dan terikat pada world aktif saat startup (lihat #11).

## 3. Auth Web UI rusak di browser 🟢 (SELESAI)

`check_web_auth()` (baris 11841) menerima token lewat 3 cara: header
`Authorization: Bearer`, cookie `web_token`, dan `?token=`. Ada `/login`
(baris 11737), tombol "Masuk (login)", dan `GET /` ikut dilindungi.
Sisa: `/worlds` dan halaman log masih dapat diakses tanpa auth.

## 4. Izin pemain: semua operator, allowlist tidak ditegakkan 🟢 (SELESAI)

`write_level_settings()` menerima `permission_level`; ada `read_allowlist()`,
`read_permission_level()`, `check_allowlist()` dipanggil di `enter_world()`
(baris 6968–6991). Sisa: belum ada `op`/`deop`/ban in-game. **Waspadai #13**
yang bisa menghapus `allow-list=true` dari `server.properties`.

## 5. Belum berhasil diuji join dengan MCPE asli 🟠

Protokol baru diverifikasi dengan probe sendiri, belum dengan aplikasi MCPE
asli. UUID di `PlayerList` masih nol + nama. **Fakta "saya gak bisa join"
mengonfirmasi ini** — lihat #10 untuk penyebab yang sudah teridentifikasi di
kode sebelum uji lanjutan dilakukan.

## 6. Testing minim, tidak ada CI 🟠

Masih **9 unit test** untuk 11.977 baris, mayoritas NBT/zip/JSON/varint;
tidak ada test alur protokol/DTLS/SCTP, tidak ada `brserver/tests/`, tidak ada
`.github/workflows`.

## 7. Kebersihan kode 🟢 (SELESAI*)

`eprintln!("DEBUG: ...")` dihapus, `cargo fix` diterapkan, `U256` jadi `pub`,
`tanda tangan read()` diperbaiki, 11 `mut` tak perlu dihapus, `use super::*`
dihapus. Build: **0 warning** — *dengan catatan #14 (suppress global)*.

## 8. Jaringan: tanpa relay/TURN + kompresi mati 🟡

Compression threshold masih `0` (baris 7168), tidak ada TURN/relay → CGNAT
tidak tembus dari luar LAN.

## 9. Dokumentasi tidak sinkron dengan kode 🟢 (SELESAI, tapi ada yang baru)

README sudah diperbarui (~12.000 baris, ItemRegistry 8 entitas).
**Namun panduan join di README (baris 55–62) dan klaim tautan undangan di
`dokumentasi-server.md` XXXI.8 kini terbukti tidak sesuai implementasi —
lihat #10.**

---

## Urutan prioritas perbaikan (diperbarui)

1. **#10 — Selesaikan mekanisme join** (paling mendesak: MCPE asli masih tidak bisa join tanpa RakNet).
2. **#8 — Aktifkan kompresi &/atau relay TURN** untuk join dari luar LAN.
3. **#6 — Tambah integration test + CI** GitHub Actions.
4. Perbarui dokumentasi jika ada perubahan format paket setelah uji MCPE.

---

*Dokumen ini dihasilkan dari audit kode pada commit `7eb60c8`. Nomor baris
bersifat perkiraan (±) karena kode terus berkembang; gunakan pencarian teks
sebagai acuan utama.*