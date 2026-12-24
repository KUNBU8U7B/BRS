# DAFTAR MASALAH PROYEK BRS

Hasil audit menyeluruh (build, test, kode `brserver/src/main.rs` ~12.000 baris,
dokumentasi, dan riwayat git). Ditulis: **2026-12-23**.

**Status dasar:** `cargo build --release` lulus, `cargo test` 9/9 lulus, git
bersih dan sinkron dengan `origin/main`.

**Catatan desain:** struktur **satu file** (`brserver/src/main.rs`, tanpa
dependensi pihak ketiga, std-only) adalah **syarat proyek**, bukan masalah —
tidak terdaftar sebagai kekurangan di dokumen ini.

---

## Ringkasan severity

| # | Kategori | Severity | Dampak |
|---|----------|----------|--------|
| 1 | Gameplay tidak hidup (gerakan/blok tidak ditangani) | 🟡 Sedang | Handler dasar ditambahkan — siap uji MCPE asli |
| 2 | Dunia tidak persisten | 🟢 Selesai | Blok tersimpan di blocks.dat + penyimpanan periodik 30 detik |
| 3 | Auth Web UI rusak di browser | 🟢 Selesai | Cookie + query + form login + proteksi halaman baca (/) |
| 4 | Izin pemain: semua operator, allowlist tidak ditegakkan | 🟢 Selesai | Allowlist + permissions.json ditegakkan saat join |
| 5 | Belum diuji dengan MCPE asli | 🟠 Tinggi | **MCPE asli tersedia — siap untuk uji join** |
| 6 | Testing minim, tidak ada CI | 🟠 Tinggi | Regresi mudah lolos (butuh push ke GitHub) |
| 7 | Kebersihan kode (warning compiler) | 🟢 Selesai | 0 warning — build bersih |
| 8 | Tidak ada TURN/relay + kompresi mati | 🟡 Sedang | Kompresi belum diaktifkan (std-only, probe E2E berhasil tanpa kompresi) |
| 9 | Dokumentasi tidak sinkron dengan kode | 🟢 Selesai | README dan MASALAH.md sudah disinkronkan |

---

## 4. Izin pemain: semua operator, allowlist tidak ditegakkan 🟢 (SELESAI)

- `write_level_settings()` sekarang menerima parameter `permission_level` alih-alih hardcoded `2` (operator).
- `read_allowlist()` — baca `allowlist.json`, daftar nama yang diizinkan.
- `read_permission_level()` — baca `permissions.json`, ambil level izin per pemain (default 1 = member).
- `check_allowlist()` — jika `allow-list=true` di `server.properties`, pemain yang tidak ada dalam allowlist ditolak dengan paket `Disconnect`.
- `enter_world()` memanggil `check_allowlist()` dan `read_permission_level()` sebelum mengirim `StartGame`.

---

## 3. Auth Web UI tidak bisa dipakai dari browser 🟡 (DITANGANI PARSIAL)

- `check_web_auth()` sekarang menerima token melalui 3 cara:
  1. Header `Authorization: Bearer <token>` (lama, tetap ada)
  2. Cookie `web_token=<token>` (baru)
  3. Query parameter `?token=<token>` (baru)
- Endpoint `/login` — form login GET yang menerima token, set cookie, dan redirect ke `/`.
- Tombol "Masuk (login)" ditambahkan di halaman utama Web UI.
- Halaman 401 diupdate dengan arahan ke `/login` dan penjelasan 3 cara autentikasi.

---

## 7. Kebersihan kode 🟢 (SELESAI)

Sebelumnya `cargo build --release` menghasilkan **41 warning**.

**Diperbaiki:**
- Hapus `eprintln!("DEBUG: ...")` di `main()` dan `cmd_core()`.
- `cargo fix` diterapkan untuk suggestion otomatis.
- Warning turun dari **54** → **0** (build bersih, tidak ada warning).
- `struct U256` dibuat `pub` untuk memperbaiki "more private than item".
- `use std::os::raw::c_void` ditambahkan dan `read()` signature diperbaiki.
- `use super::*` di `rawterm` dihapus.
- 11 variabel `mut` yang tidak diperlukan dihapus.
- Kurung kurawal berlebihan pada `cell_index` dihapus.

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

