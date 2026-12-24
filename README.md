# BRS — Bedrock Server Helper (Rust, std-only, 0 dependencies)

Server Minecraft Bedrock buatan sendiri, ditulis ulang dalam **Rust** tanpa pustaka pihak
sekaligus (`[dependencies]` di `Cargo.toml` kosong). Cocok untuk HP/Termux Android.

Fokus: **ringan, 100% buatan sendiri, dan siap dijalankan dari satu perintah.**

## Versi Minecraft yang didukung

| Protocol | Versi Minecraft | Keterangan |
|----------|----------------|------------|
| **2225** | 1.26.60 / 1.26.66 | Versi utama |
| **2259** | 1.26.70 / 1.26.70.3 / 1.26.71.1 | Dideteksi otomatis dari klien |

Core menyesuaikan `NetworkSettings` dan runtime ID blok secara otomatis sesuai protokol
yang klien kirim saat join (`RequestNetworkSettings`).

---

## Mulai Cepat (3 Langkah)

### Langkah 1: Build

```sh
cd ~/AN-UI/brserver
cargo build --release
```

Biner hasil: `brserver/target/release/brs`

### Langkah 2: Jalankan

Pilih salah satu:

```sh
# Opsi A: Core server langsung (tanpa TUI/Web UI)
~/.brs

# Atau dengan alias (setelah ditambahkan ke ~/.bashrc):
brs c

# Opsi B: TUI saja
brs t

# Opsi C: Web UI saja
brs w

# Opsi D: TUI + Web UI sekaligus
brs all
```

Folder server otomatis dipakai: **`~/mcserver`** (world `worlds/world/level.dat`,
`server.properties`, `keys/`, `logs/`).

### Langkah 3: Join dari MCPE

**Penting:** BRS menggunakan protokol **NetherNet** (HTTP + WebRTC/DTLS), **bukan RakNet** standar MCPE. Karena itu, MCPE tidak bisa join melalui layar "Servers → Add Server" biasa (yang memakai RakNet UDP 19132).

Untuk join, Anda memerlukan klien yang mendukung NetherNet signaling:
1. Pastikan server berjalan: `~/.brs` (atau `brs c`)
2. Cek IP LAN: `brs ip` atau lihat TUI bagian NETWORK → LAN
3. Server menyediakan info join di: `http://<IP-LAN>:19132/v1/join` (HTTP GET)
4. Klien NetherNet mengirim SDP offer via `POST /v1/join/<id>` dan memulai WebRTC DTLS/SCTP

Port yang harus dibuka/di-forward:
- **TCP 19132** — HTTP signaling (GET /v1/join, POST /v1/join/<id>)
- **UDP 19140** — ICE/DTLS/SCTP transport

Jika tidak bisa join, lihat bagian **Troubleshooting** di bawah.

**Catatan:** Protokol login telah diverifikasi dengan alat uji (probe) bawaan, tetapi join dari aplikasi MCPE asli belum berhasil karena MCPE asli memakai RakNet, bukan NetherNet. Ini adalah keterbatasan protokol yang perlu diatasi dengan implementasi RakNet LAN discovery atau klien NetherNet khusus.

---

## Perintah Lengkap (CLI)

Format: `brs <perintah> [DIR] [opsi]`

| Perintah | Alias | Fungsi |
|----------|-------|--------|
| `all [DIR]` | `panel`, `gui` | Buka **TUI + Web UI** sekaligus (direkomendasikan) |
| `go [DIR]` / `start [DIR]` | `r`, `s` | Jalankan server + monitoring |
| `c [DIR]` / `core [DIR]` | `c` | Server langsung, tanpa TUI |
| `t [DIR]` / `tui [DIR]` | `t` | TUI saja |
| `w [DIR]` / `web [DIR]` | `w` | Web UI saja |
| `stop [DIR]` | — | Matikan server (tanpa pkill) |
| `ip` | `net` | Cek IP LAN + IP publik + status NAT |
| `init [DIR]` | — | Buat/siapkan folder server |
| `harden [DIR]` | — | Set hardcore (IsHardcore=1, difficulty=hard, gamemode=survival) |
| `worlds [DIR]` | — | Daftar world + status |
| `export [DIR] --world NAME` | — | Ekspor `.mcworld` |
| `backup [DIR] [--world NAME]` | — | Backup world |
| `import [DIR] --file FILE` | — | Impor `.mcworld` |
| `players [DIR] (list\|add\|remove)` | — | Kelola pemain |
| `doctor [DIR]` | — | Cek kesehatan |
| `setup [DIR]` | — | Setup awal |
| `help` | `-h` | Bantuan |

