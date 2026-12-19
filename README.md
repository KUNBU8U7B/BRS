# BRS — Bedrock Server Helper (Rust, std-only, no external crates)

Server Minecraft Bedrock yang ditulis ulang dari nol dalam **Rust**, tanpa pustaka pihak
sekaligus (`[dependencies]` di `Cargo.toml` kosong). Fokus: ringan berjalan di
HP/Termux (Android), protokol NetherNet (WebRTC/DTLS/SCTP) buatan sendiri,
login paket Bedrock, TUI penuh layar, Web UI, console server, logging, dan DDNS.

## Versi Minecraft yang didukung

**Minecraft Bedrock 1.26.60 – 1.26.71.1** — protocol **2225** (1.26.60 / 1.26.66)
dan **2259** (1.26.70 / 1.26.70.3 / 1.26.71.1). Core mendeteksi protocol dari
`RequestNetworkSettings` yang dikirim klien saat join dan menyesuaikan
`NetworkSettings` serta runtime ID blok secara otomatis.

| Protokol | Versi Minecraft | Perbedaan utama vs 2225 |
|---|---|---|
| 2225 | 1.26.60 / 1.26.66 | NetworkSettings 10 byte (tanpa SCTP Recovery Profile) |
| 2259 | 1.26.70 / 1.26.70.3 / 1.26.71.1 | NetworkSettings 11 byte (tambah SCTP Recovery Profile) |

## Mulai cepat

```sh
cd ~/AN-UI/brserver
cargo build --release          # membangun biner brserver/target/release/brs
~/.brs                         # SATU perintah: buka TUI + Web UI sekaligus
```

Folder server otomatis dipilih: `~/mcserver` (berisi `worlds/world/level.dat`,
`server.properties`, `keys/operator.bin`, `logs/`). Tidak perlu menuliskan
`--dir` jika pakai folder ini.

Alias direkomendasikan di `~/.bashrc`:

```sh
export BRS="$HOME/AN-UI/brserver/target/release/brs"
alias brs="$BRS"               # dari mana saja: cukup ketik brs
alias .brs="$HOME/.brs"        # peluncur lama
alias mcs="$HOME/.brs"
```

Lalu `source ~/.bashrc` atau buka terminal baru.

---

## Perintah lengkap (CLI)

Format umum: `brs <perintah> [DIR] [opsi...]`. `DIR` boleh ditulis langsung
atau pakai `--dir DIR`. Jika diabaikan, dipakai urutan: `BRS_DIR` → `~/mcserver`
→ direktori aktif.

| Perintah | Alias | Fungsi |
|---|---|---|
| `all [DIR]` | `panel`, `gui` | **Satu perintah**: buka TUI + Web UI sekaligus |
| `go [DIR]` / `start [DIR]` / `run [DIR]` | `r`, `s` | Jalankan server + monitoring (TCP 19132 + UDP 19140) |
| `c [DIR]` / `core [DIR]` | `c` | Server langsung, tanpa TUI |
| `t [DIR]` / `tui [DIR]` | `t` | TUI penuh layar saja |
| `w [DIR]` / `web [DIR]` | `w` | Web UI saja |
| `stop [DIR]` | — | Matikan server pada folder itu (tanpa `pkill`) |
| `ip` | `net` | Cek IP LAN + IP publik (STUN/HTTP) + status NAT |
| `init [DIR]` | — | Buat/siapkan folder server + world baru |
| `harden [DIR]` | — | Set hardcore (IsHardcore=1, difficulty=hard, gamemode=survival) |
| `worlds [DIR]` | — | Daftar world + status (READY/EMPTY/hardcore) |
| `export [DIR] --world NAME [--out FILE]` | — | Ekspor world ke `.mcworld` |
| `backup [DIR] [--world NAME]` | — | Backup world |
| `import [DIR] --file FILE [--world NAME]` | — | Impor `.mcworld` |
| `players [DIR] (list\|add\|remove)` | — | Kelola pemain |
| `doctor [DIR]` | — | Cek kesehatan server/world |
| `setup [DIR]` | — | Setup awal folder server |
| `help` | `-h`, `--help` | Tampilkan bantuan |

Contoh:

```sh
brs c                                          # server langsung, ~/mcserver, port dari server.properties
brs go ~/mcserver --port 20000 --udp-port 20100 # ganti port TCP/UDP
brs c --ip 140.213.150.165                     # umumkan IP publik ke klien
brs stop                                       # matikan server ~/mcserver
brs ip                                         # lihat IP LAN + publik + status NAT
```