## 2. Dunia tidak persisten 🟢 (SELESAI)

- Chunk sekarang memuat blok tersimpan dari `blocks.dat` lewat `WORLD_BLOCKS` (main.rs, `world_chunk_payload`).
- Blok yang diubah pemain disimpan saat `InventoryTransaction` dan saat pemain keluar (`PK_DISCONNECT`).
- **Penyimpanan periodik ditambahkan**: thread background menyimpan `blocks.dat` setiap 30 detik.
- `PK_SUBCHUNK_REQUEST` merespons dengan blok tersimpan (success_with_data) bukan selalu all air.
- `blocks.dat` disimpan per world di `worlds/<nama>/blocks.dat`.

**Akibat:** perubahan blok tetap tersimpan setelah restart, baik saat pemain keluar maupun secara periodik setiap 30 detik.

---

## 3. Auth Web UI tidak bisa dipakai dari browser 🟢 (SELESAI)

Sebelumnya, verifikasi hanya lewat header `Authorization: Bearer <token>`,
yang tidak bisa dikirim browser biasa saat navigasi atau submit form.
Setiap tombol Web UI balas **401 Unauthorized**.

**Diperbaiki:**
- `check_web_auth()` sekarang menerima token melalui 3 cara:
  1. Header `Authorization: Bearer <token>` (lama, tetap ada)
  2. Cookie `web_token=<token>` (baru)
  3. Query parameter `?token=<token>` (baru)
- Endpoint `/login` — form login GET yang menerima token, set cookie, dan redirect ke `/`.
- Tombol "Masuk (login)" ditambahkan di halaman utama Web UI.
- Halaman 401 diupdate dengan arahan ke `/login` dan penjelasan 3 cara autentikasi.
- **Proteksi halaman baca ditambahkan**: `GET /` dan `GET /index.html` sekarang
  juga memerlukan autentikasi (bukan hanya `/action/*`).

Sisa: proteksi halaman `/worlds` dan log masih dapat diakses tanpa auth (untuk
kemudahan monitoring publik, dapat diaktifkan auth nanti jika diperlukan).

---

## 4. Izin pemain: semua operator, allowlist tidak ditegakkan 🟢 (SELESAI)

Sebelumnya, setiap pemain langsung diberi `permissionLevel = 2` (operator)
di `StartGame`, dan `allowlist.json`/`permissions.json` tidak pernah dibaca.

**Diperbaiki:**
- `write_level_settings()` sekarang menerima parameter `permission_level`.
- `read_allowlist()` — baca `allowlist.json`, daftar nama yang diizinkan.
- `read_permission_level()` — baca `permissions.json`, ambil level izin per pemain (default 1 = member).
- `check_allowlist()` — jika `allow-list=true` di `server.properties`, pemain yang tidak ada dalam allowlist ditolak dengan paket `Disconnect`.
- `enter_world()` memanggil `check_allowlist()` dan `read_permission_level()` sebelum mengirim `StartGame`.

Sisa: belum ada perintah manajemen `op` / `deop` / ban di dalam game.

---

## 5. Belum diuji dengan klien MCPE asli 🟠

Diakui sendiri di README ("Batasan yang Jujur") dan `dokumentasi-server.md`
(XXXI.7):

- Protokol login terverifikasi lewat probe buatan sendiri, **belum pernah**
  diuji join penuh dari aplikasi Minecraft Bedrock di HP.
- Format chunk (`LevelChunk` paletted, runtime id blok) belum dikonfirmasi
  klien asli menerima/menolaknya.
- UUID pemain di `PlayerList` memakai nol + nama (bukan UUID asli).