Contoh:

```sh
brs c                                          # server langsung, ~/mcserver
brs go --port 20000 --udp-port 20100           # ganti port
brs c --ip 140.213.150.165                     # umumkan IP publik
brs stop                                       # matikan server
```

Alias direkomendasikan (tambahkan ke `~/.bashrc`):

```sh
export BRS="$HOME/AN-UI/brserver/target/release/brs"
alias brs="$BRS"
alias .brs="$HOME/.brs"
alias mcs="$HOME/.brs"
```

---

## Cara Isi IP dan Port (Penting)

Berikut detail lengkap cara mengatur IP dan port.

### A. Port yang Digunakan

| Port | Protokol | Fungsi | Cara Mengatur |
|------|----------|--------|-------------|
| **19132** | TCP | Sinyal NetherNet + HTTP `GET /v1/join` | `--port N` atau `server-port=N` di `server.properties` |
| **19140** | UDP | Data game (ICE/WebRTC) | `--udp-port N` |
| **19131** | HTTP | Web UI / panel | `--port N` pada `brs w`, atau `--web-port N` pada `brs all` |
| **19133** | TCP | Console internal (`127.0.0.1` saja) | Otomatis = TCP server + 1 |

Bind address (di mana server mendengarkan):
- `--host 0.0.0.0` (default) → semua antarmuka jaringan
- `--host 127.0.0.1` → hanya HP itu sendiri (untuk uji coba lokal)

### B. IP yang Diumumkan ke Klien

Ini IP yang akan ditulis ke dalam SDP/join sehingga klien MCPE tahu ke mana harus connect.

Urutan prioritas:
1. **`--ip <IP>`** (perintah langsung)
2. **`BRS_IP=<IP>`** (environment variable)
3. Deteksi IP LAN otomatis

Contoh:

```sh
# IP LAN (pemain di WiFi yang sama)
brs c --ip 192.168.1.2

# IP publik (setelah port forward di router)
brs c --ip 140.213.150.165

# Hostname DDNS (di-resolve tiap ada join)
BRS_IP=namamu.ddns.net brs c
```

### C. Melihat IP Saat Ini

```sh
brs ip
```

Contoh output:

```text
[ip] LAN   : 192.168.1.2  (TCP 19132 / UDP 19140)
[ip] PUBLIK: 140.213.150.165  (hasil HTTP)
[ip] status: NAT — router punya IP 140.213.150.165
[ip] artinya: perlu port forward TCP 19132 dan UDP 19140 ke IP LAN 192.168.1.2, atau pakai relay/TURN.
```

### D. Edit server.properties (Opsional)

File: `~/mcserver/server.properties`

```properties
server-port=19132
level-name=world
motd=Dunia brs
gamemode=survival
difficulty=normal
max-players=10
view-distance=10
tick-distance=4
threads=2
```

Edit dengan `nano ~/mcserver/server.properties` lalu simpan (Ctrl+O, Enter, Ctrl+X).

---

## TUI (Tampilan Penuh Layar)

Jalankan TUI: `brs t` atau `brs tui`. Jalankan core server: `~/.brs`.

