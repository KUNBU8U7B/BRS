# DOKUMENTASI — Bedrock di Android (UI/UX + Server)

Proyek ini punya dua garis kerja yang dokumentasinya **dipisah**:

| File | Isi | Bagian |
|---|---|---|
| [`dokumentasi-ui-mc.md`](dokumentasi-ui-mc.md) | Analisis UI/UX Minecraft Bedrock: Ore UI, JSON UI, native bridge, resource pack, Export World, celah modifikasi | I–V |
| [`dokumentasi-server.md`](dokumentasi-server.md) | Pembuatan server buatan sendiri `brs` (Rust, nol dependensi): NetherNet, DTLS/SCTP, login paket 2225/2259, TUI/Web, console, log | VI–XXXI |

**Mulai dari mana?**

- Ingin tahu UI/kompat klien MCPE (tombol, route, resource pack, export) → `dokumentasi-ui-mc.md`
- Ingin menjalankan/mengembangkan server → `dokumentasi-server.md`

Catatan: kode/proyek lain di folder ini (`brserver/`, `mc2/`, `mcserver`) adalah
bagian dari jalur server.
