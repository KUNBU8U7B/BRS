# BRS — Bedrock server helper (buatan sendiri)

Server Minecraft Bedrock yang ditulis ulang dalam **Rust std-only, tanpa crate
pihak ketiga**. Ringan untuk HP/Termux. Berisi: signaling NetherNet, DTLS 1.2,
SCTP + data channel, login & paket Bedrock, TUI penuh layar, Web UI, console
server, logging, dan DDNS.

## Versi Minecraft yang didukung

**Minecraft Bedrock 1.26.60 – 1.26.71.1** — protocol **2225** (1.26.60/1.26.66)
dan **2259** (1.26.70/1.26.70.3/1.26.71.1). Core mendeteksi protocol dari
`RequestNetworkSettings` klien dan menyesuaikan `NetworkSettings` serta runtime
ID blok (`air`/`stone`) otomatis.

---

## 1. Pasang & jalankan (paling singkat)

```sh
cd ~/AN-UI/brserver
cargo build --release
~/.brs                    # SATU perintah: TUI + Web UI langsung terbuka
```

Folder server otomatis: **`~/mcserver`** (berisi `worlds/world/level.dat`,
`server.properties`, `keys/`, `logs/`). Tidak perlu `--dir`.

Kalau terminal belum punya alias, tambahkan ke `~/.bashrc`:

```sh
export BRS="$HOME/AN-UI/brserver/target/release/brs"
alias brs="$BRS"
alias .brs="$HOME/.brs"
alias mcs="$HOME/.brs"
```

Lalu buka tab baru atau `source ~/.bashrc`.

## 2. Perintah singkat

| Perintah | Fungsi |
|---|---|
| `~/.brs` / `brs all` | **TUI + Web UI** sekaligus (paling sering dipakai) |
| `brs c [DIR]` | server langsung, tanpa TUI (TCP 19132 + UDP 19140) |
| `brs go [DIR]` | jalankan + monitoring |
| `brs t [DIR]` | TUI saja |
| `brs w [DIR]` | Web UI saja |
| `brs stop [DIR]` | matikan server (tanpa `pkill`) |
| `brs ip` | cek IP LAN, IP publik (STUN/HTTP), status NAT |
| `brs worlds` | lihat daftar world |
| `brs help` | semua perintah |

Contoh:

```sh
brs c                                  # pakai ~/mcserver & port dari server.properties
brs c --port 20000 --udp-port 20100    # ganti port
brs c --ip 140.213.150.165            # umumkan IP publik ke klien
brs stop                               # matikan lagi
```

## 3. Cara isi IP dan port

### 3.1 IP (yang diumumkan ke klien)

Urutan: `--ip` → env `BRS_IP` → deteksi IP LAN otomatis.

```sh
brs c --ip 192.168.1.2                 # IP WiFi (pemain di WiFi yang sama)
brs c --ip 140.213.150.165             # IP publik (setelah port forward)
BRS_IP=namamu.ddns.net brs c            # hostname DDNS: di-resolve tiap ada join
```

`--ip` juga boleh **nama domain** — server menerjemahkannya ke IP terbaru setiap
kali ada klien yang mau join.

### 3.2 Port

| Port | Fungsi | Cara set |
|---|---|---|
| **19132** | TCP: signaling NetherNet + `GET /v1/join` | `--port N` atau `server-port=N` di `server.properties` |
| **19140** | UDP: data game (ICE/WebRTC) | `--udp-port N` |
| **19131** | Web UI / panel | `--port N` pada `brs w`, `--web-port N` pada `brs all` |
| **19133** | console internal (`127.0.0.1` saja) | otomatis = TCP+1 |

Bind antarmuka: `--host 0.0.0.0` (bawaan, semua IP) atau `--host 127.0.0.1`
(hanya lokal).

Contoh edit `~/mcserver/server.properties`:

```properties
server-port=19132
level-name=world
motd=Dunia brs
gamemode=survival
```

`level-name` menentukan world aktif. Bisa juga dari TUI (`o` → pilih world → `s`)
atau Web UI → Buka world → **Jadikan world aktif**.

### 3.3 Internet / IP publik

1. `brs ip` → lihat IP publik & status (NAT / CGNAT).
2. Router: **port forward TCP 19132** dan **UDP 19140** ke IP LAN HP.
3. `brs c --ip <IP-publik>` atau `--ip <nama-ddns>`.