Tampilan berisi kotak:
* **HEADER** — nama, versi, protokol, pemain online, uptime
* **MENU** — daftar pilihan
* **SERVER** — Status, PID, Core, TCP, UDP, Dir, Web UI
* **NETWORK** — LAN, Public (IP publik dari STUN/HTTP), catatan CGNAT
* **PEMAIN** — daftar pemain online (live)
* **WORLDS** — daftar world + status
* **DDNS** — layanan, aktif, nama, status update
* **LOG** — log server (bisa digulung)
* **PESAN** — pesan terakhir

### Tombol TUI

| Tombol | Fungsi |
|--------|--------|
| `1`–`9` | Pilih menu 1–9 langsung |
| `0` | Menu 10: health check + IP |
| `a` / `c` | Menu 11: kirim perintah console |
| `b` | Menu 12: set/update DDNS |
| `o` | **Buka daftar world** (pilih → harden / export / backup / aktifkan) |
| `?` | Buka/tutup overlay bantuan |
| `f` | Nyala/mati "ikuti log" |
| `w` | Mulai/hentikan Web UI |
| `s` | Mulai/hentikan server |
| `r` | Restart server |
| `↑` `↓` `j` `k` `Tab` `Home` `End` | Pindah pilihan menu |
| `Enter` / `Space` | Jalankan pilihan yang tersorot |
| Klik / tap baris menu | Jalankan menu itu (layar sentuh jalan) |
| Roda mouse / `PgUp` `PgDn` | Gulung kotak LOG |
| `q` / `Ctrl-C` | Keluar bersih (Web UI + server anak ikut mati) |

### Contoh Alur TUI

1. `brs t` → TUI terbuka. (Atau `~/.brs` untuk langsung menjalankan core server.)
2. Tekan `1` → server mulai jalan (Status RUNNING).
3. Tekan `2` → Web UI nyala di `http://192.168.1.2:19131`.
4. Tekan `o` → pilih world → `s` → jadikan world aktif.
5. Tekan `q` → keluar, server tetap jalan di latar.

---

## Web UI

Akses di browser HP/PC: `http://<IP-LAN>:19131`

Contoh: `http://192.168.1.2:19131`

Alamat ini juga muncul di TUI ketika Web UI nyala.

### Halaman Web UI

| Bagian | Isi |
|--------|-----|
| **Versi Minecraft didukung** | 2225/2259, 1.26.60–1.26.71.1 |
| **SERVER** | Status, PID, Core, TCP, UDP, Dir, Web UI |
| **Actions** | Start / Stop / Restart server |
| **Console** | Kirim `list`, `say`, `kick` |
| **Create World** | Buat world baru + nama |
| **Worlds** | Daftar world, klik nama untuk membuka |
| **World detail** | Status, path, info level.dat (seed/mode/hardcore) |
| **Aksi world** | Harden, Export `.mcworld`, Backup, Jadikan world aktif, Kembali |
| **DDNS** | Form DuckDNS / No-IP / URL sendiri, tombol Simpan & Uji sekarang |
| **Log** | Log server langsung |

### Cara Make World Aktif di Web UI

1. Buka `http://<IP>:19131`
2. Klik nama world di tabel "Worlds"
3. Halaman detail world akan muncul
4. Klik **Jadikan world aktif**
5. Server akan menggunakan world tersebut saat dijalankan ulang

---

## Console Server

Saat server jalan, perintah berikut bisa dikirim (lewat TUI menu `a`, Web UI
Console, atau stdin pipe):

```
help              daftar perintah
list              jumlah + nama pemain online
say <pesan>       broadcast chat ke semua pemain
kick <nama>       keluarkan pemain dari server
stop              hentikan server
```

Console juga tersedia via TCP lokal `127.0.0.1:19133` (dipakai TUI/Web UI).

Contoh:

```sh
echo "list" | brs c
echo "say halo semua" | brs c
```

---

## DDNS (Domain Name Dinamis) — Langkah Demi Langkah

Karena IP publik HP sering berubah (terutama pakai data seluler), **DDNS**
memberi nama domain tetap yang selalu mengarah ke IP terbaru Anda. Pemain lain
cukup masukkan nama domain (mis. `namaku.duckdns.org`) di MCPE, bukan angka IP
yang berubah-ubah.