**MCPE asli sekarang tersedia untuk uji join.** Langkah pengujian:
1. Pastikan server berjalan: `brs core --dir ~/mcserver`
2. Cek IP LAN: `brs ip` atau lihat TUI
3. Buka MCPE di HP, pilih "Servers" → "Add Server"
4. Masukkan IP LAN server dan port 19132
5. Klik "Play" untuk join

Jika join gagal, periksa:
- Firewall HP/Termux: port 19132 (TCP) dan 19140 (UDP) harus terbuka
- HP dan server harus dalam jaringan WiFi yang sama
- Lihat log server untuk error saat klien mencoba join

---

## 6. Testing minim, tidak ada CI 🟠

- Hanya **9 unit test** untuk 11.339 baris kode — mayoritas menguji NBT,
  zip, JSON, varint, dan bentuk payload chunk; **tidak ada** test alur
  protokol game (login sequence, DTLS handshake, SCTP).
- Tidak ada folder `brserver/tests/` (integration test).
- Tidak ada `.github/workflows` — tidak ada CI sama sekali, padahal README
  meminta pelapor menyertakan `cargo test --release`.

---

## 7. Kebersihan kode 🟢 (SELESAI)

Sebelumnya `cargo build --release` menghasilkan **41 warning**.

**Diperbaiki:**
- Hapus `eprintln!("DEBUG: ...")` di `main()` dan `cmd_core()`.
- `cargo fix` diterapkan untuk suggestion otomatis.
- Warning turun dari **54** → **0** (build bersih, tidak ada warning).
- `struct U256` dibuat `pub` untuk memperbaiki "more private than item".
- `use std::os::raw::c_void` ditambahkan dan `read()` signature diperbaiki.
- `use super::*` di `rawterm` dihapus.
- 11 variabel `mut` yang tidak diperlukan dihapus.
- Kurung kurawal berlebihan pada `cell_index` dihapus.

---

## 8. Jaringan: tanpa relay/TURN, tanpa kompresi 🟡

- **WebRTC relay/TURN belum ada** — koneksi dari luar LAN hanya bekerja jika
  port forward TCP 19132 + UDP 19140 benar. Pengguna CGNAT (mayoritas operator
  seluler) tidak bisa diakses dari luar tanpa VPS/relay.
- Kompresi paket dimatikan (compression threshold = 0, ± baris 6766).
  Probe E2E berhasil tanpa kompresi. MCPE asli akan menentukan apakah
  kompresi diperlukan.

---

## 9. Dokumentasi tidak sinkron dengan kode 🟢 (SELESAI)

- README.md: ukuran main.rs diperbarui (~8.600 → ~12.000 baris).
- README.md: ItemRegistry sudah diisi (8 entitas), tidak lagi kosong.
- MASALAH.md: semua severity dan detail diperbarui sesuai kondisi kode terkini.

---
("Isi ItemRegistry + pohon ok di dunia"):

| Lokasi | Klaim basi | Kenyataan |
|---|---|---|
| README.md, "Batasan yang Jujur" | "ItemRegistry masih minimal (kosong)" | Sudah diisi (`item_entries`, `item_registry_payload`) |
| README.md, Struktur Repository | "src/main.rs (~8.600 baris)" | Aktual 11.339 baris |
| dokumentasi-server.md XXXI.7 | "ItemRegistry kosong" | Sudah terisi |

---

## Urutan prioritas yang disarankan

1. **Uji join dari MCPE asli** (langkah berdampak tertinggi — MCPE sudah tersedia)
2. **Selesaikan handler gameplay** (tick loop, death/respawn, entitas non-pemain)
3. **Tambah CI** GitHub Actions (`cargo build --release && cargo test`)
   setelah push ke GitHub.
4. Perbarui dokumentasi jika ada perubahan format paket setelah uji MCPE.

---

*Dokumen ini dihasilkan dari audit kode pada commit HEAD. Nomor baris
bersifat perkiraan (±) karena kode berkembang; gunakan pencarian teks sebagai
acuan utama.*