## IP dan Port (detail)

Berikut port yang digunakan dan cara mengatur:

| Port | Protokol | Fungsi | Cara atur |
|---|---|---|---|
| **19132** | TCP | Sinyal NetherNet + HTTP `GET /v1/join` | `--port N` atau `server-port=N` di `server.properties` |
| **19140** | UDP | Data game (ICE/WebRTC) | `--udp-port N` |
| **19131** | HTTP | Web UI / panel | `--port N` pada `brs w`, `--web-port N` pada `brs all` |
| **19133** | TCP | Console internal (`127.0.0.1` saja) | Otomatis = TCP server + 1, tidak perlu diatur |

Contoh edit `~/mcserver/server.properties`:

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

### Bind address (IP yang dipakai server)

* `--host 0.0.0.0` (default) → mencakup semua antarmuka jaringan.
* `--host 127.0.0.1` → hanya bisa diakses dari HP itu sendiri.

### IP yang diumumkan ke klien (yang tertulis dalam SDP/join)

Urutan prioritas: **`--ip`** → env **`BRS_IP`** → deteksi IP LAN otomatis.

```sh
brs c --ip 192.168.1.2          # IP LAN (pemain di WiFi yang sama)
brs c --ip 140.213.150.165      # IP publik (setelah port forward)
BRS_IP=namamu.ddns.net brs c    # hostname DDNS, di-resolve tiap ada join
```

### Joining dari luar / Internet

Jika ingin pemain dari luar rumah bisa join:

1. Jalankan `brs ip` → catat IP publik dan status (NAT / CGNAT).
2. Di router: **port forward TCP 19132** dan **UDP 19140** ke IP LAN HP.
3. Jalankan `brs c --ip <IP-publik>` atau `--ip <namamu.ddns.net>`.

Catatan: jika hasil `brs ip` bilang **CGNAT**, port forward tidak akan bekerja
karena IP dibagikan oleh operator. Solusinya: jalankan server di VPS/PC ber-IP
publik, atau pakai tunnel/relay pihak ketiga.

## TUI (Tampilan Penuh Layar)

Paling sering dipakai. Jalankan `~/.brs` atau `brs t`.

Tampilan berisi kotak:
* **HEADER** — nama, versi, protokol, pemain online, uptime
* **MENU** — daftar pilihan
* **SERVER** — Status, PID, Core, TCP, UDP, Dir, Web UI
* **NETWORK** — LAN, Public (IP publik dari STUN/HTTP), catatan CGNAT
* **PEMAIN** — daftar pemain online (live)
* **WORLDS** — daftar world + status
* **DDNS** — layanan, aktif, nama, status update terakhir
* **LOG** — log server (bisa digulung)
* **PESAN** — pesan terakhir dari server/perintah

### Tombol TUI

| Tombol | Fungsi |
|---|---|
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

Contoh alur:

1. `~/.brs` → TUI terbuka.
2. Tekan `1` → server mulai jalan (Status RUNNING).
3. Tekan `2` → Web UI nyala di `http://192.168.1.2:19131`.
4. Tekan `o` → pilih world → `s` → jadikan world aktif.
5. Tekan `q` → keluar, server tetap jalan di latar.

## Web UI

Akses di browser: `http://<IP-LAN>:19131` (mis. `http://192.168.1.2:19131`).
Alamat ini juga muncul di TUI ketika Web UI nyala.

Halaman berisi:

| Bagian | Isi |
|---|---|
| **Versi Minecraft didukung** | 2225/2259, 1.26.60–1.26.71.1 |
| **SERVER** | Status, PID, TCP, UDP, Dir, Web UI |
| **Actions** | Start / Stop / Restart server |
| **Create World** | Buat world baru + nama |
| **Console** | Kirim `list`, `say <pesan>`, `kick <nama>` |
| **Worlds** | Daftar world, klik nama untuk membuka |
| **World detail** | Status, path, info level.dat (seed/mode/hardcore) |
| **Aksi world** | Harden, Export `.mcworld`, Backup, Jadikan world aktif, Kembali |
| **DDNS** | Form DuckDNS / No-IP / URL sendiri, tombol Simpan & Uji sekarang |
| **Log** | Log server langsung |