### A. Cara Dapat Domain DDNS (Pilih Salah Satu)

#### Opsi 1: DuckDNS (Gratis, Cepat, Tidak Perlu Kartu Kredit)

1. Buka browser di HP: **https://www.duckdns.org**
2. Login dengan **Google** atau **GitHub** (pilih salah satu).
3. Di halaman utama, ketik nama domain yang ingin dipakai di kotak "Domains",
   misal: `brs-saya` (tanpa titik).
4. Klik **Add Domain**.
5. Domain jadi: `brs-saya.duckdns.org`.
6. Di bawah domain, salin **Token** (deretan huruf/angka panjang).
7. Siapkan di TUI/Web UI:
   - Layanan: **DuckDNS**
   - Domain: `brs-saya` (hanya nama, tanpa `.duckdns.org`)
   - Token: `abc123xyz...` (yang baru disalin)

#### Opsi 2: No-IP (Gratis, Tapi Perlu Konfirmasi Setiap 30 Hari)

1. Buka browser: **https://www.noip.com/sign-up**
2. Isi email dan buat password, lalu daftar.
3. Buka email aktivasi dari No-IP dan klik link verifikasi.
4. Login ke dashboard No-IP.
5. Klik **Create Hostname**:
   - Hostname: `brs-saya`
   - Domain: pilih `ddns.net` (atau yang tersedia gratis)
   - Hasil: `brs-saya.ddns.net`
   - IP Address: biarkan kosong atau isi IP publik saat ini (lihat `brs ip`)
6. Klik **Create Hostname**.
7. Siapkan di TUI/Web UI:
   - Layanan: **No-IP**
   - Host: `brs-saya.ddns.net`
   - User: email No-IP Anda
   - Pass: password No-IP Anda

> Catatan: Gratis No-IP perlu **diklik konfirmasi email setiap 30 hari**, jika tidak
> hostname akan dicabut.

---

### B. Cara Masukkan DDNS Lewat TUI

Jalankan TUI: `brs t` atau `brs tui`.

1. Tekan tombol **`b`** (buka menu DDNS).
2. Layar akan menampilkan:
   ```
   --- DDNS (nama tetap, IP berubah) ---
   status: belum pernah diuji
   layanan [duckdns/noip/custom] (kosong=tidak ubah): _
   ```
3. Ketik `duckdns` atau `noip`, lalu tekan **Enter**.
4. Isi sesuai layanan yang dipilih:

   **Untuk DuckDNS:**
   - `domain (tanpa .duckdns.org) []:` → ketik `brs-saya`, Enter
   - `token DuckDNS []:` → ketik token yang disalin, Enter

   **Untuk No-IP:**
   - `hostname []:` → ketik `brs-saya.ddns.net`, Enter
   - `user/email []:` → ketik email No-IP, Enter
   - `password:` → ketik password No-IP, Enter

5. `interval detik (min 60) [600]:` → tekan Enter (pakai 600 = 10 menit) atau
   ketik angka lain.
6. `aktifkan? [y/n] (kosong=tidak ubah):` → ketik **`y`**, Enter.
7. `uji update sekarang? [y/n]:` → ketik **`y`**, Enter.
   - Tunggu sebentar, akan muncul respons seperti:
     `-> 140.213.150.165 [200 OK]` (berhasil)
   - Jika gagal, periksa kembali domain/token/password.
8. Tekan **Enter** untuk kembali ke menu utama TUI.

DDNS sekarang aktif dan akan diperbarui otomatis setiap interval yang ditentukan.

---

### C. Cara Masukkan DDNS Lewat Web UI

1. Buka browser: `http://<IP-LAN>:19131` (mis. `http://192.168.1.2:19131`)
   - Pastikan server BRS sedang jalan (TUI menu `1` atau `brs c`).