Kalau hasil `brs ip` bilang **CGNAT**, port forward tidak akan bekerja — pakai
VPS ber-IP publik atau relay/tunnel. Untuk HP sendiri & perangkat satu WiFi,
tidak perlu langkah ini.

## 4. TUI (paling lengkap)

Buka dengan `~/.brs`. Tombol:

| Tombol | Fungsi |
|---|---|
| `1`–`9` | menu 1–9 |
| `0` | menu 10: health + IP |
| `a` | menu 11: kirim perintah console |
| `b` | menu 12: set/update DDNS |
| `o` | **buka daftar world** (lihat seed/mode, harden, export, backup, aktifkan) |
| `?` | overlay bantuan |
| `f` | nyala/mati ikuti log |
| `w` / `s` / `r` | Web UI / server / restart |
| `↑↓ jk Tab Home End` | pindah pilihan |
| `Enter` / `Space` | jalankan |
| **klik/tap** baris menu | jalankan menu itu (layar sentuh jalan) |
| **roda mouse** / `PgUp PgDn` | gulung LOG |
| `q` / `Ctrl-C` | keluar bersih (Web UI + server ikut mati) |

Panel: MENU, SERVER (status/PID/uptime/online), NETWORK (LAN+publik), PEMAIN
(live), WORLDS, DDNS, LOG, PESAN. Baris kepala menampilkan versi Minecraft
yang didukung.

## 5. Web UI

Buka di browser: `http://<IP-LAN>:19131` (mis. `http://192.168.1.2:19131`).
Kalau `brs go`/`~/.brs` jalan, alamatnya juga tampil di TUI.

Yang bisa dilakukan:
- **Start / Stop / Restart server**
- **Kartu Versi Minecraft didukung** (2225/2259)
- **Console** kirim `list`, `say`, `kick`, `help`
- **Daftar world** → klik nama / **Buka** → detail + Harden, Export
  `.mcworld`, Backup, **Jadikan world aktif**
- **Buat world** + harden
- **Form DDNS** + tombol Uji sekarang + status
- Lihat log server langsung

## 6. DDNS (biar nama domain tetap walau IP berubah)

Cara tercepat: di TUI tekan **`b`**, atau di Web UI isi kartu **DDNS**.

- DuckDNS: isi `domain` (tanpa `.duckdns.org`) + `token`, aktifkan.
- No-IP: isi `host`, `user`, `pass`, aktifkan.
- URL sendiri: pakai penanda `{IP}`.

Simpanannya ada di `~/mcserver/ddns.conf`; status di `ddns.status`. Core
membaca ulang konfigurasi tiap 2 detik, jadi langsung berlaku tanpa restart.
Untuk layanan HTTPS (DuckDNS) dipakai `curl` (tersedia di Termux).

Manual/CLI:

```sh
brs ip --update "http://USER:PASS@dynupdate.no-ip.com/nic/update?hostname=namamu.ddns.net&myip={IP}"
brs c --ip namamu.ddns.net
```

⚠️ `ddns.conf` berisi token/password — jangan dibagikan.

## 7. Console server

Saat server jalan (lewat TUI menu `a`, Web UI, atau pipe stdin):

```
help              daftar perintah
list              pemain online
say <pesan>       broadcast chat
kick <nama>       keluarkan pemain
stop              matikan server
```

Console juga tersedia via TCP lokal `127.0.0.1:19133` (dipakai TUI/Web UI).

## 8. Build & tes

```sh
cd ~/AN-UI/brserver
cargo build --release
cargo test --release        # 9/9 lulus
```

Dependensi luar: **nol**. Satu file sumber: `brserver/src/main.rs`.

## 9. Dokumentasi lengkap

| File | Isi |
|---|---|
| `dokumentasi.md` | indeks |
| `dokumentasi-server.md` | kode, protokol, TUI/Web/DDNS, IP/port, BAGIAN XXXI.1–XXXI.23 |
| `dokumentasi-ui-mc.md` | analisis UI/UX Minecraft (terpisah) |

## 10. Batasan jujur

Belum diuji join dengan MCPE asli sampai masuk dunia; `ItemRegistry` masih
minimal dan terrain berupa chunk datar sederhana. WebRTC relay/TURN belum ada,
jadi koneksi dari internet sangat bergantung pada NAT/port forward yang benar.
EOF
cd /data/data/com.termux/files/home/AN-UI && git add README.md && git commit -m "Document usage, IP/ports, DDNS, TUI and Web UI" && git log --oneline -3