World aktif ditulis ke `server.properties` (`level-name=<folder>`), jadi pilihan
tetap berlaku saat server dijalankan ulang.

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

Console juga tersedia via TCP lokal `127.0.0.1:19133` (dipakai internal TUI/Web UI).

## DDNS (Domain Name Dinamis)

Karena IP publik HP sering berubah, DDNS memberi nama domain tetap yang selalu
mengarah ke IP terbaru.

### Langkah setup

1. Buat akun di penyedia DDNS (contoh: **DuckDNS** `namamu.duckdns.org` atau
   **No-IP** `namamu.ddns.net`). Catat domain + token/password.
2. Di TUI tekan `b`, atau di Web UI buka kartu **DDNS**.
3. Isi layanan, domain, token/password, interval (detik, minimum 60), aktifkan.
4. Tekan **Uji sekarang** — harus mencetak respons `200 ...` dari layanan DDNS.
5. Simpan. Otomatis diperbarui tiap interval (default 600 detik = 10 menit).

Contoh perintah langsung:

```sh
# DuckDNS
brs ip --update "https://www.duckdns.org/update?domains=namamu&token=TOKEN&myip={IP}"
# No-IP
brs ip --update "http://USER:PASS@dynupdate.no-ip.com/nic/update?hostname=namamu.ddns.net&myip={IP}"
```

Konfigurasi tersimpan di `~/mcserver/ddns.conf`; status terakhir di
`~/mcserver/ddns.status`. Peringatan: jangan membagikan file ini karena berisi
token/password.

Layanan yang **hanya** menerima HTTPS (contoh DuckDNS) dipakai melalui `curl`
(tersedia di Termux) karena program ini tidak punya klien TLS sendiri.

## World & level-name

World aktif ditentukan oleh `level-name` di `server.properties` (default:
`world`). Folder world ada di `~/mcserver/worlds/<level-name>/`.

Cara ganti world aktif:

* Web UI → Daftar World → klik nama → **Jadikan world aktif**.
* TUI → `o` → pilih world → tekan `s`.
* Edit langsung `~/mcserver/server.properties` → `level-name=nama-world`.

Untuk membuat world baru, gunakan menu **3** di TUI atau perintah `init`.

## Logging

Setiap peristiwa penting (login, chat, console, DDNS) dicatat:

* Layar (stdout) — terlihat saat menjalankan `brs c` langsung.
* Berkas: `~/mcserver/logs/server-YYYYMMDD.log` (satu berkas per hari UTC).

Contoh isi:

```text
[2026-12-19 07:51:08] [chat] [Server] halo server
[2026-12-19 07:51:09] [core] console: server dihentikan
```

## Batasan yang jujur (jujur!)

* **Belum diuji join dengan MCPE asli sampai masuk dunia penuh** — protokol
  login sudah terverifikasi melalui alat uji (probe) sendiri, tetapi belum
  dicoba langsung dari aplikasi Minecraft Bedrock di HP.
* **ItemRegistry masih minimal** (kosong). Terrain saat ini chunk datar
  sederhana (udara + lantai batu).
* **WebRTC relay/TURN belum ada**. Koneksi dari internet sangat bergantung
  pada NAT/port forward yang benar. Jika operator pakai CGNAT, join dari luar
  tidak akan bekerja tanpa VPS/relay.
* **Tidak ada dependensi pihak ketiga** — semua protokol dikembangkan sendiri
  dari analisa statis APK dan skema protokol publik, bukan dicopy dari BDS
  atau Basalt.

## Struktur repository

```
AN-UI/                 <- direktori proyek
├── README.md          <- panduan ini (penggunaan, IP/port, DDNS, TUI, Web UI)
├── dokumentasi.md     <- indeks dua dokumentasi di bawah
├── dokumentasi-server.md   <- pembuatan server + protokol (BAGIAN VI–XXXI.23)
├── dokumentasi-ui-mc.md    <- analisis UI/UX Minecraft Bedrock (BAGIAN I–V)
├── brserver/                 <- kode server (satu file)
│   ├── Cargo.toml            <- [dependencies] kosong
│   └── src/main.rs           -> seluruh kode (~8.600 baris)
├── .brs / .mcserver          <- launcher singkat
└── mcserver/                 <- folder server contoh (world, properties, keys, logs)
```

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

Dibangun sepenuhnya sendiri, nol pustaka pihak ketiga. Selamat mencoba! 🎮