2. Cari kartu **DDNS (nama tetap, IP berubah)** di halaman Web UI.
3. Isi formulir:
   - **Layanan**: pilih `duckdns` atau `noip` atau `URL sendiri`
   - **Domain DuckDNS**: `brs-saya` (untuk DuckDNS)
   - **Token DuckDNS**: tempelkan token
   - **Host No-IP**: `brs-saya.ddns.net` (untuk No-IP)
   - **User No-IP**: email No-IP
   - **Password No-IP**: password No-IP
   - **URL sendiri**: (opsional, untuk layanan lain) contoh:
     `https://www.duckdns.org/update?domains=namamu&token={TOKEN}&myip={IP}`
   - **Interval (detik)**: `600` (10 menit)
   - Centang **Aktifkan DDNS**
4. Klik tombol **Simpan DDNS**.
5. Klik tombol **Uji sekarang** untuk mencoba segera.
   - Pesan akan muncul di bawah form, mis. `DDNS disimpan (aktif). -> 140... [200 OK]`.

---

### D. Cek Apakah DDNS Berhasil

1. Buka terminal, jalankan:
   ```sh
   brs ip
   ```
2. Atau buka `~/mcserver/ddns.status`:
   ```sh
   cat ~/mcserver/ddns.status
   ```
3. Contoh hasil berhasil:
   ```text
   time=2026-12-19 10:30:00
   msg=brs-saya.duckdns.org -> 140.213.150.165 [200 OK]
   ```
4. Uji dari HP lain (bukan WiFi yang sama):
   ```sh
   getent hosts brs-saya.duckdns.org
   ```
   Harus muncul IP publik Anda.

---

### E. Gunakan DDNS di Server BRS

Setelah DDNS aktif, jalankan server dengan nama domain:

```sh
brs c --ip brs-saya.duckdns.net
```

Server akan menerjemahkan nama domain ke IP terbaru setiap kali ada klien yang
mau join. Jadi meski IP publik berubah, pemain tetap bisa join dengan nama
domain yang sama.

---

### E. Membuat Skrip Pembaruan Otomatis (Opsional)

Jika ingin DDNS diperbarui secara teratur tanpa membuka TUI/Web, buat skrip:

```sh
nano ~/mcserver/ddns.sh
```

Isi:

```sh
#!/data/data/com.termux/files/usr/bin/env bash
BR="$HOME/AN-UI/brserver/target/release/brs"
while true; do
  "$BR" ip --update "https://www.duckdns.org/update?domains=brs-saya&token=TOKEN&myip={IP}" >/dev/null 2>&1
  sleep 600
done
```

Simpan (Ctrl+O, Enter, Ctrl+X), lalu jalankan di terminal terpisah:
```sh
bash ~/mcserver/ddns.sh &
```

---

### Daftar Penyedia DDNS Gratis

| Penyedia | Contoh Domain | Gratis? | Catatan |
|----------|---------------|---------|---------|
| DuckDNS | `namamu.duckdns.org` | Ya | Tidak perlu konfirmasi berkala |
| No-IP | `namamu.ddns.net` | Ya | Perlu konfirmasi email setiap 30 hari |
| Custom | URL Anda sendiri | Tergantung | Pakai penanda `{IP}` di URL |

⚠️ `ddns.conf` berisi token/password — **jangan dibagikan** ke orang lain dan
jangan commit ke GitHub.

Layanan yang **hanya** menerima HTTPS (contoh DuckDNS) dipakai melalui `curl`
(tersedia di Termux) karena program ini tidak punya klien TLS sendiri.

---

## World & level-name

World aktif ditentukan oleh `level-name` di `server.properties` (default:
`world`). Folder world ada di `~/mcserver/worlds/<level-name>/`.

### Cara Ganti World Aktif

**Lewat Web UI:**
1. Buka `http://<IP>:19131`
2. Klik nama world di tabel "Worlds"
3. Halaman detail world akan muncul
4. Klik **Jadikan world aktif**
5. Server akan menggunakan world tersebut saat dijalankan ulang

