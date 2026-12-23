# DAFTAR MASALAH PROYEK BRS

Hasil audit menyeluruh (build, test, kode `brserver/src/main.rs` ~11.800 baris,
dokumentasi, dan riwayat git). Ditulis: **2026-12-23**.

**Status dasar:** `cargo build --release` lulus, `cargo test` 9/9 lulus, git
bersih dan sinkron dengan `origin/main` (`380675c`).

**Catatan desain:** struktur **satu file** (`brserver/src/main.rs`, tanpa
dependensi pihak ketiga, std-only) adalah **syarat proyek**, bukan masalah —
tidak terdaftar sebagai kekurangan di dokumen ini.

---

## Ringkasan severity

| # | Kategori | Severity | Dampak |
|---|----------|----------|--------|
| 1 | Gameplay tidak hidup (gerakan/blok tidak ditangani) | 🟡 Sedang | Handler dasar ditambahkan (gerakan, blok, perintah) — perlu uji MCPE asli |
| 2 | Dunia tidak persisten | 🟡 Sedang | Blok tersimpan di blocks.dat, dimuat saat join — perlu uji MCPE asli |
| 3 | Auth Web UI rusak di browser | 🔴 Kritis | Semua aksi Web UI balas 401 |
| 4 | Semua pemain otomatis operator + allowlist tidak ditegakkan | 🟠 Tinggi | Keamanan |
| 5 | Belum diuji dengan MCPE asli | 🟠 Tinggi | Protokol belum terbukti |
| 6 | Testing minim + tidak ada CI | 🟠 Tinggi | Regresi mudah lolos |
| 7 | 41 warning compiler + dead code + sisa debug | 🟡 Sedang | Kebersihan kode |
| 8 | Tidak ada TURN/relay + kompresi mati | 🟡 Sedang | Join dari luar LAN terbatas |
| 9 | Dokumentasi tidak sinkron dengan kode | 🟡 Sedang | menyesatkan pengguna |

---

## 1. Gameplay tidak hidup 🟡 (DITANGANI PARSIAL)

Server sekarang menangani paket gameplay dasar:

| Fitur | Status | Bukti |
|---|---|---|
| Gerakan pemain (`PlayerAuthInput`) | **Ditangani** | Posisi pemain diupdate, disiarkan ke pemain lain lewat AddActor/MoveActor |
| Pecah/pasang blok (`InventoryTransaction`) | **Ditangani** | Perubahan blok disimpan ke WORLD_BLOCKS dan blocks.dat |
| Perintah in-game (`/help`, `/stop`, `/tp`) | **Ditangani** | Respon teks ke klien |
| Pemain lain terlihat (`AddActor`) | **Ditangani** | Saat join, pemain baru menerima AddActor untuk semua pemain lain, dan sebaliknya |
| Inventory / crafting / entitas / mob | Belum ada | — |
| Tick loop / siklus siang-malam | Belum ada | Tidak ada game loop di sisi server |
| Death / respawn | Belum ada | — |

**Akibat:** pemain bisa join, bergerak, melihat pemain lain, pecah/pasang blok, dan menggunakan perintah dasar. Namun belum ada tick loop, death/respawn, atau entitas non-pemain.

---

## 2. Dunia tidak persisten 🟡 (DITANGANI PARSIAL)

- Chunk sekarang memuat blok tersimpan dari `blocks.dat` lewat `WORLD_BLOCKS` (main.rs ± baris 6633, `world_chunk_payload`).
- Blok yang diubah pemain disimpan saat `InventoryTransaction` dan saat pemain keluar (`PK_DISCONNECT`).
- `PK_SUBCHUNK_REQUEST` merespons dengan blok tersimpan (success_with_data) bukan selalu all air.
- `blocks.dat` disimpan per world di `worlds/<nama>/blocks.dat`.

**Akibat:** perubahan blok tetap tersimpan setelah restart. Namun belum ada penyimpanan otomatis periodik (hanya saat pemain keluar) dan belum ada penyimpanan entitas/mob.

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

## Urutan prioritas yang disarankan

1. **Uji join dari MCPE asli** (langkah berdampak tertinggi menurut dokumentasi
   sendiri; perbaiki format chunk bila klien menolak).
2. **Selesaikan handler gameplay** (tick loop, death/respawn, entitas non-pemain)
   dan **penyimpanan periodik** world (bukan hanya saat pemain keluar).
3. **Perbaiki auth Web UI** (login form/cookie) — fitur Web UI saat ini mati
   di browser.
4. **Tegakkan `allowlist.json`/`permissions.json`** + set `permissionLevel`
   per pemain (saat ini semua pemain operator).
5. **Bersihkan 41 warning** + hapus sisa debug (tetap dalam satu file,
   sesuai syarat desain proyek).
6. **Tambah CI** GitHub Actions (`cargo build --release && cargo test`).
7. Perbarui dokumentasi yang basi (bagian 9).

---

*Dokumen ini dihasilkan dari audit kode pada commit `380675c`. Nomor baris
bersifat perkiraan (±) karena kode berkembang; gunakan pencarian teks sebagai
acuan utama.*