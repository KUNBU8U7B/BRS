# DAFTAR MASALAH PROYEK BRS

Audit menyeluruh: build, test, kode `brserver/src/main.rs` (11.977 baris),
dokumentasi, launcher, dan riwayat git.

- Audit pertama: **2026-12-23**
- Audit ulang: **2026-12-25** (commit `7eb60c8`)

**Status dasar:** `cargo build --release` lulus (0 warning dengan `allow` global
— lihat #14), `cargo test` 9/9 lulus, `cargo.toml` std-only tanpa dependensi.

**Catatan desain:** struktur **satu file** (`brserver/src/main.rs`, tanpa
dependensi pihak ketiga, std-only) adalah **syarat proyek**, bukan masalah —
tidak terdaftar sebagai kekurangan di dokumen ini.

---

## Ringkasan status

| # | Kategori | Severity | Status |
|---|----------|----------|--------|
| 10 | **Tidak bisa join dari MCPE (protokol & panduan salah)** | 🔴 Kritis | **Belum diperbaiki** |
| 11 | **Multi-world ilusi: bisa buat banyak, join selalu 1 world** | 🟠 Tinggi | **Belum diperbaiki** |
| 12 | **Tidak ada dukungan Addon / Resource Pack** | 🟠 Tinggi | **Belum diperbaiki** |
| 5 | Belum berhasil diuji join dengan MCPE asli | 🟠 Tinggi | **Belum** |
| 6 | Testing minim, tidak ada CI | 🟠 Tinggi | **Belum** |
| 1 | Gameplay tidak lengkap (gerakan/blok masih aproksimasi) | 🟡 Sedang | Parsial |
| 15 | Chunk tunggal (0,0), batas dunia tidak konsisten | 🟡 Sedang | Belum |
| 13 | `/action/server_config_save` menimpa seluruh `server.properties` | 🟡 Sedang | **Baru** |
| 14 | "0 warning" sebagian dari suppress, bukan perbaikan | 🟡 Sedang | **Baru** |
| 8 | Tanpa TURN/relay + kompresi mati | 🟡 Sedang | Belum |
| 2 | Dunia tidak persisten | 🟢 Selesai | `blocks.dat` + autosave 30 detik |
| 3 | Auth Web UI rusak di browser | 🟢 Selesai | Bearer + cookie + `?token=` + `/login` |
| 4 | Semua pemain operator, allowlist tidak ditegakkan | 🟢 Selesai | `check_allowlist()` & `read_permission_level()` |
| 7 | 41 warning compiler + sisa debug | 🟢 Selesai* | 0 warning (*dengan `allow` global, lihat #14) |
| 9 | Dokumentasi tidak sinkron dengan kode | 🟢 Selesai | README disinkronkan; lihat juga #10 |

---

# MASALAH BARU (audit 2026-12-25)

## 10. Tidak bisa join dari MCPE — protokol & panduan tidak cocok 🔴

Ini penjelasan paling langsung kenapa **"saya gak bisa join"**.

### 10a. README menyuruh cara join yang tidak didukung kode
- `README.md` baris 55–62: **Play → Servers → Add Server**, alamat IP LAN,
  port **19132**.
- Cara itu di MCPE memakai **RakNet UDP 19132** (`UnconnectedPing` →
  `UnconnectedPong` + discovery LAN).
- BRS **tidak mengimplementasikan RakNet sama sekali** (tidak ada kode
  `UnconnectedPing`/Pong). Port **TCP 19132** dipakai untuk HTTP signaling
  `/v1/join`, sedangkan **UDP 19140** dipakai untuk ICE/DTLS/SCTP.
- Akibat: MCPE mengirim ping ke UDP 19132 yang **tidak dibuka**, jadi server
  tidak muncul / "Server unreachable" di daftar server.

### 10b. Tidak ada tautan undangan NetherNet yang bisa dipakai pemain
- Kode hanya melayani `GET /v1/join` (JSON info) dan
  `POST /v1/join/{id}` (SDP offer → answer).
- Tidak ada fitur yang **membuat/menampilkan invite link** di TUI maupun Web UI,
  padahal `dokumentasi-server.md` XXXI.8 mengklaim tautan undangan dihasilkan
  lewat halaman web di `http://<IP>:19132`.
- Tanpa klien yang benar-benar mengirim `POST /v1/join/{id}` (yaitu layanan
  NetherNet resmi), alur WebRTC tidak pernah dimulai.

### 10c. `/v1/join` mengumumkan protokol yang salah untuk klien 1.26.70+
- `load_info()` (baris 2387–2406) **hardcoded** `protocol: 2225` dan
  `version: "1.26.66"` → `join_info_json()` (baris 2477) selalu mengembalikan
  itu pada `GET /v1/join`.
- Klien 1.26.70.3 / 1.26.71.1 memakai **protokol 2259**. Meski `game_handle()`
  menyesuaikan `peer.step.protocol` saat `RequestNetworkSettings`, info di
  `/v1/join` bisa membuat klien menolak lebih awal sebagai versi tidak cocok.
- `send_resource_pack_stack()`/`enter_world()` sudah memakai
  `version_for_protocol()`, tetapi **`GET /v1/join` tidak**.

### 10d. Sesi join bersifat global tunggal (1 pemain saja)
- `cmd_core()` membuat **satu** `Arc<Mutex<Option<Session>>>` (baris 2570).
- Setiap `POST /v1/join/{id}` **menimpa** sesi itu (baris 2736), tanpa map per
  `network_id`.
- `udp_packet()` memakai `sess.offer.local_pwd` dari sesi terakhir untuk
  memvalidasi STUN (baris 5260–5271).
- Akibat: **2 pemain tidak bisa join bersamaan**, dan retry/gagal join yang
  mengirim POST baru akan merusak sesi pemain pertama.

### 10e. Handler gameplay & paketnya masih aproksimasi
- `PK_PLAYER_AUTH_INPUT` (baris 7341) membaca posisi dari offset tetap dengan
  komentar *"approximasi format Bedrock"* — bukan parsing skema paket asli.
- `PK_INVENTORY_TRANSACTION` (baris 7368) membaca `posisi + runtime_id` dari
  offset 1 dengan komentar *"Format pendekatan"* — format Bedrock asli jauh
  lebih kompleks (action list, transaction type, item stack NBT).
- `PK_COMMAND_REQUEST` (baris 7385) membaca seluruh payload sebagai string
  UTF-8 mentah, padahal paket aslinya berisi `commandOrigin` + panjang command.
- Jadi meskipun alur signaling berhasil, paket-paket ini kemungkinan besar
  tidak akan dipahami dengan benar oleh klien asli.

**Yang perlu diperbaiki:** putuskan & implementasikan satu jalur join yang
benar-benar didukung MCPE (RakNet LAN + `UnconnectedPong`, atau integrasi
NetherNet yang valid), perbaiki info protokol di `/v1/join`, dan ganti
`Option<Session>` dengan map per `network_id`.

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
- Semua world yang dibuat tampil **identik** (lantai batu + 1 pohon), jadi
  "banyak world" saat ini hanya banyak folder + nama, bukan banyak dunia yang
  benar-benar berbeda.

**Yang perlu diputuskan/diperbaiki:** apakah server hanya boleh 1 world aktif
(lalu sembunyikan/sederhanakan tombol create world + wajibkan restart dengan
pemberitahuan jelas), atau mendukung pemilihan world saat join / multi-instance.

---

## 12. Tidak ada cara menambah Addon / Resource Pack ke world server 🟠

Sesuai pengamatan pengguna.

### Bukti di kode
- `cmd_init` (baris 981–989) dan `cmd_doctor` (baris 1329) membuat folder
  `behavior_packs/`, `resource_packs/`, `system_behavior_packs/`,
  `system_resource_packs/`.
- Web UI menampilkan bagian pack & bisa memindahkan folder pack berdasarkan
  `manifest.json` (`/action/useres`, `/action/sysbp`, baris 11461–11464,
  11047, 11697–11712).
- **Tetapi core tidak pernah membaca folder pack itu sama sekali:**
  - `login_sequence()` (baris 6925–6933) selalu mengirim
    `PK_RESOURCE_PACKS_INFO` dengan `texturePacks count = 0`,
    `hasAddons = 0`, `hasScripts = 0`.
  - `send_resource_pack_stack()` (baris 6945–6952) selalu mengirim
    `PK_STACK` dengan `resourcePacks count = 0`, `experiments count = 0`.
  - Tidak ada penanganan `ResourcePackDataInfo`, `ResourcePackChunkRequest`,
    `ResourcePackChunkData`, atau pengiriman isi paket ke klien.
  - Tidak ada pemuatan `behavior_packs` / manifest / script API.

### Dampak
Memasukkan `.mcpack`/`.mcaddon` ke folder `resource_packs` atau
`behavior_packs` (atau memindahkannya lewat Web UI) **tidak memberi efek apa pun**
saat join. Addon, tekstur kustom, dan script tidak akan pernah aktif.

---

## 13. `/action/server_config_save` menimpa seluruh `server.properties` 🟡

Baris 11567–11602 menulis ulang file dengan **hanya 8 kunci**:
`server-port`, `gamemode`, `max-players`, `view-distance`, `level-name`, `motd`,
`force-gamemode`, `online-mode`.

Semua kunci lain **terhapus** — termasuk `difficulty`, `allow-list`,
`tick-distance`, `threads`, `max-threads`, `player-idle-timeout`, dll.

**Dampak berbahaya:** menyimpan konfigurasi lewat Web UI bisa **tanpa sengaja
menonaktifkan allowlist** (menggusur perbaikan Issue #4) dan mengubah perilaku
server lain. Seharusnya update per-key, bukan timpa seluruh file.

---

## 14. "0 warning" diperoleh sebagian dari suppress global, bukan perbaikan 🟡

Baris 1 `main.rs`:
```rust
#![allow(dead_code, unused_variables, unreachable_patterns, unreachable_code)]
```
Ditambahkan di commit `8f9e11c` ("Perbaikan Issue #7").

Akibatnya warning tidak muncul walau masih ada kode bermasalah, misalnya
`world_chunk_payload()` baris 6736 menghitung `let cell = cell_index(*x, *y - (sec as i32 * 16 - 64), *z);`
dengan rumus yang salah lalu **dihitung ulang** dengan benar di baris 6738–6740
(variabel pertama tidak terpakai). Masih ada pula fungsi/field yang tidak
dipakai. Status #7 sebaiknya dibaca sebagai "warning disembunyikan", bukan
"semua dead code dibersihkan".

---

## 15. Chunk tunggal & batas dunia tidak konsisten 🟡

- `world_chunk_payload()` (baris 6718) hanya mengirim **chunk (0,0)** dengan
  **9 seksi** (Y = -64..80).
- `PK_DIMENSION_DATA` (baris 6641–6652) mengumumkan `minY = -64`,
  `heightRange = 384` (Y sampai 320).
- `PK_SUBCHUNK_REQUEST` (baris 6822) membalas semua permintaan di luar itu
  sebagai `success_all_air`.
- `NetworkChunkPublisher` hanya menyiarkan radius 64 blok di sekitar (0,64,0).
- Tidak ada generator chunk dinamis → pemain bisa berjalan keluar dari lantai
  batu ke udara kosong (void), dan tidak ada terrain di luar chunk (0,0).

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

1. **#10 — Perbaiki mekanisme join** (paling mendesak: pengguna tidak bisa
   join). Putuskan jalur join yang benar (RakNet LAN vs NetherNet), perbaiki
   protokol di `/v1/join`, ganti `Option<Session>` jadi map per `network_id`,
   lalu uji join dari MCPE asli (#5).
2. **#11 — Perjelas / perbaiki mekanisme world aktif** (sinkronkan `WORLD`,
   save thread, dan tombol "Jadikan world aktif"; tentukan apakah multi-world
   benar-benar didukung atau hanya 1 world).
3. **#12 — Dukungan Addon / Resource Pack** (baca `manifest.json`, kirim
   `ResourcePacksInfo` + `ResourcePackStack` + `ResourcePackDataInfo/Chunk` ke
   klien; atau nyatakan jelas di UI bahwa pack belum didukung).
4. **#10e + #1 — Ganti parsing paket aproksimasi** dengan skema Bedrock asli;
   lengkapi tick loop, inventory, entitas, death/respawn.
5. **#13 — Update `server.properties` per-key**, jangan timpa seluruh file.
6. **#15 — Generator chunk dinamis** / konsistensi heightRange dengan
   `DimensionData`.
7. **#6 — Tambah integration test + CI** GitHub Actions.
8. **#8 — Aktifkan kompresi &/atau relay TURN** untuk join dari luar LAN.
9. **#14 — Hapus `allow(...)` global** dan bersihkan dead code yang tersisa.

---

*Dokumen ini dihasilkan dari audit kode pada commit `7eb60c8`. Nomor baris
bersifat perkiraan (±) karena kode terus berkembang; gunakan pencarian teks
sebagai acuan utama.*