**Lewat TUI:**
1. Tekan `o` → pilih world
2. Tekan `s` → jadikan world aktif

**Lewat Edit Manual:**
Edit `~/mcserver/server.properties`:

```properties
level-name=nama-world-lain
```

---

## Logging

Setiap peristiwa penting (login, chat, console, DDNS) dicatat:

* Layar (stdout) — terlihat saat menjalankan `brs c` langsung.
* Berkas: `~/mcserver/logs/server-YYYYMMDD.log` (satu berkas per hari UTC).

Contoh isi:

```text
[2026-12-19 07:51:08] [chat] [Server] halo server
[2026-12-19 07:51:09] [core] console: server dihentikan
```

---

## Troubleshooting

| Masalah | Kemungkinan Penyebab | Solusi |
|---------|---------------------|--------|
| Server tidak bisa start | Port sudah dipakai | Ganti port: `brs go --port 20000 --udp-port 20100` |
| MCPE tidak bisa join | IP salah / port tidak dibuka / MCPE pakai RakNet bukan NetherNet | Cek `brs ip`, pastikan IP LAN benar, port forward TCP 19132 + UDP 19140. MCPE asli belum bisa join (perlu RakNet atau klien NetherNet khusus) |
| Web UI tidak muncul | Port 19131 tidak nyala | Tekan `2` di TUI atau jalankan `brs w` |
| IP publik tidak terdeteksi | Internet/STUN terblokir | Cek `brs ip`, pastikan HP terkoneksi internet |
| CGNAT (tidak bisa dari luar) | Operator membagi IP | Pakai VPS ber-IP publik atau relay/tunnel |
| Server berhenti sendiri | Crash / out of memory | Cek `logs/server-YYYYMMDD.log` |

---

## Struktur Repository

```
AN-UI/                 <- direktori proyek
├── README.md          <- panduan ini
├── dokumentasi.md     <- indeks dokumentasi
├── dokumentasi-server.md   <- pembuatan server + protokol (BAGIAN VI–XXXI.23)
├── dokumentasi-ui-mc.md    <- analisis UI/UX Minecraft Bedrock (BAGIAN I–V)
├── brserver/                 <- kode server (satu file)
│   ├── Cargo.toml            <- [dependencies] kosong
│   └── src/main.rs           -> seluruh kode (~12.000 baris)
├── .brs / .mcserver          <- launcher singkat
└── mcserver/                 <- folder server contoh (world, properties, keys, logs)
```

---

## Kontribusi & GitHub

Proyek ini dikelola di GitHub: https://github.com/KUNBU8U7B/BRS

```sh
git clone https://github.com/KUNBU8U7B/BRS.git
cd BRS
cd brserver && cargo build --release
~/.brs
```

Silakan buka **Issue** untuk laporan bug atau fitur, dan **Pull Request** untuk
perbaikan kode. Harap sertakan hasil `cargo test --release` dan log error
jika menemukan masalah.

---

## Batasan yang Jujur

* **Belum diuji join dengan MCPE asli sampai masuk dunia penuh** — protokol
  login sudah terverifikasi melalui alat uji (probe) sendiri, tetapi belum
  dicoba langsung dari aplikasi Minecraft Bedrock di HP.
* **ItemRegistry diisi** (8 entitas blok/item sesuai protokol). Terrain saat ini
  chunk datar: section 7 lantai batu, section 8 udara + pohon ok kecil (batang +
  daun) di tengah chunk.
* **WebRTC relay/TURN belum ada**. Koneksi dari internet sangat bergantung
  pada NAT/port forward yang benar. Jika operator pakai CGNAT, join dari luar
  tidak akan bekerja tanpa VPS/relay.
* **Tidak ada dependensi pihak ketiga** — semua protokol dikembangkan sendiri
  dari analisa statis APK dan skema protokol publik, bukan dicopy dari BDS
  atau Basalt.

---

Selamat mencoba! 🎮

Jika ada yang masih kurang jelas, silakan buka Issue di GitHub repository ini.