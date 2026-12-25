use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::BufRead;
use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::net::ToSocketAddrs;
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::ChildStdin;
use std::process::Command;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::thread;
use std::time::Duration;

// ===================== main (CLI) =====================
// ------------------------------ NBT core ------------------------------

// Bedrock level.dat = 8 byte header + uncompressed little-endian NBT.
// Header: int32 storageVersion, int32 nbtPayloadLength.
#[derive(Clone)]
struct Tag {
    kind: u8,
    name: String,
    int: i32,
    long: i64,
    byte: i8,
    real: f64,
    string: String,
    byte_array: Vec<u8>,
    int_array: Vec<i32>,
    long_array: Vec<i64>,
    list_item_type: u8,
    list: Vec<Tag>,
    fields: Vec<(String, Tag)>,
}

impl Tag {
    fn new(kind: u8) -> Tag {
        Tag {
            kind,
            name: String::new(),
            int: 0,
            long: 0,
            byte: 0,
            real: 0.0,
            string: String::new(),
            byte_array: Vec::new(),
            int_array: Vec::new(),
            long_array: Vec::new(),
            list_item_type: 0,
            list: Vec::new(),
            fields: Vec::new(),
        }
    }
}

fn put_u8(out: &mut Vec<u8>, v: u8) {
    out.push(v);
}
fn put_i8(out: &mut Vec<u8>, v: i8) {
    out.push(v as u8);
}
fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_i16(out: &mut Vec<u8>, v: i16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_i64(out: &mut Vec<u8>, v: i64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_f64(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_string(out: &mut Vec<u8>, s: &str) {
    put_u16(out, s.len() as u16);
    out.extend_from_slice(s.as_bytes());
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Reader<'a> {
        Reader { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.pos + n > self.data.len() {
            return Err("unexpected end of NBT data".to_string());
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn i8(&mut self) -> Result<i8, String> {
        Ok(self.u8()? as i8)
    }

    fn i16(&mut self) -> Result<i16, String> {
        let b = self.take(2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }

    fn i32(&mut self) -> Result<i32, String> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i64(&mut self) -> Result<i64, String> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(i64::from_le_bytes(a))
    }

    fn f64(&mut self) -> Result<f64, String> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(f64::from_le_bytes(a))
    }

    fn string(&mut self) -> Result<String, String> {
        let len = self.i16()? as usize;
        let b = self.take(len)?;
        String::from_utf8(b.to_vec()).map_err(|_| "invalid UTF-8 NBT string".to_string())
    }

    fn value(&mut self, kind: u8) -> Result<Tag, String> {
        let mut t = Tag::new(kind);
        match kind {
            1 => {
                t.byte = self.i8()?;
            }
            2 => {
                t.int = self.i16()? as i32;
            }
            3 => {
                t.int = self.i32()?;
            }
            4 => {
                t.long = self.i64()?;
            }
            5 => {
                t.real = self.f64()?;
            }
            6 => {
                t.real = self.f64()?;
            }
            7 => {
                let len = self.i32()? as usize;
                t.byte_array = self.take(len)?.to_vec();
            }
            8 => {
                t.string = self.string()?;
            }
            9 => {
                t.list_item_type = self.u8()?;
                let count = self.i32()?;
                for _ in 0..count {
                    if t.list_item_type != 0 {
                        t.list.push(self.value(t.list_item_type)?);
                    }
                }
            }
            10 => loop {
                let mut f = self.named()?;
                if f.kind == 0 {
                    break;
                }
                let name = std::mem::take(&mut f.name);
                t.fields.push((name, f));
            },
            11 => {
                let count = self.i32()?;
                for _ in 0..count {
                    t.int_array.push(self.i32()?);
                }
            }
            12 => {
                let count = self.i32()?;
                for _ in 0..count {
                    t.long_array.push(self.i64()?);
                }
            }
            _ => {}
        }
        Ok(t)
    }

    fn named(&mut self) -> Result<Tag, String> {
        let kind = self.u8()?;
        if kind == 0 {
            return Ok(Tag::new(0));
        }
        let name = self.string()?;
        let mut t = self.value(kind)?;
        t.name = name;
        Ok(t)
    }
}

fn write_value(out: &mut Vec<u8>, tag: &Tag) {
    match tag.kind {
        1 => put_i8(out, tag.byte),
        2 => put_i16(out, tag.int as i16),
        3 => put_i32(out, tag.int),
        4 => put_i64(out, tag.long),
        5 => put_f64(out, tag.real),
        6 => put_f64(out, tag.real),
        7 => {
            put_i32(out, tag.byte_array.len() as i32);
            for b in &tag.byte_array {
                put_i8(out, *b as i8);
            }
        }
        8 => put_string(out, &tag.string),
        9 => {
            put_u8(out, tag.list_item_type);
            put_i32(out, tag.list.len() as i32);
            for item in &tag.list {
                write_value(out, item);
            }
        }
        10 => {
            for (name, field) in &tag.fields {
                put_u8(out, field.kind);
                put_string(out, name);
                write_value(out, field);
            }
            put_u8(out, 0);
        }
        11 => {
            put_i32(out, tag.int_array.len() as i32);
            for v in &tag.int_array {
                put_i32(out, *v);
            }
        }
        12 => {
            put_i32(out, tag.long_array.len() as i32);
            for v in &tag.long_array {
                put_i64(out, *v);
            }
        }
        _ => {}
    }
}

fn write_named(out: &mut Vec<u8>, name: &str, tag: &Tag) {
    put_u8(out, tag.kind);
    put_string(out, name);
    write_value(out, tag);
}

// ------------------------------ file IO --------------------------------

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{}: {}", path.display(), e))
}

fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut f =
        fs::File::create(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    f.write_all(data)
        .map_err(|e| format!("{}: {}", path.display(), e))
}

// ------------------------------ level.dat ------------------------------

fn parse_level_dat(path: &Path) -> Result<(i32, Tag), String> {
    let data = read_file(path)?;
    if data.len() < 8 {
        return Err(format!("{}: too small", path.display()));
    }
    let storage = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    let header_len =
        i32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let rest = &data[8..];
    let nbt_len = if header_len == 0 || header_len > rest.len() {
        rest.len()
    } else {
        header_len
    };
    let mut rd = Reader::new(&rest[..nbt_len]);
    let root = rd.named()?;
    if root.kind != 10 {
        return Err(format!("{}: root is not a compound", path.display()));
    }
    Ok((storage, root))
}

fn write_level_dat(path: &Path, storage: i32, root: &Tag) -> Result<(), String> {
    let mut nbt = Vec::new();
    write_named(&mut nbt, &root.name, root);
    let mut out = Vec::new();
    put_i32(&mut out, storage);
    put_i32(&mut out, nbt.len() as i32);
    out.extend_from_slice(&nbt);
    write_file(path, &out)
}

fn find_field<'a>(root: &'a mut Tag, key: &str) -> Option<&'a mut Tag> {
    root.fields
        .iter_mut()
        .find(|f| f.0 == key)
        .map(|f| &mut f.1)
}

fn set_byte(root: &mut Tag, key: &str, v: i8) {
    if let Some(f) = find_field(root, key) {
        f.kind = 1;
        f.byte = v;
    } else {
        let mut t = Tag::new(1);
        t.byte = v;
        root.fields.push((key.to_string(), t));
    }
}

fn set_int(root: &mut Tag, key: &str, v: i32) {
    if let Some(f) = find_field(root, key) {
        f.kind = 3;
        f.int = v;
    } else {
        let mut t = Tag::new(3);
        t.int = v;
        root.fields.push((key.to_string(), t));
    }
}

fn harden_level_dat(path: &Path) -> Result<bool, String> {
    let lvl = path.join("level.dat");
    let (storage, mut root) = parse_level_dat(&lvl)?;
    let already = match find_field(&mut root, "IsHardcore") {
        Some(f) => f.kind == 1 && f.byte == 1,
        None => false,
    };
    if already {
        return Ok(false);
    }
    set_int(&mut root, "Difficulty", 3);
    set_int(&mut root, "GameType", 0);
    set_byte(&mut root, "IsHardcore", 1);
    set_byte(&mut root, "PlayerHasDied", 0);
    if find_field(&mut root, "commandsEnabled").is_some() {
        set_byte(&mut root, "commandsEnabled", 0);
    }
    write_level_dat(&lvl, storage, &root)?;
    Ok(true)
}

// ------------------------------ CLI helpers -----------------------------

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1).cloned())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn get_string(args: &[String], flag: &str, fallback: &str) -> String {
    arg_value(args, flag).unwrap_or_else(|| fallback.to_string())
}

fn get_int(args: &[String], flag: &str, fallback: i32) -> i32 {
    match arg_value(args, flag) {
        Some(v) => v.parse::<i32>().unwrap_or(fallback),
        None => fallback,
    }
}

fn get_bool(args: &[String], flag: &str, fallback: bool) -> bool {
    match arg_value(args, flag) {
        Some(v) => {
            let s = v.to_lowercase();
            s == "1" || s == "true" || s == "yes" || s == "on"
        }
        None => fallback,
    }
}

// Perintah dibuat pendek: DIR boleh posisi (brs start ~/mcserver), --dir,
// BRS_DIR, atau deteksi otomatis (~/mcserver lalu direktori aktif).
const VALUE_FLAGS: [&str; 18] = [
    "--dir", "--port", "--udp-port", "--host", "--name", "--max-players",
    "--view-distance", "--tick-distance", "--threads", "--gamemode",
    "--difficulty", "--seed", "--core", "--world", "--out", "--file",
    "--xuid", "--transport",
];

fn default_dir() -> String {
    if let Some(home) = env::var_os("HOME") {
        // satu folder server saja: ~/mcserver
        let m = PathBuf::from(&home).join("mcserver");
        if m.is_dir() {
            return m.to_string_lossy().to_string();
        }
    }
    ".".to_string()
}

fn dir_arg(args: &[String], fallback: Option<String>) -> String {
    // --dir=DIR langsung
    for a in args {
        if let Some(v) = a.strip_prefix("--dir=") {
            return v.to_string();
        }
    }
    // argumen pertama yang bukan flag/nilai flag DAN mirip path = DIR
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if VALUE_FLAGS.contains(&a.as_str()) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        let looks_path = a.starts_with('/')
            || a.starts_with("./")
            || a.starts_with("../")
            || a.starts_with("~/")
            || PathBuf::from(a).is_dir();
        if looks_path {
            return a.clone();
        }
        i += 1;
    }
    // --dir DIR
    if let Some(d) = arg_value(args, "--dir") {
        return d;
    }
    // env
    if let Ok(d) = env::var("BRS_DIR") {
        if !d.is_empty() {
            return d;
        }
    }
    fallback.unwrap_or_else(default_dir)
}

// ---------- IP & NAT: probe publik lewat STUN (buatan sendiri) ----------
const STUN_SERVERS: [(&str, &str); 3] = [
    ("stun.l.google.com", "19302"),
    ("stun1.l.google.com", "19302"),
    ("stun.cloudflare.com", "3478"),
];

fn stun_binding_request_plain() -> Vec<u8> {
    let mut m = vec![0u8, 0x01]; // Binding Request
    m.extend_from_slice(&0u16.to_be_bytes()); // panjang pesan
    m.extend_from_slice(&STUN_COOKIE.to_be_bytes());
    // transaction id 12 byte dari sumber lokal
    let seed = [now_secs(), std::process::id() as u64, 0x2545_f491_4f6c_dd1d];
    let mut raw = vec![];
    for i in 0..3 {
        raw.extend_from_slice(&seed[i].to_le_bytes());
    }
    let h = sha256(&raw);
    let mut tid = [0u8; 12];
    tid.copy_from_slice(&h[..12]);
    m.extend_from_slice(&tid);
    m
}

// XOR-MAPPED-ADDRESS (0x0020) -> (ip string, port)
fn stun_xor_mapped(m: &StunMsg) -> Option<(String, u16)> {
    for (t, v) in &m.attrs {
        if *t == ATTR_XOR_MAPPED && v.len() >= 8 {
            if v[1] != 0x01 {
                return None; // hanya IPv4
            }
            let magic = ((STUN_COOKIE >> 16) & 0xffff) as u16;
            let port = u16::from_be_bytes([v[2], v[3]]) ^ magic;
            let ck = STUN_COOKIE.to_be_bytes();
            let ip = [v[4] ^ ck[0], v[5] ^ ck[1], v[6] ^ ck[2], v[7] ^ ck[3]];
            return Some((ip.iter().map(|b| b.to_string()).collect::<Vec<_>>().join("."), port));
        }
    }
    None
}

fn ip_private(ip: &str) -> bool {
    let o: Vec<u8> = match ip
        .split('.')
        .map(|p| p.parse::<u8>())
        .collect::<Result<Vec<u8>, _>>()
    {
        Ok(v) if v.len() == 4 => v,
        _ => return false,
    };
    o[0] == 10
        || o[0] == 127
        || (o[0] == 172 && (16..=31).contains(&o[1]))
        || (o[0] == 192 && o[1] == 168)
        || (o[0] == 100 && (64..=127).contains(&o[1]))
        || (o[0] == 169 && o[1] == 254)
}

// kirim binding request ke server STUN, balas (ip, port) yang dilihat internet
pub fn stun_reflexive(timeout_box: std::time::Duration) -> Option<(String, u16)> {
    for (host, port) in STUN_SERVERS {
        let srv = format!("{}:{}", host, port);
        // resolve lewat UDP DNS standar tidak tersedia di std -> pakai socket dengan resolve siswa? gunakan resolv_sock via TcpStream? 
        // Solusi tanpa crate: kirim ke alerah lewat lookup std::net::ToSocketAddrs
        let addrs: Vec<std::net::SocketAddr> = match srv.as_str().to_socket_addrs() {
            Ok(a) => a.collect(),
            Err(_) => continue,
        };
        let addr = match addrs.into_iter().next() {
            Some(a) => a,
            None => continue,
        };
        let sock = match std::net::UdpSocket::bind("0.0.0.0:0") {
            Ok(s) => s,
            Err(_) => continue,
        };
        let _ = sock.set_read_timeout(Some(timeout_box));
        let req = stun_binding_request_plain();
        if sock.send_to(&req, addr).is_err() {
            continue;
        }
        let mut buf = [0u8; 1500];
        match sock.recv_from(&mut buf) {
            Ok((n, _)) => {
                if let Some(m) = stun_parse(&buf[..n]) {
                    if let Some(x) = stun_xor_mapped(&m) {
                        return Some(x);
                    }
                }
            }
            Err(_) => continue,
        }
    }
    None
}

// Cadangan kalau STUN (UDP) diblokir: tanya HTTP ke layanan echo IP.
fn http_public_ip(timeout: std::time::Duration) -> Option<String> {
    let srv = "api.ipify.org:80";
    let addr = srv.to_socket_addrs().ok()?.next()?;
    let mut s = std::net::TcpStream::connect_timeout(&addr, timeout).ok()?;
    s.set_read_timeout(Some(timeout)).ok();
    let req = "GET / HTTP/1.0\r\nHost: api.ipify.org\r\nConnection: close\r\n\r\n";
    s.write_all(req.as_bytes()).ok()?;
    let _ = s.flush();
    let mut buf = String::new();
    s.read_to_string(&mut buf).ok()?;
    let body = buf.split("\r\n\r\n").nth(1).unwrap_or("").trim();
    if body.len() >= 7 && body.len() <= 45 && body.split('.').count() == 4 {
        return Some(body.to_string());
    }
    None
}

// HTTP GET sederhana (tanpa TLS) untuk pembaruan DDNS gaya klasik.
// URL boleh memuat penanda {IP} dan {LAN} yang akan diganti.
fn http_get_simple(url: &str, timeout: std::time::Duration) -> Option<String> {
    let rest = url
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("")
        .to_string();
    let dbg = std::env::var("BRS_DDNS_DEBUG").is_ok();
    if dbg {
        eprintln!("[ddns] url={} rest={}", url, rest);
    }
    if rest.is_empty() {
        return None;
    }
    let host = rest.rsplit('@').next().unwrap_or("").to_string();
    let addr = match host.to_socket_addrs() {
        Ok(a) => a,
        Err(_) => {
            if dbg {
                eprintln!("[ddns] resolve gagal: {}", host);
            }
            return None;
        }
    };
    if dbg {
        eprintln!("[ddns] host={} addr={:?}", host, addr);
    }
    let ip_port = match addr.into_iter().next() {
        Some(a) => a.to_string(),
        None => return None,
    };
    let target = url.replacen(rest.as_str(), ip_port.as_str(), 1);
    let path = match target.splitn(4, '/').nth(3) {
        Some(p) => format!("/{}", p),
        None => "/".to_string(),
    };
    let addr_parsed: std::net::SocketAddr = match ip_port.parse() {
        Ok(a) => a,
        Err(_) => {
            if dbg {
                eprintln!("[ddns] parse alamat gagal: {}", ip_port);
            }
            return None;
        }
    };
    let sock = match std::net::TcpStream::connect_timeout(&addr_parsed, timeout) {
        Ok(s) => s,
        Err(e) => {
            if dbg {
                eprintln!("[ddns] connect gagal: {}", e);
            }
            return None;
        }
    };
    let mut sock = sock;
    sock.set_read_timeout(Some(timeout)).ok();
    let req = format!("GET {} HTTP/1.0\r\nHost: {}\r\nConnection: close\r\n\r\n", path, host);
    if sock.write_all(req.as_bytes()).is_err() {
        return None;
    }
    let _ = sock.flush();
    let mut buf = String::new();
    if sock.read_to_string(&mut buf).is_err() {
        return None;
    }
    let code = buf
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("")
        .to_string();
    let body = buf.split("\r\n\r\n").nth(1).unwrap_or("").trim().to_string();
    Some(format!("{} {}", code, body))
}

// `brs ip` — tampilkan IP LAN + IP publik (STUN) + penjelasan singkat
fn cmd_ip(args: &[String]) -> Result<bool, String> {
    let udp_port = get_int(args, "--udp-port", 19140) as u16;
    let tcp_port = get_int(args, "--port", 19132) as u16;
    let lan = find_lan_ip();
    let upd = get_string(args, "--update", "");

    // tentukan IP publik dulu (dipakai juga untuk --update)
    let probe = stun_reflexive(std::time::Duration::from_millis(1200));
    let http_ip = if probe.is_none() {
        http_public_ip(std::time::Duration::from_millis(2500))
    } else {
        None
    };
    let pub_ip = probe
        .as_ref()
        .map(|(ip, _)| ip.clone())
        .or(http_ip.clone());

    if !upd.is_empty() {
        match &pub_ip {
            Some(ip) => {
                let url = upd.replace("{IP}", ip).replace("{LAN}", &lan);
                println!("[ddns] memperbarui: {}", url);
                match http_get_simple(url.replace("{HOST}", "").as_str(), std::time::Duration::from_millis(4000)) {
                    Some(r) => println!("[ddns] balasan: {}", r),
                    None => println!("[ddns] gagal menghubungi layanan (perlu URL http:// biasa)"),
                }
            }
            None => println!("[ddns] IP publik tidak terdeteksi, pembaruan dibatalkan"),
        }
    }
    println!("[ip] LAN   : {}  (TCP {} / UDP {})", lan, tcp_port, udp_port);
    // STUN lebih dulu; kalau UDP terblokir pakai HTTP
    if probe.is_none() {
        if let Some(ip) = http_ip {
            println!("[ip] PUBLIK: {}  (hasil HTTP; port UDP tak terlihat)", ip);
            if ip_private(&ip) {
                println!("[ip] status: CGNAT — IP ini dipakai bersama pelanggan operator.");
                println!("[ip] artinya: pemain dari INTERNET tidak bisa langsung menyambung ke HP ini.");
            } else if ip == lan {
                println!("[ip] status: IP publik LANIHAT sendiri (tidak ada NAT).");
                println!("[ip] artinya: pastikan port TCP {} dan UDP {} dibuka di router.", tcp_port, udp_port);
            } else {
                println!("[ip] status: NAT — router punya IP {}", ip);
                println!(
                    "[ip] artinya: perlu port forward TCP {} dan UDP {} ke IP LAN {}, atau pakai relay/TURN.",
                    tcp_port, udp_port, lan
                );
            }
            return Ok(true);
        }
    }
    match probe {
        Some((ip, port)) => {
            println!("[ip] PUBLIK: {}:{}  (hasil STUN refleksi)", ip, port);
            if ip_private(&ip) {
                println!("[ip] status: CGNAT — IP ini dipakai bersama pelanggan operator.");
                println!("[ip] artinya: pemain dari INTERNET tidak bisa langsung menyambung ke HP ini.");
            } else if ip == lan {
                println!("[ip] status: IP publik LANIHAT sendiri (tidak ada NAT).");
                println!("[ip] artinya: pastikan port TCP {} dan UDP {} dibuka di router.", tcp_port, udp_port);
            } else {
                println!("[ip] status: NAT — router punya IP {}", ip);
                println!(
                    "[ip] artinya: perlu port forward TCP {} dan UDP {} ke IP LAN {}, atau pakai relay/TURN.",
                    tcp_port, udp_port, lan
                );
            }
        }
        None => {
            println!("[ip] PUBLIK: tidak bisa diuji (internet/STUN tidak tersedia)");
            println!("[ip] catatan: HP biasanya memakai IP privat + NAT operator (CGNAT).");
            println!("[ip] alternatif: jalankan server di VPS/PC dengan IP publik, lalu join lewat tautan NetherNet.");
        }
    }
    Ok(true)
}

// `brs all [DIR]` — satu perintah: buka Web UI (latar) + TUI (depan).
// Di TUI: start/stop server, buat world, harden, export, backup, dll.
// Web UI tetap bisa diakses browser di <IP-LAN>:port sambil TUI jalan.
fn cmd_all(_args: &[String]) -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = dir_arg(&[], None);
    let ip = find_lan_ip();
    let mut core = Command::new(exe)
        .arg("core")
        .arg("--dir")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("gagal menjalankan core server: {}", e))?;
    println!("[panel] Core server + TUI aktif untuk {}", dir);
    println!("[panel] Core: TCP 19132 + UDP 19140");
    println!("[panel] Web UI: http://{}:19131 (jalankan 'brs w' terpisah)", ip);
    let r = cmd_tui(&["--dir".to_string(), dir]);
    // TUI ditutup -> matikan core server juga.
    let _ = core.kill();
    let _ = core.wait();
    r
}

// `brs stop [DIR]` — matikan server buatan sendiri yang cocok dengan DIR.
// Dipindai dari /proc/<pid>/cmdline (tanpa pustaka luar), jadi tidak mematikan
// shell pemanggil dan tidak butuh `pkill`.
fn cmd_stop(args: &[String]) -> Result<bool, String> {
    let dir = dir_arg(args, None);
    let want = fs::canonicalize(PathBuf::from(&dir)).unwrap_or_else(|_| PathBuf::from(&dir));
    let mut killed = 0usize;
    let mut seen = 0usize;
    let entries = match fs::read_dir("/proc") {
        Ok(e) => e,
        Err(e) => return Err(format!("tidak bisa membaca /proc: {}", e)),
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let pid: u32 = match name.parse() {
            Ok(p) => p,
            Err(_) => continue,
        };
        if pid == std::process::id() {
            continue;
        }
        let cmdline = fs::read_to_string(format!("/proc/{}/cmdline", pid))
            .unwrap_or_default()
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        if cmdline.len() < 3 {
            continue;
        }
        let is_brs = cmdline[0].ends_with("/brs") || cmdline[0] == "brs";
        let sub = cmdline.get(1).map(|s| s.as_str()).unwrap_or("");
        // "brs core|c DIR..." atau "brs start|go|r ..." (yang memanggil core)
        if !is_brs || !["core", "c", "start", "go", "r"].contains(&sub) {
            continue;
        }
        // ambil nilai --dir, kalau tidak ada pakai argumen posisi terakhir
        let mut d = String::new();
        let mut i = 0usize;
        while i < cmdline.len() {
            if cmdline[i] == "--dir" && i + 1 < cmdline.len() {
                d = cmdline[i + 1].clone();
                break;
            }
            i += 1;
        }
        if d.is_empty() {
            for a in cmdline.iter().skip(2) {
                if !a.starts_with('-') {
                    d = a.clone();
                }
            }
        }
        let pd = PathBuf::from(&d);
        let pc = fs::canonicalize(&pd).unwrap_or(pd);
        seen += 1;
        if !d.is_empty() && pc == want {
            let _ = Command::new("kill")
                .arg("-TERM")
                .arg(pid.to_string())
                .status();
            killed += 1;
        }
    }
    if killed == 0 {
        println!(
            "[stop] tidak ada server brs untuk {} ({} server brs terlihat)",
            dir, seen
        );
    } else {
        println!("[stop] {} server dimatikan untuk {}", killed, dir);
    }
    Ok(true)
}

fn print_help() {
    println!(
        "brs - Bedrock server helper (Rust, std only, no external crates)\n\n\
CARA CEPAT (DIR boleh argumen biasa, atau otomatis: BRS_DIR -> ~/mcserver):\n\
  brs all [DIR]  (alias: panel, gui)  SATU perintah: BUKA TUI + Web UI\n\
  brs go [DIR]  /  brs r      jalankan server + monitor   (sama: brs start)\n\
  brs tui [DIR]               menu interaktif             (alias: t)\n\
  brs web [DIR]               Web UI                      (alias: w)\n\
  brs core [DIR]              server langsung, tanpa TUI  (alias: c)\n\
  brs stop [DIR]              matikan server folder itu  (tanpa pkill)\n\
  brs ip                      cek IP LAN + IP publik (STUN) & status NAT\n\
  brs                         TUI (kalau ada terminal) / server (kalau bukan terminal)\n\n\
PERINTAH LAIN:\n\
  brs init   [DIR] [--name NAME] [--gamemode survival|creative|adventure]\n\
             [--seed TEXT] [--max-players N] [--force]\n\
  brs harden [DIR] [--world NAME]\n\
  brs worlds [DIR]\n\
  brs export  [DIR] --world NAME [--out FILE] [--template]\n\
  brs backup  [DIR] [--world NAME]\n\
  brs import  [DIR] --file FILE [--world NAME]\n\
  brs players [DIR] (list|add|remove) [--name NAME] [--xuid XUID]\n\
  brs doctor  [DIR]\n\
  brs run    [DIR] [--core PATH] [--harden] [--no-monitor]\n\
  brs setup   [DIR]\n\
  brs help\n\n\
CONSOLE (setelah server jalan): stop, list, say <pesan>, kick <nama>, help\n\
PORT & IP:\n\
  - server.properties -> server-port=19132        (dipakai bila --port tidak ditulis)\n\
  - brs c --port 19132 --udp-port 19140          (TCP sinyal + UDP game/ICE)\n\
  - brs c --host 0.0.0.0 --ip 140.213.150.165    (bind semua IP; umumkan IP ini)\n\
  - brs c --ip nama.ddns.net                    (--ip boleh hostname DDNS; di-resolve tiap join)\n\
  - brs web --port 19131                          (port Web UI / panel)\n\
  - 'brs core' menjalankan signaling NetherNet + protokol login Bedrock sendiri.\n\
  - Edit level.dat hanya saat server sudah berhenti.\n\
  - Program 'bedrock_server' pihak ketiga hanya dipakai bila diminta eksplisit\n\
    (BRS_USE_BDS=1 atau --core PATH)."
    );
}

// ------------------------------ commands -------------------------------

fn sanitize_name(s: String) -> String {
    let bad = ";<>:\"|?*\n\r\t\u{0C}/\\";
    let out: String = s
        .chars()
        .filter(|c| !bad.contains(*c) && !c.is_control())
        .collect();
    let mut out = out;
    if out.chars().count() > 64 {
        out = out.chars().take(64).collect();
    }
    out
}

fn world_dirs(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let worlds = dir.join("worlds");
    let mut out = Vec::new();
    for e in fs::read_dir(&worlds)
        .map_err(|e| format!("{}: {}", worlds.display(), e))?
    {
        let p = e.map_err(|e| e.to_string())?.path();
        if p.join("level.dat").is_file() {
            out.push(p);
        }
    }
    out.sort();
    Ok(out)
}

fn cmd_init(args: &[String]) -> Result<bool, String> {
    let dir = get_string(args, "--dir", ".");
    let mut name = sanitize_name(get_string(args, "--name", "Bedrock level"));
    if name.is_empty() {
        name = "Bedrock level".to_string();
    }
    let core = get_string(args, "--core", "bedrock_server");
    let port = get_int(args, "--port", 19132);
    let max_players = get_int(args, "--max-players", 2);
    let view = get_int(args, "--view-distance", 5);
    let tick = get_int(args, "--tick-distance", 4);
    let threads = get_int(args, "--threads", 2);
    let mode = get_string(args, "--gamemode", "survival");
    let diff = get_string(args, "--difficulty", "hard");
    let seed = get_string(args, "--seed", "");
    let online = get_bool(args, "--online-mode", true);
    let force = has_flag(args, "--force");

    let dir_path = PathBuf::from(&dir);
    fs::create_dir_all(&dir_path)
        .map_err(|e| format!("{}: {}", dir_path.display(), e))?;

    let prop = dir_path.join("server.properties");
    if !force && prop.exists() {
        return Err("server.properties exists; use --force to overwrite".to_string());
    }

    let mut text = String::new();
    text.push_str(&format!("server-name={}\n", name));
    text.push_str(&format!("gamemode={}\n", mode));
    text.push_str("force-gamemode=false\n");
    text.push_str(&format!("difficulty={}\n", diff));
    text.push_str("allow-cheats=false\n");
    text.push_str(&format!("max-players={}\n", max_players));
    text.push_str(&format!(
        "online-mode={}\n",
        if online { "true" } else { "false" }
    ));
    text.push_str("allow-list=false\n");
    text.push_str(&format!("server-port={}\n", port));
    text.push_str("server-udp-ports=\n");
    text.push_str("enable-lan-visibility=true\n");
    text.push_str(&format!("view-distance={}\n", view));
    text.push_str(&format!("tick-distance={}\n", tick));
    text.push_str(&format!("max-threads={}\n", threads));
    text.push_str(&format!("level-name={}\n", name));
    if !seed.is_empty() {
        text.push_str(&format!("level-seed={}\n", seed));
    }
    text.push_str("default-player-permission-level=member\n");
    text.push_str("texturepack-required=false\n");
    text.push_str("compression-threshold=1\n");
    text.push_str("compression-algorithm=zlib\n");
    text.push_str("transport=nethernet\n");
    text.push_str("server-performance-warning-threshold-ms=120\n");
    text.push_str("player-idle-timeout=30\n");
    text.push_str("content-log-file-enabled=false\n");
    text.push_str("content-log-console-output-enabled=false\n");
    text.push_str("content-log-level=info\n");

    write_file(&prop, text.as_bytes())?;

    // BDS-inspired layout.
    let world = dir_path.join("worlds").join(&name);
    fs::create_dir_all(&world).map_err(|e| format!("{}: {}", world.display(), e))?;
    write_file(&world.join("levelname.txt"), name.as_bytes())?;

    // Buat level.dat minimal (NBT compound kosong) agar world dikenali oleh server
    let level_dat = world.join("level.dat");
    if !level_dat.is_file() {
        let root = Tag::new(10); // compound kosong
        if let Err(e) = write_level_dat(&level_dat, 1, &root) {
            eprintln!("peringatan: gagal membuat level.dat: {}", e);
        }
    }

    for sub in [
        "behavior_packs",
        "resource_packs",
        "system_behavior_packs",
        "system_resource_packs",
    ] {
        let p = dir_path.join(sub);
        fs::create_dir_all(&p).map_err(|e| format!("{}: {}", p.display(), e))?;
    }

    // Keep BDS-compatible empty access files.
    write_file(&dir_path.join("allowlist.json"), b"[]")?;
    write_file(&dir_path.join("permissions.json"), b"[]")?;

    println!("prepared: {}", dir_path.display());
    println!("layout: BDS-inspired low-end profile");
    println!("server core expected as: {}", core);
    Ok(true)
}

fn cmd_harden(args: &[String]) -> Result<bool, String> {
    let dir = get_string(args, "--dir", ".");
    let dir_path = PathBuf::from(&dir);
    let world = arg_value(args, "--world");
    let mut changed = 0;
    let mut ok = 0;

    if let Some(w) = world {
        let w = dir_path.join("worlds").join(w);
        if harden_level_dat(&w)? {
            println!("hardcore set: {}", w.display());
            changed += 1;
        } else {
            println!("already hardcore: {}", w.display());
        }
        ok += 1;
    } else {
        let worlds = world_dirs(&dir_path)?;
        if worlds.is_empty() {
            return Err(format!(
                "no worlds found under {}",
                dir_path.join("worlds").display()
            ));
        }
        for w in worlds {
            if harden_level_dat(&w)? {
                println!("hardcore set: {}", w.display());
                changed += 1;
            } else {
                println!("already hardcore: {}", w.display());
            }
            ok += 1;
        }
    }
    println!("changed worlds: {}", changed);
    Ok(ok > 0)
}

fn sanitize_component(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !(*c == '/' || *c == '\\'))
        .collect()
}

// Validasi nama world untuk mencegah path traversal (.., ~, path absolut, dll.)
fn validate_world_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("world name is empty".to_string());
    }
    if name.contains("..") {
        return Err("world name contains '..' (path traversal)".to_string());
    }
    if name.starts_with('/') || name.starts_with('\\') || name.starts_with('~') {
        return Err("world name is an absolute path".to_string());
    }
    if name.contains('\0') {
        return Err("world name contains null byte".to_string());
    }
    Ok(())
}

fn world_path(dir: &Path, world: &str) -> std::path::PathBuf {
    dir.join("worlds").join(sanitize_component(world))
}

fn ts_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    secs.to_string()
}

// brs export --dir DIR --world NAME [--out FILE] [--template]
fn cmd_export(args: &[String]) -> Result<bool, String> {
    let dir = get_string(args, "--dir", ".");
    let world_arg = arg_value(args, "--world");
    let world = match world_arg {
        Some(v) => v,
        None => {
            // Pick first existing world when not provided.
            let found = world_dirs(&std::path::PathBuf::from(&dir))?;
            if found.is_empty() {
                return Err("no world found; pass --world NAME".to_string());
            }
            found[0]
                .file_name()
                .map(|v| v.to_string_lossy().to_string())
                .unwrap_or_else(|| "Bedrock level".to_string())
        }
    };
    let world_dir = world_path(&std::path::PathBuf::from(&dir), &world);
    if !world_dir.is_dir() {
        return Err(format!("world not found: {}", world_dir.display()));
    }

    let safe_name = sanitize_component(&world);
    let ext = if has_flag(args, "--template") {
        "mctemplate"
    } else {
        "mcworld"
    };
    let out_default = format!("{}-{}.{}", safe_name, ts_now(), ext);
    let out = get_string(args, "--out", &out_default);
    let out_path = std::path::PathBuf::from(&out);

    let n = write_dir_zip(&world_dir, &out_path)?;
    println!("exported {} entries -> {}", n, out_path.display());
    Ok(true)
}

// brs backup --dir DIR [--world NAME]
fn cmd_backup(args: &[String]) -> Result<bool, String> {
    let dir = get_string(args, "--dir", ".");
    let dir_path = std::path::PathBuf::from(&dir);
    let world = match arg_value(args, "--world") {
        Some(v) => v,
        None => {
            let found = world_dirs(&dir_path)?;
            if found.is_empty() {
                return Err("no world found; pass --world NAME".to_string());
            }
            found[0]
                .file_name()
                .map(|v| v.to_string_lossy().to_string())
                .unwrap_or_else(|| "Bedrock level".to_string())
        }
    };

    let world_dir = world_path(&dir_path, &world);
    if !world_dir.is_dir() {
        return Err(format!("world not found: {}", world_dir.display()));
    }

    let backup_dir = dir_path.join("backups");
    fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;
    let out = backup_dir.join(format!(
        "{}-{}.mcworld",
        sanitize_component(&world),
        ts_now()
    ));

    let n = write_dir_zip(&world_dir, &out)?;
    println!("backup {} entries -> {}", n, out.display());
    Ok(true)
}

// brs import --dir DIR --file FILE [--world NAME]
// Only accepts stored-zip archives produced by this tool.
fn cmd_import(args: &[String]) -> Result<bool, String> {
    let file_arg = arg_value(args, "--file");
    let file = match file_arg {
        Some(v) => v,
        None => return Err("missing --file".to_string()),
    };
    let file_path = std::path::PathBuf::from(&file);
    let data = fs::read(&file_path).map_err(|e| format!("{}: {}", file_path.display(), e))?;

    let world = get_string(args, "--world", "");
    let world = if world.is_empty() {
        file_path
            .file_stem()
            .map(|v| v.to_string_lossy().to_string())
            .unwrap_or_else(|| "imported".to_string())
    } else {
        sanitize_component(&world)
    };

    let dir = get_string(args, "--dir", ".");
    let dest = world_path(&std::path::PathBuf::from(&dir), &world);
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;

    let mut count = 0usize;
    for (name, bytes) in stored_zip_entries(&data)? {
        let rel = name.trim_start_matches('/').to_string();
        if rel.is_empty() {
            continue;
        }
        let target = dest.join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if rel.ends_with('/') {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        fs::write(&target, &bytes).map_err(|e| e.to_string())?;
        count += 1;
    }
    println!("imported {} files -> {}", count, dest.display());
    Ok(true)
}

// Reads a ZIP created with method 0 (store) only.
fn stored_zip_entries(data: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    if data.len() < 30 {
        return Err("not a zip file".to_string());
    }
    if &data[0..4] != &[0x50, 0x4b, 0x03, 0x04] {
        return Err("unsupported zip: expected local header".to_string());
    }

    let mut i = 0usize;
    while i + 30 <= data.len() {
        if &data[i..i + 4] != &[0x50, 0x4b, 0x03, 0x04] {
            break;
        }
        let method = u16_at(data, i + 8);
        if method != 0 {
            return Err("unsupported zip: compressed entries found".to_string());
        }
        let crc = u32_at(data, i + 14);
        let csize = u32_at(data, i + 18);
        let nlen = u16_at(data, i + 26) as usize;
        let elen = u16_at(data, i + 28) as usize;
        let name_start = i + 30;
        let data_start = name_start + nlen + elen;
        let data_end = data_start + csize as usize;
        if data_end > data.len() {
            return Err("corrupt zip entry".to_string());
        }
        let name = String::from_utf8_lossy(&data[name_start..name_start + nlen]).to_string();
        let payload = data[data_start..data_end].to_vec();
        if crc32(&payload) != crc {
            return Err(format!("crc mismatch: {}", name));
        }
        out.push((name, payload));
        i = data_end;
    }
    if out.is_empty() {
        return Err("zip contains no entries".to_string());
    }
    Ok(out)
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

// brs players --dir DIR (list|add|remove) [--name NAME] [--xuid XUID]
fn cmd_players(args: &[String]) -> Result<bool, String> {
    let dir = get_string(args, "--dir", ".");
    // Accept: --cmd ACTION, positional ACTION (list|add|remove), or --add/--remove/--list.
    let action = if has_flag(args, "--add") {
        "add".to_string()
    } else if has_flag(args, "--remove") {
        "remove".to_string()
    } else if has_flag(args, "--list") {
        "list".to_string()
    } else {
        args.iter()
            .find(|a| *a == "list" || *a == "add" || *a == "remove")
            .cloned()
            .unwrap_or_else(|| get_string(args, "--cmd", "list"))
    };
    let path = std::path::PathBuf::from(&dir).join("allowlist.json");

    let text = fs::read_to_string(&path).unwrap_or_else(|_| "[]".to_string());
    let mut list: Vec<J> = match parse(&text) {
        Ok(J::Arr(v)) => v,
        Ok(_) => return Err("allowlist.json must be an array".to_string()),
        Err(_) => Vec::new(), // tolerate corrupt file, start fresh
    };

    match action.as_str() {
        "list" => {
            println!("{} players", list.len());
            for p in &list {
                let name = p.get("name").and_then(|v| v.as_str()).unwrap_or("?");
                let xuid = p.get("xuid").and_then(|v| v.as_str()).unwrap_or("?");
                println!("{}  {}", name, xuid);
            }
        }
        "add" => {
            let name = get_string(args, "--name", "");
            if name.is_empty() {
                return Err("missing --name".to_string());
            }
            let xuid = get_string(args, "--xuid", "");
            let entry = J::Obj(vec![
                ("name".to_string(), J::Str(name.clone())),
                ("xuid".to_string(), J::Str(xuid)),
            ]);
            list.push(entry);
            write_json(&path, &J::Arr(list))?;
            println!("added {}", name);
        }
        "remove" => {
            let name = get_string(args, "--name", "");
            if name.is_empty() {
                return Err("missing --name".to_string());
            }
            let before = list.len();
            list.retain(|p| p.get("name").and_then(|v| v.as_str()) != Some(name.as_str()));
            let after = list.len();
            write_json(&path, &J::Arr(list))?;
            println!("removed {} ({} -> {})", name, before, after);
        }
        _ => {
            return Err("players command must be list|add|remove".to_string());
        }
    }
    Ok(true)
}

fn write_json(path: &std::path::Path, v: &J) -> Result<(), String> {
    fs::write(path, v.encode()).map_err(|e| format!("{}: {}", path.display(), e))
}

// brs doctor --dir DIR : sanity-check server setup
fn cmd_doctor(args: &[String]) -> Result<bool, String> {
    let dir = std::path::PathBuf::from(&get_string(args, "--dir", "."));
    let mut ok = true;

    if !dir.join("server.properties").exists() {
        println!("[FAIL] server.properties missing");
        ok = false;
    } else {
        println!("[ok] server.properties");
    }
    if !dir.join("worlds").exists() {
        println!("[WARN] worlds/ missing (created on first start)");
    }
    for sub in ["behavior_packs", "resource_packs", "system_behavior_packs", "system_resource_packs"] {
        if dir.join(sub).is_dir() {
            println!("[ok] {}/", sub);
        } else {
            println!("[WARN] {}/ missing", sub);
        }
    }
    for sub in ["allowlist.json", "permissions.json"] {
        if dir.join(sub).exists() {
            match fs::read_to_string(dir.join(sub)) {
                Ok(t) => match parse(&t) {
                    Ok(J::Arr(_)) => println!("[ok] {} (array)", sub),
                    Ok(_) => {
                        println!("[FAIL] {} not an array", sub);
                        ok = false;
                    }
                    Err(e) => {
                        println!("[FAIL] {} unreadable: {}", sub, e);
                        ok = false;
                    }
                },
                Err(e) => {
                    println!("[FAIL] {}: {}", sub, e);
                    ok = false;
                }
            }
        } else {
            println!("[WARN] {} missing", sub);
        }
    }

    // low-end profile checks
    let props = fs::read_to_string(dir.join("server.properties")).unwrap_or_default();
    for key in ["max-threads", "view-distance", "max-players"] {
        if let Some(v) = prop_value(&props, key) {
            let too_big = (key == "max-threads" || key == "view-distance")
                .then(|| v.parse::<u32>().unwrap_or(0) > 8)
                .unwrap_or(false);
            if too_big {
                println!("[WARN] {}={} is high for low-end phones", key, v);
            } else {
                println!("[ok] {}={}", key, v);
            }
        }
    }

    Ok(ok)
}

fn prop_value(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{}=", key);
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            return Some(rest.trim().to_string());
        }
    }
    None
}

fn resolve_core(core: &str) -> String {
    if core.contains('/') || core.contains('\\') {
        if let Ok(p) = fs::canonicalize(core) {
            return p.to_string_lossy().to_string();
        }
    }
    core.to_string()
}

// brs setup --dir DIR : install a bundled core (basalt) and its data files.
fn cmd_setup(args: &[String]) -> Result<bool, String> {
    let dir = get_string(args, "--dir", ".");
    let dir_path = std::path::PathBuf::from(&dir);

    // Locate bundled core: ./cores/bin/basalt, then sibling dirs.
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        // Walk up until a dir containing cores/bin/basalt is found.
        let mut cur = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..5 {
            let c = cur
                .as_ref()
                .map(|p| p.join("cores").join("bin").join("basalt"));
            if let Some(c) = c {
                if c.is_file() {
                    candidates.push(c);
                }
            }
            cur = match cur {
                Some(p) => p.parent().map(|p| p.to_path_buf()),
                None => None,
            };
        }
    }
    candidates.push(std::path::PathBuf::from("cores/bin/basalt"));
    candidates.push(
        std::path::PathBuf::from(&dir)
            .join("cores")
            .join("bin")
            .join("basalt"),
    );

    let core_src = candidates.iter().find(|p| p.is_file());
    let core_src = match core_src {
        Some(p) => p.clone(),
        None => {
            return Err(
                "basalt core not found; expected ./cores/bin/basalt".to_string()
            )
        }
    };

    fs::create_dir_all(&dir_path).map_err(|e| e.to_string())?;

    // Copy the binary (set +x).
    let dest = dir_path.join("bedrock_server");
    let bytes = fs::read(&core_src).map_err(|e| e.to_string())?;
    write_file(&dest, &bytes)?;
    #[cfg(unix)]
    {
        let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
    }

    // Copy data + lang beside the binary (Basalt needs them at runtime).
    // Ship data/ and lang/ as tar bundles beside the binary so the core is portable.
    for (sub, tar) in [("data", "data.tar"), ("lang", "lang.tar")] {
        let tar_src = core_src.parent().map(|p| p.join(tar));
        let dst = dir_path.join(sub);
        if let Some(t) = tar_src {
            if t.is_file() && !dst.is_dir() {
                let _ = std::process::Command::new("tar")
                    .arg("xf")
                    .arg(&t)
                    .arg("-C")
                    .arg(&dir_path)
                    .status();
            }
        }
    }

    println!("core installed : {}", dest.display());
    println!("data folders   : data/ lang/ extracted if available");
    println!();
    println!("next:");
    println!("  {} start --dir {}", "brs", dir_path.display());
    println!("  {} ui    --dir {}", "brs", dir_path.display());
    Ok(true)
}

fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for e in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let target = dst.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &target)?;
        } else {
            let bytes = fs::read(&p).map_err(|e| e.to_string())?;
            write_file(&target, &bytes)?;
        }
    }
    Ok(())
}

fn read_server_port(dir: &Path) -> String {
    let prop = dir.join("server.properties");
    if let Ok(s) = fs::read_to_string(&prop) {
        for line in s.lines() {
            if let Some(rest) = line.strip_prefix("server-port=") {
                let v = rest.trim();
                if !v.is_empty() {
                    return v.to_string();
                }
            }
        }
    }
    "19132".to_string()
}

// Port default TCP dari server.properties (bila ada), supaya bisa diatur
// seperti server pada umumnya tanpa mengetik --port tiap kali.
fn props_port(dir: &Path) -> Option<u16> {
    let text = fs::read_to_string(dir.join("server.properties")).unwrap_or_default();
    for line in text.lines() {
        if let Some(v) = line.trim().strip_prefix("server-port=") {
            if let Ok(n) = v.trim().parse::<u16>() {
                return Some(n);
            }
        }
    }
    None
}

// Baca manifest.json dari folder pack. Mengembalikan (uuid, version, nama).
fn read_pack_manifest(pack_dir: &Path) -> Option<(String, String, String)> {
    let manifest_path = pack_dir.join("manifest.json");
    let text = fs::read_to_string(&manifest_path).ok()?;
    let j = parse(&text).ok()?;
    let header = j.get("header")?;
    let uuid = header.get("uuid")?.as_str()?.to_string();
    let version = header.get("version")?;
    let version_str = if let J::Arr(v) = version {
        v.iter()
            .filter_map(|n| {
                if let J::Num(f) = n {
                    Some(format!("{}", *f as u64))
                } else if let J::Str(s) = n {
                    Some(s.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join(".")
    } else {
        "0.0.0".to_string()
    };
    let name = header.get("name")?.as_str()?.to_string();
    Some((uuid, version_str, name))
}

// Buka daftar pack dari folder. Mengembalikan (uuid, version, nama) untuk setiap pack.
fn read_pack_manifests(packs_dir: &Path) -> Vec<(String, String, String)> {
    let mut packs = Vec::new();
    if let Ok(entries) = fs::read_dir(packs_dir) {
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                if let Some((uuid, version, name)) = read_pack_manifest(&path) {
                    packs.push((uuid, version, name));
                }
            }
        }
    }
    packs
}

// IP yang diumumkan ke klien (SDP + URL join). Boleh ditentukan sendiri:
//   --ip 1.2.3.4   atau   BRS_IP=1.2.3.4
// Berguna kalau port sudah di-forward ke HP: klien di internet memakai IP itu.
// Resolusi "alamat yang diumumkan": IP literal dipakai langsung, nama domain
// (DDNS) diterjemahkan jadi IP saat itu. Dipanggil setiap ada klien join supaya
// perubahan IP DDNS langsung terbawa di SDP.
fn resolve_advertise(spec: &str) -> String {
    if spec.parse::<std::net::IpAddr>().is_ok() {
        return spec.to_string();
    }
    let with_port = format!("{}:0", spec);
    if let Ok(it) = with_port.to_socket_addrs() {
        for a in it {
            if let std::net::SocketAddr::V4(v4) = a {
                if !v4.ip().is_loopback() && !v4.ip().is_unspecified() {
                    return v4.ip().to_string();
                }
            }
        }
    }
    spec.to_string()
}

fn advertised_ip(args: &[String]) -> String {
    if let Some(v) = arg_value(args, "--ip") {
        if !v.is_empty() {
            return v;
        }
    }
    if let Ok(v) = env::var("BRS_IP") {
        if !v.is_empty() {
            return v;
        }
    }
    find_lan_ip()
}

fn lan_address() -> String {
    // IP lokal dari berkas milik program (socket UDP), supaya tidak bergantung
    // pada `hostname -I` yang kadang tidak ada di Termux.
    let own = find_lan_ip();
    if !own.is_empty() && own != "127.0.0.1" {
        return own;
    }
    #[cfg(not(windows))]
    {
        if let Ok(out) = Command::new("sh")
            .arg("-c")
            .arg("hostname -I 2>/dev/null || ip route get 1.1.1.1 2>/dev/null | awk '{print $7; exit}'")
            .output()
        {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if let Some(first) = s.split_whitespace().next() {
                if !first.is_empty() {
                    return first.to_string();
                }
            }
        }
    }

    #[cfg(windows)]
    {
        if let Ok(out) = Command::new("ipconfig").output() {
            let s = String::from_utf8_lossy(&out.stdout);
            for line in s.lines() {
                if line.trim_start().starts_with("IPv4") || line.contains("IPv4 Address") {
                    if let Some(pos) = line.rfind(':') {
                        let ip = line[pos + 1..].trim();
                        if !ip.is_empty() {
                            return ip;
                        }
                    }
                }
            }
        }
    }

    "127.0.0.1".to_string()
}

fn print_vmrss(pid: u32) {
    let path = format!("/proc/{}/status", pid);
    if let Ok(s) = fs::read_to_string(&path) {
        for line in s.lines() {
            if line.starts_with("VmRSS:") {
                println!("[monitor] {}", line);
                break;
            }
        }
    }
}

fn run_server(dir: &str, core: &str, monitor: bool) -> Result<i32, String> {
    let core = resolve_core(core);
    let core_path = PathBuf::from(&core);
    // Kalau core eksternal tidak ada, jalankan core buatan sendiri (brs core).
    if !core_path.is_file() || PathBuf::from(&core).file_name().map(|f| f == "brs" || f == "brs-core").unwrap_or(false) {
        return run_embedded_core(dir, core == "brs", monitor);
    }
    // Some cores expect worlds/ to exist before first start.
    let _ = fs::create_dir_all(std::path::PathBuf::from(dir).join("worlds"));
    let mut child = Command::new(&core)
        .current_dir(dir)
        .spawn()
        .map_err(|e| format!("failed to start {}: {}", core, e))?;

    if monitor && cfg!(any(target_os = "linux", target_os = "android")) {
        loop {
            if let Some(status) = child
                .try_wait()
                .map_err(|e| format!("wait failed: {}", e))?
            {
                return Ok(status.code().unwrap_or(-1));
            }
            print_vmrss(child.id());
            thread::sleep(Duration::from_secs(2));
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("wait failed: {}", e))?;
    Ok(status.code().unwrap_or(-1))
}

// Bangun Command untuk menjalankan core. Bila core-nya brs, tambahkan
// subcommand `core` dan argumen dir/port agar TUI & Web memang menjalankan
// server buatan sendiri, bukan biner lain.
fn build_core_command(core: &str, dir: &str) -> std::process::Command {
    let resolved = resolve_core(core);
    let fname = PathBuf::from(&resolved)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    let own = resolved == "brs" || fname == "brs" || fname == "brs-core";
    // "brs" bisa tidak ada di PATH -> pakai path biner yang sedang berjalan.
    let self_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("brs"));
    let mut cmd = if own {
        Command::new(&self_exe)
    } else {
        Command::new(&resolved)
    };
    if own {
        cmd.arg("core")
            .arg("--dir")
            .arg(dir)
            .arg("--port")
            .arg("19132")
            .arg("--udp-port")
            .arg("19140");
    }
    cmd.current_dir(dir);
    cmd
}

fn run_embedded_core(dir: &str, use_default_port: bool, monitor: bool) -> Result<i32, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let port = if use_default_port { "19132" } else { "19132" };
    let mut child = std::process::Command::new(exe)
        .arg("core")
        .arg("--dir")
        .arg(dir)
        .arg("--port")
        .arg(port)
        .current_dir(dir)
        .spawn()
        .map_err(|e| format!("gagal menjalankan core sendiri: {}", e))?;
    if monitor && cfg!(any(target_os = "linux", target_os = "android")) {
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                return Ok(status.code().unwrap_or(-1));
            }
            print_vmrss(child.id());
            thread::sleep(Duration::from_secs(2));
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    Ok(status.code().unwrap_or(-1))
}

fn auto_core(_dir: &Path) -> Option<String> {
    // Secara bawaan pakai core buatan sendiri (brs core), walaupun folder
    // berisi bedrock_server. BDS hanya dipakai bila user memilih eksplisit:
    //   BRS_USE_BDS=1 brs start --dir ~/mcserver
    // atau --core /path/ke/bedrock_server.
    if let Ok(c) = std::env::var("BRS_CORE") {
        if !c.is_empty() {
            return Some(c);
        }
    }
    if std::env::var("BRS_USE_BDS").is_ok() {
        for name in ["bedrock_server.exe", "bedrock_server", "bds.exe"] {
            let p = _dir.join(name);
            if p.is_file() {
                return Some(p.to_string_lossy().to_string());
            }
        }
    }
    Some("brs".to_string())
}

fn cmd_start(args: &[String]) -> Result<bool, String> {
    let dir = dir_arg(args, None);
    let harden = has_flag(args, "--harden");
    let no_monitor = has_flag(args, "--no-monitor");

    let dir_path = PathBuf::from(&dir);
    // Bawaan: core buatan sendiri. --core / BRS_CORE bisa memilih core lain.
    let core = {
        let explicit = get_string(args, "--core", "");
        if !explicit.is_empty() {
            explicit
        } else {
            auto_core(&dir_path).unwrap_or_else(|| "brs".to_string())
        }
    };

    println!("Server dir : {}", dir_path.display());
    println!("Core       : {}", core);

    let mut run_args = vec![
        "--dir".to_string(),
        dir.clone(),
        "--core".to_string(),
        core.clone(),
    ];
    if harden {
        run_args.push("--harden".to_string());
        println!("Mode       : run + auto-harden after exit");
    }
    if no_monitor {
        run_args.push("--no-monitor".to_string());
    }

    cmd_run(&run_args)
}

fn cmd_run(args: &[String]) -> Result<bool, String> {
    let dir = dir_arg(args, None);
    let core = get_string(args, "--core", "bedrock_server");
    let harden = has_flag(args, "--harden");
    let monitor = !has_flag(args, "--no-monitor");

    let dir_path = PathBuf::from(&dir);
    let has_worlds = world_dirs(&dir_path).map(|w| !w.is_empty()).unwrap_or(false);
    if !has_worlds {
        println!("[brs] no world yet; core should create a world on first start");
    }

    let rc = run_server(&dir, &core, monitor)?;
    if harden && rc == 0 {
        println!("[brs] server exited, applying hardcore...");
        cmd_harden(args)?;
    }
    Ok(rc == 0)
}

fn cmd_worlds(args: &[String]) -> Result<bool, String> {
    let dir = get_string(args, "--dir", ".");
    let dir_path = PathBuf::from(&dir);
    let worlds = world_dirs(&dir_path)?;
    if worlds.is_empty() {
        println!(
            "no worlds found under {}",
            dir_path.join("worlds").display()
        );
        return Ok(false);
    }
    for w in worlds {
        let mut status = "EMPTY";
        if w.join("level.dat").is_file() {
            status = "READY";
        }
        let hardcore = if w.join("level.dat").is_file() {
            match parse_level_dat(&w.join("level.dat")) {
                Ok((_, mut root)) => match find_field(&mut root, "IsHardcore") {
                    Some(f) => {
                        if f.kind == 1 && f.byte == 1 {
                            "hardcore"
                        } else {
                            "normal"
                        }
                    }
                    None => "normal",
                },
                Err(_) => "unread",
            }
        } else {
            "empty"
        };
        println!("{}\t{}\t{}", status, hardcore, w.display());
    }
    Ok(true)
}

// ------------------------------ main -----------------------------------

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        // Tanpa argumen: Core server + TUI sekaligus (sama seperti ~/.brs).
        // Bila terminal non-interaktif, jalankan core saja.
        use std::io::IsTerminal as _IsTerminal;
        let interactive = _IsTerminal::is_terminal(&std::io::stdout())
            || _IsTerminal::is_terminal(&std::io::stdin());
        if interactive {
            return match cmd_all(&[]) {
                Ok(_) => {}
                Err(e) => {
                    eprintln!("error: {}", e);
                    std::process::exit(1);
                }
            };
        }
        return match cmd_core(&[]) {
            Ok(_) => {}
            Err(e) => {
                eprintln!("error: {}", e);
                std::process::exit(1);
            }
        };
    }
    let cmd = args[0].clone();
    let rest = &args[1..];

    let result = match cmd.as_str() {
        "help" | "--help" | "-h" => {
            print_help();
            Ok(true)
        }
        "init" => cmd_init(rest),
        "harden" => cmd_harden(rest),
        "start" | "go" | "r" => cmd_start(rest),
        "worlds" => cmd_worlds(rest),
        "export" => cmd_export(rest),
        "backup" => cmd_backup(rest),
        "import" => cmd_import(rest),
        "players" => cmd_players(rest),
        "doctor" => cmd_doctor(rest),
        "setup" => cmd_setup(rest),
        "core" | "c" => cmd_core(rest),
        "stop" | "ds" => cmd_stop(rest),
        "run" => cmd_run(rest),
        "ip" | "net" => cmd_ip(rest),
        "all" | "panel" | "gui" => cmd_all(rest),
        "ui" | "web" | "w" => cmd_ui(rest),
        "tui" | "t" => cmd_tui(rest),
        _ => {
            // `brs [DIR]` = TUI untuk direktori itu (biar tidak perlu huruf).
            let looks_dir = cmd.starts_with("~/")
                || cmd.starts_with('/')
                || cmd.starts_with("./")
                || cmd == "."
                || PathBuf::from(&cmd).is_dir();
            if looks_dir {
                cmd_tui(&args)
            } else {
                print_help();
                Ok(true)
            }
        }
    };

    match result {
        Ok(true) => {}
        Ok(false) => std::process::exit(0), // shutdown normal (console 'stop')
        Err(e) => {
            eprintln!("error: {}", e);
            std::process::exit(1);
        }
    }
}

// ===================== mczip (ZIP) =====================
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[derive(Clone)]
struct Entry {
    name: String,
    crc: u32,
    size: u32,
    offset: u32,
}

fn put_u16_le(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn put_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

/// Write all files under `root` into `out` as a ZIP archive.
/// Directory entries are included so unzip order is stable on every platform.
pub fn write_dir_zip(root: &Path, out: &Path) -> Result<usize, String> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut dirs: Vec<String> = Vec::new();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    walk(root, "", &mut dirs, &mut files)?;
    for d in dirs {
        entries.push((d, Vec::new()));
    }
    entries.extend(files);

    let mut buf: Vec<u8> = Vec::new();
    let mut central: Vec<Entry> = Vec::new();

    for (name, data) in &entries {
        let offset = buf.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        let name_bytes = name.as_bytes();

        // Local file header (store, no extra field, no data descriptor).
        put_u32(&mut buf, 0x0403_4b50);
        put_u16_le(&mut buf, 20); // version needed
        put_u16_le(&mut buf, 0);  // flags
        put_u16_le(&mut buf, 0);  // method: stored
        put_u16_le(&mut buf, 0);  // mod time (00:00)
        put_u16_le(&mut buf, 0x0021); // mod date (1980-01-01)
        put_u32(&mut buf, crc);
        put_u32(&mut buf, size);
        put_u32(&mut buf, size);
        put_u16_le(&mut buf, name_bytes.len() as u16);
        put_u16_le(&mut buf, 0); // extra len
        buf.extend_from_slice(name_bytes);
        buf.extend_from_slice(data);

        central.push(Entry {
            name: name.clone(),
            crc,
            size,
            offset,
        });
    }

    let cd_offset = buf.len() as u32;
    for e in &central {
        let name_bytes = e.name.as_bytes();
        put_u32(&mut buf, 0x0201_4b50);
        put_u16_le(&mut buf, 20); // version made by
        put_u16_le(&mut buf, 20); // version needed
        put_u16_le(&mut buf, 0);  // flags
        put_u16_le(&mut buf, 0);  // method
        put_u16_le(&mut buf, 0);  // time
        put_u16_le(&mut buf, 0x0021); // date
        put_u32(&mut buf, e.crc);
        put_u32(&mut buf, e.size);
        put_u32(&mut buf, e.size);
        put_u16_le(&mut buf, name_bytes.len() as u16);
        put_u16_le(&mut buf, 0); // extra
        put_u16_le(&mut buf, 0); // comment
        put_u16_le(&mut buf, 0); // disk number start
        put_u16_le(&mut buf, 0); // internal attrs
        put_u32(&mut buf, 0); // external attrs
        put_u32(&mut buf, e.offset);
        buf.extend_from_slice(name_bytes);
    }
    let cd_size = buf.len() as u32 - cd_offset;

    put_u32(&mut buf, 0x0605_4b50);
    put_u16_le(&mut buf, 0);
    put_u16_le(&mut buf, 0);
    put_u16_le(&mut buf, central.len() as u16);
    put_u16_le(&mut buf, central.len() as u16);
    put_u32(&mut buf, cd_size);
    put_u32(&mut buf, cd_offset);
    put_u16_le(&mut buf, 0);

    let mut f =
        std::fs::File::create(out).map_err(|e| format!("{}: {}", out.display(), e))?;
    f.write_all(&buf)
        .map_err(|e| format!("{}: {}", out.display(), e))?;

    Ok(central.len())
}

/// Recursive walk. Directories are emitted before their contents so the
/// archive order is stable, and files in nested folders are included.
fn walk(
    root: &Path,
    prefix: &str,
    dirs: &mut Vec<String>,
    files: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), String> {
    let base = if prefix.is_empty() {
        root.to_path_buf()
    } else {
        root.join(prefix)
    };

    let rd = std::fs::read_dir(&base).map_err(|e| format!("{}: {}", base.display(), e))?;
    let mut entries: Vec<std::fs::DirEntry> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());

    let mut child_dirs: Vec<String> = Vec::new();
    let mut local_files: Vec<(String, Vec<u8>)> = Vec::new();

    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue; // skip .git, .DS_Store, etc.
        }
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{}/{}", prefix, name)
        };
        let path = e.path();
        if path.is_dir() {
            child_dirs.push(format!("{}/", rel));
        } else if path.is_file() {
            let data = std::fs::read(&path).map_err(|err| format!("{}: {}", path.display(), err))?;
            local_files.push((rel, data));
        }
    }

    for d in child_dirs {
        dirs.push(d.clone());
        let next = d.trim_end_matches('/').to_string();
        walk(root, &next, dirs, files)?;
    }
    files.extend(local_files);
    Ok(())
}



// ===================== minijson =====================
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn get(&self, key: &str) -> Option<&J> {
        if let J::Obj(v) = self {
            for (k, val) in v {
                if k == key {
                    return Some(val);
                }
            }
        }
        None
    }

    pub fn as_str(&self) -> Option<&str> {
        if let J::Str(s) = self {
            Some(s.as_str())
        } else {
            None
        }
    }

    pub fn as_arr(&self) -> Option<&Vec<J>> {
        if let J::Arr(v) = self {
            Some(v)
        } else {
            None
        }
    }

    pub fn encode(&self) -> String {
        let mut s = String::new();
        self.encode_to(&mut s);
        s
    }

    fn encode_to(&self, out: &mut String) {
        match self {
            J::Null => out.push_str("null"),
            J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            J::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    let _ = write!(out, "{}", *n as i64);
                } else {
                    let _ = write!(out, "{}", n);
                }
            }
            J::Str(s) => {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        _ => out.push(c),
                    }
                }
                out.push('"');
            }
            J::Arr(v) => {
                out.push('[');
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    x.encode_to(out);
                }
                out.push(']');
            }
            J::Obj(v) => {
                out.push('{');
                for (i, (k, val)) in v.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    J::Str(k.clone()).encode_to(out);
                    out.push(':');
                    val.encode_to(out);
                }
                out.push('}');
            }
        }
    }
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> P<'a> {
    fn new(b: &'a [u8]) -> Self {
        P { b, i: 0 }
    }

    fn ws(&mut self) {
        while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_whitespace() {
            self.i += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        if self.i < self.b.len() {
            Some(self.b[self.i])
        } else {
            None
        }
    }

    fn parse(&mut self) -> Result<J, String> {
        self.ws();
        match self.peek() {
            None => Err("unexpected end of JSON".to_string()),
            Some(b'{') => self.obj(),
            Some(b'[') => self.arr(),
            Some(b'"') => Ok(J::Str(self.string()?)),
            Some(b't') | Some(b'f') => self.boolean(),
            Some(b'n') => {
                self.expect_word("null")?;
                Ok(J::Null)
            }
            Some(_) => self.num(),
        }
    }

    fn expect_word(&mut self, w: &str) -> Result<(), String> {
        if self.b.len() < self.i + w.len() || &self.b[self.i..self.i + w.len()] != w.as_bytes() {
            return Err(format!("expected {} at byte {}", w, self.i));
        }
        self.i += w.len();
        Ok(())
    }

    fn boolean(&mut self) -> Result<J, String> {
        if self.peek() == Some(b't') {
            self.expect_word("true")?;
            Ok(J::Bool(true))
        } else {
            self.expect_word("false")?;
            Ok(J::Bool(false))
        }
    }

    fn num(&mut self) -> Result<J, String> {
        let start = self.i;
        if self.peek() == Some(b'-') || self.peek() == Some(b'+') {
            self.i += 1;
        }
        while self.i < self.b.len()
            && ((self.b[self.i] as char).is_ascii_digit()
                || matches!(self.b[self.i], b'.' | b'e' | b'E' | b'+' | b'-'))
        {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| "bad number".to_string())?;
        s.parse::<f64>()
            .map(J::Num)
            .map_err(|_| format!("bad number: {}", s))
    }

    fn string(&mut self) -> Result<String, String> {
        // assumes current byte is '"'
        self.i += 1;
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            match c {
                b'"' => return Ok(out),
                b'\\' => {
                    if self.i >= self.b.len() {
                        return Err("unterminated escape".to_string());
                    }
                    let e = self.b[self.i];
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'u' => {
                            if self.i + 4 > self.b.len() {
                                return Err("bad \\u escape".to_string());
                            }
                            let hex = std::str::from_utf8(&self.b[self.i..self.i + 4])
                                .map_err(|_| "bad \\u escape".to_string())?;
                            let v = u32::from_str_radix(hex, 16)
                                .map_err(|_| "bad \\u escape".to_string())?;
                            self.i += 4;
                            out.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
                        }
                        _ => return Err("unsupported escape".to_string()),
                    }
                }
                _ => {
                    // Collect the full UTF-8 sequence.
                    let len = utf8_len(c);
                    let end = (self.i - 1 + len).min(self.b.len());
                    let s = std::str::from_utf8(&self.b[self.i - 1..end])
                        .map_err(|_| "bad utf8 in string".to_string())?;
                    out.push_str(s);
                    self.i = end;
                }
            }
        }
        Err("unterminated string".to_string())
    }

    fn arr(&mut self) -> Result<J, String> {
        self.i += 1;
        let mut v = Vec::new();
        loop {
            self.ws();
            match self.peek() {
                Some(b']') => {
                    self.i += 1;
                    return Ok(J::Arr(v));
                }
                None => return Err("unterminated array".to_string()),
                _ => {}
            }
            if !v.is_empty() {
                self.ws();
                if self.peek() == Some(b',') {
                    self.i += 1;
                }
            }
            let item = self.parse()?;
            v.push(item);
        }
    }

    fn obj(&mut self) -> Result<J, String> {
        self.i += 1;
        let mut v: Vec<(String, J)> = Vec::new();
        loop {
            self.ws();
            match self.peek() {
                Some(b'}') => {
                    self.i += 1;
                    return Ok(J::Obj(v));
                }
                None => return Err("unterminated object".to_string()),
                _ => {}
            }
            if !v.is_empty() {
                self.ws();
                if self.peek() == Some(b',') {
                    self.i += 1;
                }
            }
            self.ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected object key at byte {}", self.i));
            }
            let k = self.string()?;
            self.ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at byte {}", self.i));
            }
            self.i += 1;
            let val = self.parse()?;
            v.push((k, val));
        }
    }
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

pub fn parse(s: &str) -> Result<J, String> {
    let mut p = P::new(s.as_bytes());
    let v = p.parse()?;
    p.ws();
    if p.i != p.b.len() {
        return Err(format!("trailing data at byte {}", p.i));
    }
    Ok(v)
}


// ===================== core server (NetherNet signaling) =====================
// Server buatan sendiri: TCP 19132 untuk sinyal NetherNet (HTTP) +
// UDP 19140 untuk transport. Belum ada WebRTC/DTLS; tahap ini
// membuat server terlihat di daftar server game.

pub struct CoreInfo {
    pub motd: String,
    pub max_players: u32,
    pub level: String,
    pub gamemode: u32,
    pub version: String,
    pub protocol: u32,
    pub port: u16,
    pub udp_port: u16,
}

fn prop_line(text: &str, key: &str, fallback: &str) -> String {
    for l in text.lines() {
        let t = l.trim();
        if let Some(v) = t.strip_prefix(&format!("{}=", key)) {
            return v.trim().to_string();
        }
    }
    fallback.to_string()
}

pub fn load_info(dir: &Path, port: u16, udp_port: u16) -> CoreInfo {
    let props = fs::read_to_string(dir.join("server.properties")).unwrap_or_default();
    let gm = match prop_line(&props, "gamemode", "survival").to_lowercase().as_str() {
        "creative" => 1,
        "adventure" => 2,
        "spectator" => 3,
        _ => 0,
    };
    // Protokol default 2259 (MCPE 1.26.70/71.1). Bisa diubah via server.properties: server-protocol=2225
    let protocol: u32 = prop_line(&props, "server-protocol", "2259")
        .parse::<u32>()
        .unwrap_or(2259);
    let version = if protocol >= 2259 { "1.26.70" } else { "1.26.60" }.to_string();
    CoreInfo {
        motd: prop_line(&props, "motd", "Server brs"),
        max_players: prop_line(&props, "max-players", "10").parse().unwrap_or(10),
        level: prop_line(&props, "level-name", "Bedrock level"),
        gamemode: gm,
        version,
        protocol,
        port,
        udp_port,
    }
}

pub fn find_lan_ip() -> String {
    // coba IP lokal dari UdpSocket ke 8.8.8.8
    if let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if s.connect("8.8.8.8:80").is_ok() {
            if let Ok(a) = s.local_addr() {
                return a.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

// kunci operator + sertifikat disimpan di <dir>/keys
pub struct OpKey {
    pub priv_key: [u8; 32],
    pub pub_x: [u8; 32],
    pub pub_y: [u8; 32],
    pub cert: Vec<u8>,
    pub fp: String,
}

pub fn load_or_make_opkey(dir: &Path) -> OpKey {
    let kdir = dir.join("keys");
    let _ = fs::create_dir_all(&kdir);
    let kpath = kdir.join("operator.bin");
    let pk: [u8; 32] = if let Ok(d) = fs::read(&kpath) {
        if d.len() == 32 {
            let mut a = [0u8; 32];
            a.copy_from_slice(&d);
            a
        } else {
            [0u8; 32]
        }
    } else {
        [0u8; 32]
    };
    let mut priv_key = pk;
    if pk.iter().all(|&b| b == 0) {
        // buat kunci baru dari waktu + entropi sederhana
        let mut seed = [
            now_secs(),
            now_secs() ^ 0x9e3779b97f4a7c15,
            std::process::id() as u64,
        ];
        for i in 0..32 {
            seed[0] = seed[0].wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            seed[1] ^= seed[0] >> 32;
            seed[2] ^= seed[1] << 17;
            let h = sha256(&[
                seed[0].to_le_bytes(),
                seed[1].to_le_bytes(),
                seed[2].to_le_bytes(),
            ].concat());
            priv_key[i] = h[i % 32];
        }
        // pastikan bukan nol dan < n sederhana: cukup non-nol
        priv_key[31] &= 0x7f;
        if priv_key.iter().all(|&b| b == 0) {
            priv_key[0] = 1;
        }
        let _ = fs::write(&kpath, priv_key);
    }
    let (x, y) = p256_pubkey(&priv_key);
    let now = now_secs();
    let cert = make_cert(&priv_key, &x, &y, now - 3600, now + 3600 * 24 * 3650);
    let fp = fingerprint_hex(&cert);
    OpKey { priv_key, pub_x: x.clone(), pub_y: y.clone(), cert, fp }
}

// jawaban untuk GET /v1/join
pub fn join_info_json(info: &CoreInfo) -> String {
    format!(
        "{{\"name\":\"{}\",\"protocol\":{},\"version\":\"{}\",\"level\":\"{}\",\"players\":0,\"maxPlayers\":{},\"gameType\":{}}}",
        info.motd.replace('"', "\\\""),
        info.protocol,
        info.version,
        info.level.replace('"', "\\\""),
        info.max_players,
        info.gamemode
    )
}

// satu sesi: koneksi client (untuk tahap berikut: DTLS + SCTP)
pub struct Session {
    pub ip: String,
    pub port: u16,
    pub ufrag: String,
    pub pwd: String,
    pub offer: OfferInfo,
}

// kredensial ICE dari offer client + port UDP tujuan peer
#[derive(Clone)]
pub struct OfferInfo {
    pub ufrag: String,
    pub pwd: String,
    pub fingerprints: Vec<(String, String)>,
    pub candidates: Vec<String>,
    pub local_ufrag: String,
    pub local_pwd: String,
}

// server signaling: TCP port. Menerima GET /v1/join dan POST /v1/join/{id}.
#[allow(unreachable_code)]
pub fn cmd_core(args: &[String]) -> Result<bool, String> {
    let dir = dir_arg(args, None);
    let dir_path = PathBuf::from(&dir);
    {
        let mut d = SERVER_DIR
            .get_or_init(|| std::sync::Mutex::new(String::new()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *d = dir.clone();
    }
    // port: --port, lalu server.properties, lalu 19132
    let port = {
        let given = get_int(args, "--port", 0) as u16;
        if given != 0 {
            given
        } else {
            props_port(&dir_path).unwrap_or(19132)
        }
    };
    let udp_port = get_int(args, "--udp-port", 19140) as u16;
    let host = get_string(args, "--host", "0.0.0.0");
    let ip = advertised_ip(args);
    let _ = fs::create_dir_all(dir_path.join("worlds"));

    let info = load_info(&dir_path, port, udp_port);
    let op = load_or_make_opkey(&dir_path);

    // seed dunia dari level.dat (fallback 0 bila belum dibuat)
    let mut seed: i64 = 0;
    let world_file = dir_path.join("worlds").join(&info.level).join("level.dat");
    if world_file.is_file() {
        if let Ok((_, mut root)) = parse_level_dat(&world_file) {
            if let Some(f) = find_field(&mut root, "RandomSeed") {
                seed = f.long;
            }
        }
    }
    world_init(&info, seed);
    log_init(&dir_path);

    let bind = format!("{}:{}", host, port);
    let listener = TcpListener::bind(&bind)
        .map_err(|e| format!("cannot bind {}: {} (port sedang dipakai?)", bind, e))?;

    let udp = std::net::UdpSocket::bind(format!("{}:{}", host, udp_port)).ok();
    if udp.is_some() {
        println!("[core] transport UDP siap pada port {}", udp_port);
    } else {
        println!("[core] UDP {} gagal di-bind (coba port lain)", udp_port);
    }

    println!("[core] server NetherNet jalan: http://{}:{}", ip, port);
    println!("[core] MOTD '{}' | protokol {} | UDP {}", info.motd, info.protocol, udp_port);
    println!(
        "[core] bind {}:{} (TCP), {}:{} (UDP/ICE) — IP diumumkan ke klien: {}",
        host, port, host, udp_port, ip
    );
    println!("[core] fingerprint server: {}", op.fp);

    // sesi per network_id (dari POST /v1/join/{id}) + peer DTLS
    use std::collections::HashMap;
    let state: Arc<Mutex<HashMap<String, Session>>> = Arc::new(Mutex::new(HashMap::new()));
    let peers: Arc<Mutex<PeerMap>> = Arc::new(Mutex::new(std::collections::HashMap::new()));
    let ip_arc = Arc::new(ip.clone());

    // console interaktif: stop/list/say/kick/help
    thread::spawn(|| {
        println!("[console] siap — ketik 'help' untuk daftar perintah");
        let stdin = std::io::stdin();
        let mut lock = stdin.lock();
        let mut line = String::new();
        loop {
            line.clear();
            match std::io::BufRead::read_line(&mut lock, &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if !console_command(line.trim()) {
                        break;
                    }
                }
            }
        }
    });

    if let Some(us) = udp {
        let sess = Arc::clone(&state);
        let opk = OpKeyRef {
            pv_key: op.priv_key,
            x: op.pub_x,
            y: op.pub_y,
            fp: op.fp.clone(),
            cert: op.cert.clone(),
        };
        let peer = Arc::clone(&peers);
        thread::spawn(move || {
            println!("[core] thread UDP mulai (port {})", udp_port);
            let mut buf = [0u8; 16384];
            const MAX_UDP_PAYLOAD: usize = 65507; // maksimum UDP payload
            loop {
                match us.recv_from(&mut buf) {
                    Ok((n, src)) => {
                        if n > MAX_UDP_PAYLOAD {
                            eprintln!("[core] UDP paket terlalu besar: {} byte dari {} (ditolak)", n, src);
                            continue;
                        }
                        let data = buf[..n].to_vec();
                        eprintln!("[core] UDP terima {} byte dari {}", n, src);
                        if let Err(e) = udp_packet_raknet_or_dtls(&us, &data, src, &sess, &opk, &peer) {
                            eprintln!("[core] UDP: {}", e);
                        }
                        broadcast_chat(&us, &peer);
                    }
                    Err(e) => {
                        eprintln!("[core] UDP recv error: {} (lanjut)", e);
                        thread::sleep(std::time::Duration::from_millis(50));
                    }
                }
            }
        });
    }

    // console TCP lokal: port TCP + 1 (19133 untuk 19132)
    let tc = port.saturating_add(1);
    thread::spawn(move || console_tcp_loop(tc));

    // DDNS otomatis (bila ddns.conf aktif) — dibaca ulang tiap 2 detik
    let dd = dir.clone();
    thread::spawn(move || ddns_loop(dd));

    // Simpan world secara periodik (Issue #2: persistensi dunia)
    // Setiap 30 detik simpan blok yang diubah ke blocks.dat.
    let save_dir = dir.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(std::time::Duration::from_secs(30));
            if SHUTDOWN.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            // Baca world name terkini dari WORLD (bisa diubah lewat set_active_world)
            let current_world = {
                let w = WORLD.get_or_init(|| std::sync::Mutex::new(WorldInfo {
                    level_name: "Bedrock level".to_string(),
                    seed: 0,
                    gamemode: 0,
                    motd: "Server brs".to_string(),
                    version: "1.26.60".to_string(),
                })).lock().unwrap_or_else(|e| e.into_inner());
                w.level_name.clone()
            };
            world_blocks_save(&save_dir, &current_world);
        }
    });

    // Non-blocking accept agar bisa memeriksa sinyal shutdown secara berkala.
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let mut tick_counter: u64 = 0;
    loop {
        if SHUTDOWN.load(std::sync::atomic::Ordering::SeqCst) {
            println!("[core] sinyal shutdown diterima, berhenti...");
            return Ok(false);
        }
        match listener.accept() {
            Ok((mut stream, _addr)) => {
                let st = Arc::clone(&state);
                let ipc = Arc::clone(&ip_arc);
                let inf = load_info(&dir_path, port, udp_port);
                let opk = OpKeyRef {
                    pv_key: op.priv_key,
                    x: op.pub_x,
                    y: op.pub_y,
                    fp: op.fp.clone(),
                    cert: op.cert.clone(),
                };
                thread::spawn(move || {
                    if let Err(e) = handle_join(&mut stream, &inf, &opk, ipc.as_str(), udp_port, &st) {
                        eprintln!("[core] koneksi: {}", e);
                    }
                });
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(std::time::Duration::from_millis(50));
                tick_counter += 1;
                // Game tick: setiap 20 iterasi (~1 detik) update waktu permainan
                if tick_counter % 20 == 0 {
                    let time_of_day = (tick_counter / 20) % 24000; // Minecraft ticks per day
                    let _ = chat_push(format!("[tick] Waktu permainan: {}", time_of_day));
                }
            }
            Err(e) => {
                eprintln!("[core] accept: {}", e);
                thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
    Ok(true)
}

// referensi kunci operator agar bisa dipindah ke thread
#[derive(Clone)]
pub struct OpKeyRef {
    pub pv_key: [u8; 32],
    pub x: [u8; 32],
    pub y: [u8; 32],
    pub fp: String,
    pub cert: Vec<u8>,
}

fn handle_join(
    stream: &mut std::net::TcpStream,
    info: &CoreInfo,
    op: &OpKeyRef,
    ip: &str,
    udp_port: u16,
    sessions: &Arc<Mutex<HashMap<String, Session>>>,
) -> Result<(), String> {
    use std::io::Write;
    let req = read_http_req(stream)?;
    let path = req.path.clone();
    if req.method == "GET" && (path == "/v1/join" || path.starts_with("/v1/join?")) {
        let body = join_info_json(info);
        stream
            .write_all(&http_response("200 OK", "application/json", body.as_bytes()))
            .map_err(|e| e.to_string())?;
        println!("[core] GET /v1/join -> info server");
        return Ok(());
    }
    if req.method == "POST" && path.starts_with("/v1/join/") {
        let nid = path.trim_start_matches("/v1/join/").split('?').next().unwrap_or("");
        let sdp = String::from_utf8_lossy(&req.body).to_string();
        let offer = parse_offer(&sdp, nid.to_string());
        println!(
            "[core] POST /v1/join/{} -> offer (ufrag {}, {} fingerprint, {} kandidat)",
            nid, offer.ufrag, offer.fingerprints.len(), offer.candidates.len()
        );
        let ufrag = random_ascii(4);
        let pwd = random_ascii(26);
        let canon = canonical_fingerprints(&[("sha-256".to_string(), op.fp.clone())]);
        let ident = identity_envelope(&op.pv_key, &op.x, &op.y, &canon);
        let ip_now = resolve_advertise(ip);
        let answer = make_answer(&offer, &ip_now, udp_port, &ufrag, &pwd, &op.fp, &ident);
        stream
            .write_all(&http_response("200 OK", "application/sdp", answer.as_bytes()))
            .map_err(|e| e.to_string())?;
        println!("[core] jawaban SDP terkirim ({} byte)", answer.len());
        sessions
            .lock()
            .map_err(|e| e.to_string())?
            .insert(nid.to_string(), Session {
            ip: ip.to_string(),
            port: udp_port,
            ufrag: ufrag.clone(),
            pwd: pwd.clone(),
            offer: OfferInfo {
                ufrag: offer.ufrag.clone(),
                pwd: offer.pwd.clone(),
                fingerprints: offer.fingerprints.clone(),
                candidates: offer.candidates.clone(),
                local_ufrag: ufrag.clone(),
                local_pwd: pwd.clone(),
            },
        });
        return Ok(());
    }
    let body = "not found";
    stream
        .write_all(&http_response("404 Not Found", "text/plain", body.as_bytes()))
        .map_err(|e| e.to_string())?;
    Ok(())
}


// ############ SERVER INTI BUATAN SENDIRI (kripto + ICE + DTLS) ############
// kripto buatan sendiri untuk brs: hash, MAC, AEAD, kurva eliptik.
// std only, tanpa crate luar. Dikembangkan di crate uji agar bisa divalidasi.

// ==================== U256 (4 limb, little endian) ====================
#[derive(Clone)]
pub struct U256 {
    pub v: [u64; 4],
}
impl U256 {
    fn zero() -> U256 {
        U256 { v: [0; 4] }
    }
    fn one() -> U256 {
        let mut z = U256::zero();
        z.v[0] = 1;
        z
    }
    fn from_bytes_be(b: &[u8]) -> U256 {
        let mut out = U256::zero();
        // ambil maksimal 32 byte terakhir (DER integer bisa membawa 0 di depan)
        let start = if b.len() > 32 { b.len() - 32 } else { 0 };
        let n = b.len();
        for (i, &x) in b[start..].iter().enumerate() {
            let idx = (n - 1) - (start + i);
            out.v[idx / 8] |= (x as u64) << ((idx % 8) * 8);
        }
        out
    }
    fn to_bytes_be(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for i in 0..4 {
            let l = self.v[i].to_le_bytes();
            for j in 0..8 {
                out[31 - (i * 8 + j)] = l[j];
            }
        }
        out
    }
    fn is_zero(&self) -> bool {
        self.v.iter().all(|&x| x == 0)
    }
    fn cmp(&self, o: &U256) -> i32 {
        for i in (0..4).rev() {
            if self.v[i] != o.v[i] {
                return if self.v[i] < o.v[i] { -1 } else { 1 };
            }
        }
        0
    }
    // a + b
    fn add(&self, o: &U256) -> U256 {
        let mut out = U256::zero();
        let mut carry = 0u128;
        for i in 0..4 {
            let s = self.v[i] as u128 + o.v[i] as u128 + carry;
            out.v[i] = s as u64;
            carry = s >> 64;
        }
        out
    }
    // a - b (asumsi a >= b)
    fn sub(&self, o: &U256) -> U256 {
        let mut out = U256::zero();
        let mut borrow = 0i128;
        for i in 0..4 {
            let d = self.v[i] as i128 - o.v[i] as i128 - borrow;
            if d < 0 {
                out.v[i] = (d + (1i128 << 64)) as u64;
                borrow = 1;
            } else {
                out.v[i] = d as u64;
                borrow = 0;
            }
        }
        out
    }
    fn mul(&self, o: &U256) -> [u64; 8] {
        let mut r = [0u64; 8];
        for i in 0..4 {
            let mut carry = 0u128;
            for j in 0..4 {
                let k = i + j;
                let cur = r[k] as u128 + (self.v[i] as u128) * (o.v[j] as u128) + carry;
                r[k] = cur as u64;
                carry = cur >> 64;
            }
            let mut k = i + 4;
            while carry > 0 {
                let cur = r[k] as u128 + carry;
                r[k] = cur as u64;
                carry = cur >> 64;
                k += 1;
            }
        }
        r
    }
    // perkalian lalu reduksi mod m
    fn mulmod(&self, o: &U256, m: &U256) -> U256 {
        let prod = self.mul(o);
        reduce512(&prod, m)
    }
    fn bits(&self) -> usize {
        for i in (0..4).rev() {
            if self.v[i] != 0 {
                return i * 64 + (64 - self.v[i].leading_zeros() as usize);
            }
        }
        0
    }
    fn bit(&self, i: usize) -> bool {
        let l = i / 64;
        if l >= 4 {
            return false;
        }
        (self.v[l] >> (i % 64)) & 1 == 1
    }
    // self mod m (m: 256 bit)
    fn rmod(&self, m: &U256) -> U256 {
        let mut buf = [0u64; 8];
        for i in 0..4 {
            buf[i] = self.v[i];
        }
        reduce512(&buf, m)
    }
}

// reduksi biner: a mod m, a 512 bit (8 limb). Iterasi bit dari MSB ke LSB.

fn reduce512(a: &[u64; 8], m: &U256) -> U256 {
        let mm = [m.v[0], m.v[1], m.v[2], m.v[3], 0, 0, 0, 0];
    let mut r = [0u64; 8];
    for i in (0..8).rev() {
        for b in (0..64).rev() {
            let bit = (a[i] >> b) & 1;
            // r = (r << 1) | bit
            let mut carry = 0u64;
            for k in 0..8 {
                let v = r[k];
                r[k] = (v << 1) | carry;
                carry = v >> 63;
            }
            r[0] |= bit;
            if cmp8(&r, &mm) >= 0 {
                let mut borrow = 0i128;
                for k in 0..8 {
                    let d = r[k] as i128 - mm[k] as i128 - borrow;
                    if d < 0 {
                        r[k] = (d + (1i128 << 64)) as u64;
                        borrow = 1;
                    } else {
                        r[k] = d as u64;
                        borrow = 0;
                    }
                }
            }
        }
    }
    U256 {
        v: [r[0], r[1], r[2], r[3]],
    }
}

fn cmp8(a: &[u64; 8], b: &[u64; 8]) -> i32 {
    for i in (0..8).rev() {
        if a[i] != b[i] {
            return if a[i] < b[i] { -1 } else { 1 };
        }
    }
    0
}

fn addmod(a: &U256, b: &U256, m: &U256) -> U256 {
    // a+b dalam 5 limb (a,b < m -> a+b < 2m)
    let mut r = [0u64; 5];
    let mut carry = 0u128;
    for i in 0..4 {
        let s = a.v[i] as u128 + b.v[i] as u128 + carry;
        r[i] = s as u64;
        carry = s >> 64;
    }
    r[4] = carry as u64;
    if r[4] == 0 {
        let t = U256 { v: [r[0], r[1], r[2], r[3]] };
        if t.cmp(m) < 0 {
            t
        } else {
            t.sub(m)
        }
    } else {
        // melewati 2^256: hasil = a+b-m (karena a+b >= 2^256 > m)
        let mut o = [0u64; 5];
        let mut borrow = 0i128;
        for i in 0..5 {
            let bb = if i < 4 { m.v[i] as i128 } else { 0 };
            let d = r[i] as i128 - bb - borrow;
            if d < 0 {
                o[i] = (d + (1i128 << 64)) as u64;
                borrow = 1;
            } else {
                o[i] = d as u64;
                borrow = 0;
            }
        }
        U256 { v: [o[0], o[1], o[2], o[3]] }
    }
}

fn submod(a: &U256, b: &U256, m: &U256) -> U256 {
    if a.cmp(b) >= 0 {
        let d = a.sub(b);
        if d.cmp(m) < 0 {
            d
        } else {
            d.rmod(m)
        }
    } else {
        // a + m - b lewat 5 limb (hindari overflow)
        let mut r = [0u64; 5];
        let mut carry = 0u128;
        for i in 0..4 {
            let s = a.v[i] as u128 + m.v[i] as u128 + carry;
            r[i] = s as u64;
            carry = s >> 64;
        }
        r[4] = carry as u64;
        let mut borrow = 0i128;
        for i in 0..5 {
            let bb = if i < 4 { b.v[i] as i128 } else { 0 };
            let d = r[i] as i128 - bb - borrow;
            if d < 0 {
                r[i] = (d + (1i128 << 64)) as u64;
                borrow = 1;
            } else {
                r[i] = d as u64;
                borrow = 0;
            }
        }
        U256 { v: [r[0], r[1], r[2], r[3]] }
    }
}
fn mulmod(a: &U256, b: &U256, m: &U256) -> U256 {
    a.mulmod(b, m)
}
fn powmod(a: &U256, e: &U256, m: &U256) -> U256 {
    let mut r = U256::one();
    let mut base = a.rmod(m);
    for i in 0..e.bits() {
        if e.bit(i) {
            r = r.mulmod(&base, m);
        }
        base = base.mulmod(&base, m);
    }
    r
}

// invers modular via Fermat: a^(m-2) mod m
fn invmod(a: &U256, m: &U256) -> U256 {
    let mut e = m.sub(&U256::from_u64(2));
    e = e.rmod(m);
    let mut r = U256::one();
    let mut base = a.rmod(m);
    let n = e.bits();
    for i in 0..n {
        if e.bit(i) {
            r = r.mulmod(&base, m);
        }
        base = base.mulmod(&base, m);
    }
    r
}

impl U256 {
    fn from_u64(x: u64) -> U256 {
        let mut z = U256::zero();
        z.v[0] = x;
        z
    }
    fn from_hex(s: &str) -> U256 {
        let mut b = vec![];
        let mut i = 0;
        while i < s.len() {
            b.push(u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0));
            i += 2;
        }
        U256::from_bytes_be(&b)
    }
}

// ==================== SHA-256 ====================
const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for blk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] =
                u32::from_be_bytes([blk[i * 4], blk[i * 4 + 1], blk[i * 4 + 2], blk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let mj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(mj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

// ==================== HMAC / HKDF ====================
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = [0u8; 64];
    let mut outer = [0u8; 64];
    for i in 0..64 {
        inner[i] = k[i] ^ 0x36;
        outer[i] = k[i] ^ 0x5c;
    }
    let mut m1 = inner.to_vec();
    m1.extend_from_slice(msg);
    let ih = sha256(&m1).to_vec();
    let mut m2 = outer.to_vec();
    m2.extend_from_slice(&ih);
    sha256(&m2)
}

pub fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8], n: usize) -> Vec<u8> {
    let prk = hmac_sha256(salt, ikm);
    let mut out = vec![];
    let mut t: Vec<u8> = vec![];
    let mut i: u8 = 1;
    while out.len() < n {
        let mut m = t.clone();
        m.extend_from_slice(info);
        m.push(i);
        t = hmac_sha256(&prk, &m).to_vec();
        out.extend_from_slice(&t);
        i += 1;
    }
    out.truncate(n);
    out
}

// TLS 1.2 PRF (P_SHA256)
pub fn tls_prf(secret: &[u8], label: &str, seed: &[u8], n: usize) -> Vec<u8> {
    let mut seed_all = label.as_bytes().to_vec();
    seed_all.extend_from_slice(seed);
    let mut out = vec![];
    let mut a = seed_all.clone();
    while out.len() < n {
        a = hmac_sha256(secret, &a).to_vec();
        let mut m = a.clone();
        m.extend_from_slice(&seed_all);
        out.extend_from_slice(&hmac_sha256(secret, &m));
    }
    out.truncate(n);
    out
}

// ==================== AES-128 + GCM ====================
fn aes_rotl8(x: u8) -> u8 {
    (x << 1) | (x >> 7)
}
fn mul2(x: u8) -> u8 {
    if x & 0x80 != 0 {
        (x << 1) ^ 0x1b
    } else {
        x << 1
    }
}
fn mul3(x: u8) -> u8 {
    mul2(x) ^ x
}
fn sboxes() -> ([u8; 256], [u8; 256]) {
    let mut exp = [0u8; 256];
    let mut log = [0u8; 256];
    let mut x: u8 = 1;
    for i in 0..255 {
        exp[i] = x;
        log[x as usize] = i as u8;
        let m2 = if x & 0x80 != 0 { (x << 1) ^ 0x1b } else { x << 1 };
        x = m2 ^ x;
    }
    let mut sb = [0u8; 256];
    let mut isb = [0u8; 256];
    for i in 0..256u16 {
        let b = if i == 0 {
            0u8
        } else {
            exp[(255usize.wrapping_sub(log[i as usize] as usize)) % 255]
        };
        let mut s = b ^ 0x63;
        let mut r = b;
        for _ in 0..4 {
            r = aes_rotl8(r);
            s ^= r;
        }
        sb[i as usize] = s;
        let mut inv = 0u8;
        let mut r2 = s;
        for _ in 0..4 {
            r2 = aes_rotl8(r2);
            inv ^= r2;
        }
        inv ^= 0x05;
        let b2 = if inv == 0 {
            0u8
        } else {
            exp[(255usize.wrapping_sub(log[inv as usize] as usize)) % 255]
        };
        isb[s as usize] = b2;
    }
    (sb, isb)
}

struct Aes {
    rk: [[u8; 16]; 11],
    sb: [u8; 256],
}
impl Aes {
    fn new(key: &[u8; 16]) -> Aes {
        let (sb, _isb) = sboxes();
        let mut words = [[0u8; 4]; 44];
        for i in 0..4 {
            words[i].copy_from_slice(&key[i * 4..i * 4 + 4]);
        }
        let rcon: [u8; 10] = [
            0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1b, 0x36,
        ];
        for i in 4..44 {
            let mut t = words[i - 1];
            if i % 4 == 0 {
                let tmp = [t[1], t[2], t[3], t[0]];
                t = [
                    sb[tmp[0] as usize] ^ rcon[i / 4 - 1],
                    sb[tmp[1] as usize],
                    sb[tmp[2] as usize],
                    sb[tmp[3] as usize],
                ];
            }
            for j in 0..4 {
                words[i][j] = words[i - 4][j] ^ t[j];
            }
        }
        let mut rk = [[0u8; 16]; 11];
        for r in 0..11 {
            for c in 0..4 {
                for b in 0..4 {
                    rk[r][c * 4 + b] = words[r * 4 + c][b];
                }
            }
        }
        Aes { rk, sb }
    }
    fn encrypt_block(&self, blk: &[u8; 16]) -> [u8; 16] {
        let sb = &self.sb;
        let mut s = [0u8; 16];
        for i in 0..16 {
            s[i] = blk[i] ^ self.rk[0][i];
        }
        for r in 1..10 {
            for i in 0..16 {
                s[i] = sb[s[i] as usize];
            }
            let mut t = [0u8; 16];
            for c in 0..4 {
                for r2 in 0..4 {
                    t[c * 4 + r2] = s[((c + r2) % 4) * 4 + r2];
                }
            }
            s = t;
            for c in 0..4 {
                let a = [s[c * 4], s[c * 4 + 1], s[c * 4 + 2], s[c * 4 + 3]];
                s[c * 4] = mul2(a[0]) ^ mul3(a[1]) ^ a[2] ^ a[3];
                s[c * 4 + 1] = a[0] ^ mul2(a[1]) ^ mul3(a[2]) ^ a[3];
                s[c * 4 + 2] = a[0] ^ a[1] ^ mul2(a[2]) ^ mul3(a[3]);
                s[c * 4 + 3] = mul3(a[0]) ^ a[1] ^ a[2] ^ mul2(a[3]);
            }
            for i in 0..16 {
                s[i] ^= self.rk[r][i];
            }
        }
        for i in 0..16 {
            s[i] = sb[s[i] as usize];
        }
        let mut t = [0u8; 16];
        for c in 0..4 {
            for r2 in 0..4 {
                t[c * 4 + r2] = s[((c + r2) % 4) * 4 + r2];
            }
        }
        s = t;
        for i in 0..16 {
            s[i] ^= self.rk[10][i];
        }
        s
    }
}

// GF(2^128) dengan reduksi x^128+x^7+x^2+x+1 (GCM). Iterasi dari bit 0 (MSB banyak dipakai
// untuk pergeseran kanan oleh SP 800-38D, namun implementasi bit-wise dari LSB lebih
// cocok dengan arah berikut: V dimulai dari y dan digeser KIRI setiap langkah.
fn gf_mul(x: u128, y: u128) -> u128 {
    let mut z = 0u128;
    let mut v = y;
    for i in 0..128 {
        // uji bit ke-i DARI YANG TERKIRI (LSB) untuk x
        if (x >> i) & 1 == 1 {
            z ^= v;
        }
        // pergeseran kiri: kalau MSB ter-set, kurangi dengan polinomial
        let msb = v >> 127;
        v <<= 1;
        if msb == 1 {
            v ^= 0xe1;
        }
    }
    z
}

// GCM dengan IV 12 byte. GCM_SEAL -> (ct, tag). GCM_OPEN -> plaintext.
pub fn gcm_seal(key: &[u8; 16], iv: &[u8], aad: &[u8], pt: &[u8]) -> (Vec<u8>, [u8; 16]) {
    let aes = Aes::new(key);
    let h = u128::from_be_bytes(aes.encrypt_block(&[0u8; 16]));
    let mut j0 = [0u8; 16];
    j0[..12].copy_from_slice(&iv[..12]);
    j0[15] = 1;
    let mut ct = vec![0u8; pt.len()];
    let base = u128::from_be_bytes(j0);
    for (i, chunk) in pt.chunks(16).enumerate() {
        let pad = aes.encrypt_block(&base.wrapping_add(i as u128 + 1).to_be_bytes());
        for j in 0..chunk.len() {
            ct[i * 16 + j] = chunk[j] ^ pad[j];
        }
    }
    let mut y = 0u128;
    let mut feed = |data: &[u8]| {
        let mut i = 0;
        while i < data.len() {
            let n = (data.len() - i).min(16);
            let mut blk = [0u8; 16];
            blk[..n].copy_from_slice(&data[i..i + n]);
            y = gf_mul(y ^ u128::from_be_bytes(blk), h);
            i += 16;
        }
    };
    feed(aad);
    feed(&ct);
    let mut lenblk = [0u8; 16];
    lenblk[..8].copy_from_slice(&((aad.len() as u64) * 8).to_be_bytes());
    lenblk[8..].copy_from_slice(&((pt.len() as u64) * 8).to_be_bytes());
    feed(&lenblk);
    let ek = aes.encrypt_block(&j0);
    (ct, (y ^ u128::from_be_bytes(ek)).to_be_bytes())
}

// Dekripsi + verifikasi tag. GHASH harus dihitung atas CIPHERTEXT asli,
// bukan atas hasil dekripsi (itu beda dari cara kerja seal).
pub fn gcm_open(key: &[u8; 16], iv: &[u8], aad: &[u8], ct: &[u8], tag: &[u8; 16]) -> Option<Vec<u8>> {
    let aes = Aes::new(key);
    let h = u128::from_be_bytes(aes.encrypt_block(&[0u8; 16]));
    let mut j0 = [0u8; 16];
    j0[..12].copy_from_slice(&iv[..12]);
    j0[15] = 1;
    let base = u128::from_be_bytes(j0);
    // 1) dekripsi CTR dari C0
    let mut pt = vec![0u8; ct.len()];
    for (i, chunk) in ct.chunks(16).enumerate() {
        let pad = aes.encrypt_block(&base.wrapping_add(i as u128 + 1).to_be_bytes());
        for j in 0..chunk.len() {
            pt[i * 16 + j] = chunk[j] ^ pad[j];
        }
    }
    // 2) GHASH atas aad || ct || len
    let mut y = 0u128;
    let mut feed = |data: &[u8]| {
        let mut i = 0;
        while i < data.len() {
            let n = (data.len() - i).min(16);
            let mut blk = [0u8; 16];
            blk[..n].copy_from_slice(&data[i..i + n]);
            y = gf_mul(y ^ u128::from_be_bytes(blk), h);
            i += 16;
        }
    };
    feed(aad);
    feed(ct);
    let mut lenblk = [0u8; 16];
    lenblk[..8].copy_from_slice(&((aad.len() as u64) * 8).to_be_bytes());
    lenblk[8..].copy_from_slice(&((ct.len() as u64) * 8).to_be_bytes());
    feed(&lenblk);
    let ek = aes.encrypt_block(&j0);
    let tag2 = y ^ u128::from_be_bytes(ek);
    if tag2.to_be_bytes() != *tag {
        return None;
    }
    Some(pt)
}

fn hex(b: &[u8]) -> String {
    let mut s = String::new();
    for x in b {
        s.push_str(&format!("{:02x}", x));
    }
    s
}

pub fn hexs(b: &[u8]) -> String {
    let mut s = String::new();
    for x in b {
        s.push_str(&format!("{:02x}", x));
    }
    s
}

// ==================== P-256 ====================
struct Curve {
    p: U256,
    n: U256,
}
fn p256() -> Curve {
    Curve {
        p: U256::from_hex("ffffffff00000001000000000000000000000000ffffffffffffffffffffffff"),
        n: U256::from_hex("ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551"),
    }
}
fn g_xy() -> (U256, U256) {
    (
        U256::from_hex("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296"),
        U256::from_hex("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5"),
    )
}
// titik Jacobi P-256: (X:Z) -> x = X/Z^2, y = Y/Z^3 ; z = 0 tak hingga
#[derive(Clone)]
struct Jac {
    x: U256,
    y: U256,
    z: U256,
}
fn jac_inf() -> Jac {
    Jac { x: U256::zero(), y: U256::one(), z: U256::zero() }
}

fn p256_double(c: &Curve, pt: &Jac) -> Jac {
    if pt.z.is_zero() || pt.y.is_zero() {
        return jac_inf();
    }
    let a = mulmod(&pt.x, &pt.x, &c.p); // X^2
    let bb = mulmod(&pt.y, &pt.y, &c.p); // Y^2
    let cc = mulmod(&bb, &bb, &c.p); // Y^4
    // a = -3 : E = 3*(X-Z^2)*(X+Z^2)
    let z2 = mulmod(&pt.z, &pt.z, &c.p);
    let e = mulmod(&mulmod(&submod(&pt.x, &z2, &c.p), &addmod(&pt.x, &z2, &c.p), &c.p), &U256::from_u64(3), &c.p);
    let f = mulmod(&e, &e, &c.p);
    // t = (X+Y^2)^2 - X^2 - Y^4  = 2*X*Y^2
    let xbyc = addmod(&pt.x, &bb, &c.p);
    let t = submod(&submod(&mulmod(&xbyc, &xbyc, &c.p), &a, &c.p), &cc, &c.p);
    let d = mulmod(&U256::from_u64(2), &t, &c.p); // D = 2*((X+B)^2 - A - C)
    let x3 = submod(&submod(&f, &d, &c.p), &d, &c.p);
    let c8 = mulmod(&U256::from_u64(8), &cc, &c.p);
    let y3 = submod(&mulmod(&e, &submod(&d, &x3, &c.p), &c.p), &c8, &c.p);
    let z3 = mulmod(&mulmod(&pt.y, &pt.z, &c.p), &U256::from_u64(2), &c.p);
    Jac { x: x3, y: y3, z: z3 }
}

fn p256_add(c: &Curve, p1: &Jac, p2: &Jac) -> Jac {
    if p1.z.is_zero() {
        return p2.clone();
    }
    if p2.z.is_zero() {
        return p1.clone();
    }
    let z1z1 = mulmod(&p1.z, &p1.z, &c.p);
    let z2z2 = mulmod(&p2.z, &p2.z, &c.p);
    let u1 = mulmod(&p1.x, &z2z2, &c.p);
    let u2 = mulmod(&p2.x, &z1z1, &c.p);
    let s1 = mulmod(&mulmod(&p1.y, &p2.z, &c.p), &z2z2, &c.p);
    let s2 = mulmod(&mulmod(&p2.y, &p1.z, &c.p), &z1z1, &c.p);
    if u1.cmp(&u2) == 0 {
        if s1.cmp(&s2) != 0 {
            return jac_inf();
        }
        return p256_double(c, p1);
    }
    let h = submod(&u2, &u1, &c.p);
    let r = submod(&s2, &s1, &c.p);
    let hh = mulmod(&h, &h, &c.p);
    let hhh = mulmod(&hh, &h, &c.p);
    let u1hh = mulmod(&u1, &hh, &c.p);
    let x3 = submod(&submod(&mulmod(&r, &r, &c.p), &hhh, &c.p), &u1hh, &c.p);
    let x3 = submod(&x3, &u1hh, &c.p);
    let y3 = submod(&mulmod(&r, &submod(&u1hh, &x3, &c.p), &c.p), &mulmod(&s1, &hhh, &c.p), &c.p);
    let z3 = mulmod(&mulmod(&h, &p1.z, &c.p), &p2.z, &c.p);
    Jac { x: x3, y: y3, z: z3 }
}

fn p256_affine(c: &Curve, pt: &Jac) -> Option<(U256, U256)> {
    if pt.z.is_zero() {
        return None;
    }
    let zi = invmod(&pt.z, &c.p);
    let zi2 = mulmod(&zi, &zi, &c.p);
    let zi3 = mulmod(&zi2, &zi, &c.p);
    Some((mulmod(&pt.x, &zi2, &c.p), mulmod(&pt.y, &zi3, &c.p)))
}

fn p256_mul(c: &Curve, k: &U256, pt: &Jac) -> Jac {
    let mut r = jac_inf();
    for i in (0..k.bits()).rev() {
        r = p256_double(c, &r);
        if k.bit(i) {
            r = p256_add(c, &r, pt);
        }
    }
    r
}

pub fn p256_pubkey(d: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
    let c = p256();
    let (gx, gy) = g_xy();
    let g = Jac { x: gx, y: gy, z: U256::one() };
    let mut k = U256::from_bytes_be(d).rmod(&c.n);
    if k.is_zero() {
        k = U256::one();
    }
    let pt = p256_mul(&c, &k, &g);
    let (x, y) = p256_affine(&c, &pt).unwrap();
    (x.to_bytes_be(), y.to_bytes_be())
}

// ECDSA P-256, hash >= 32 byte
pub fn p256_sign(d: &[u8; 32], h: &[u8], k: &U256) -> Option<(Vec<u8>, Vec<u8>)> {
    let c = p256();
    let (gx, gy) = g_xy();
    let g = Jac { x: gx, y: gy, z: U256::one() };
    let kk = k.rmod(&c.n);
    if kk.is_zero() {
        return None;
    }
    let pt = p256_mul(&c, &kk, &g);
    let (x, _) = p256_affine(&c, &pt)?;
    let r = x.rmod(&c.n);
    if r.is_zero() {
        return None;
    }
    let z = U256::from_bytes_be(&h[h.len() - 32..]);
    let dd = U256::from_bytes_be(d);
    let rd = mulmod(&r, &dd, &c.n);
    let num = addmod(&z, &rd, &c.n);
    let kinv = invmod(&kk, &c.n);
    let s = mulmod(&num, &kinv, &c.n);
    if s.is_zero() {
        return None;
    }
    Some((r.to_bytes_be().to_vec(), s.to_bytes_be().to_vec()))
}

pub fn p256_verify(qx: &[u8; 32], qy: &[u8; 32], h: &[u8], r: &[u8], s: &[u8]) -> bool {
    let c = p256();
    let (gx, gy) = g_xy();
    let g = Jac { x: gx, y: gy, z: U256::one() };
    if r.is_empty() || s.is_empty() {
        return false;
    }
    let rr = U256::from_bytes_be(r);
    let ss = U256::from_bytes_be(s);
    if rr.cmp(&c.n) >= 0 || ss.cmp(&c.n) >= 0 || rr.is_zero() || ss.is_zero() {
        return false;
    }
    let w = invmod(&ss, &c.n);
    let z = U256::from_bytes_be(&h[h.len() - 32..]);
    let u1 = mulmod(&z, &w, &c.n);
    let u2 = mulmod(&rr, &w, &c.n);
    let pt = p256_add(
        &c,
        &p256_mul(&c, &u1, &g),
        &p256_mul(
            &c,
            &u2,
            &Jac { x: U256::from_bytes_be(qx), y: U256::from_bytes_be(qy), z: U256::one() },
        ),
    );
    if pt.z.is_zero() {
        return false;
    }
    let (x, _) = p256_affine(&c, &pt).unwrap();
    x.rmod(&c.n).cmp(&rr) == 0
}

pub fn p256_ecdh(d: &[u8; 32], qx: &[u8], qy: &[u8]) -> Vec<u8> {
    let c = p256();
    let pt = p256_mul(
        &c,
        &U256::from_bytes_be(d),
        &Jac { x: U256::from_bytes_be(qx), y: U256::from_bytes_be(qy), z: U256::one() },
    );
    match p256_affine(&c, &pt) {
        Some((x, _)) => x.to_bytes_be().to_vec(),
        None => vec![0u8; 32],
    }
}

// ==================== X25519 (RFC 7748) ====================
// x25519(a24): ladder Montgomery. rumus sendiri:
//   doubling:   X2 = (X^2-Z^2)^2 ; Z2 = 4XZ*(X^2 + A*X*Z + Z^2)
//   dadd(P,Q,D): X = Z_D*(m1+m2)^2 ; Z = X_D*(m1-m2)^2
//     m1 = (X_P-Z_P)(X_Q+Z_P) ; m2 = (X_P+Z_P)(X_Q-Z_P)
// p = 2^255 - 19 dibangun dari ekspresi agar tidak salah ketik
fn p25519() -> U256 {
    let mut b = [0xffu8; 32];
    b[0] = 0x7f;
    b[31] = 0xed;
    let p = U256::from_bytes_be(&b);
    assert!(!p.is_zero());
    p
}
pub fn x25519(scalar: &[u8; 32], u_le: &[u8; 32]) -> [u8; 32] {
    let p = p25519();

    let mut e = scalar.clone();
    e[0] &= 248;
    e[31] &= 127;
    e[31] |= 64;

    let mut ub = *u_le;
    ub[31] &= 0x7f;
    let mut rb = ub;
    rb.reverse();
    let x1 = U256::from_bytes_be(&rb).rmod(&p);

    let one = U256::one();
    let zero = U256::zero();
    let (mut x2, mut z2) = (one.clone(), zero);
    let (mut x3, mut z3) = (x1.clone(), one);
    let mut swap = 0u32;

    for t in (0..255).rev() {
        let kt = (e[t / 8] >> (t % 8)) & 1;
        swap ^= kt as u32;
        if swap == 1 {
            std::mem::swap(&mut x2, &mut x3);
            std::mem::swap(&mut z2, &mut z3);
        }
        swap = kt as u32;

        let aa = addmod(&x2, &z2, &p);
        let aa = mulmod(&aa, &aa, &p); // (X+Z)^2
        let bb = submod(&x2, &z2, &p);
        let bb = mulmod(&bb, &bb, &p); // (X-Z)^2
        let d = submod(&aa, &bb, &p); // 4*X*Z
        // z2' = D*(BB + (A+2)/4 * D)  dengan a24 = (A+2)/4 => BB + a24*D
        let t1 = mulmod(&U256::from_u64(121665), &d, &p);
        let f = addmod(&aa, &t1, &p); // E = AA + a24*D
        let z2n = mulmod(&d, &f, &p);
        let x2n = mulmod(&aa, &bb, &p);

        // dadd: P=(x2,z2), Q=(x3,z3), perbedaan tetap = (x1:1)
        let m1 = mulmod(&submod(&x2, &z2, &p), &addmod(&x3, &z2, &p), &p);
        let m2 = mulmod(&addmod(&x2, &z2, &p), &submod(&x3, &z2, &p), &p);
        let num = mulmod(&addmod(&m1, &m2, &p), &addmod(&m1, &m2, &p), &p);
        let dif = mulmod(&submod(&m1, &m2, &p), &submod(&m1, &m2, &p), &p);
        let x3n = num;
        let z3n = mulmod(&x1, &dif, &p);

        x2 = x2n;
        z2 = z2n;
        x3 = x3n;
        z3 = z3n;
    }
    let zi = invmod(&z2, &p);
    let out = mulmod(&x2, &zi, &p);
    let mut bytes = out.to_bytes_be();
    bytes.reverse();
    bytes
}

// ==================== base64 ====================
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::new();
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(B64[(n >> 6) as usize & 63] as char);
        out.push(B64[n as usize & 63] as char);
    }
    let pad = (3 - data.len() % 3) % 3;
    for _ in 0..pad {
        out.pop();
    }
    for _ in 0..pad {
        out.push('=');
    }
    out
}
pub fn base64_decode(s: &str) -> Vec<u8> {
    let mut inv = [255u8; 256];
    for (i, b) in B64.iter().enumerate() {
        inv[*b as usize] = i as u8;
    }
    let mut out = vec![];
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        if c == b'=' || c == b'\n' || c == b'\r' {
            continue;
        }
        let v = inv[c as usize];
        if v == 255 {
            continue;
        }
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    out
}
pub fn b64url_encode(data: &[u8]) -> String {
    base64_encode(data).replace('+', "-").replace('/', "_").replace('=', "")
}
pub fn b64url_decode(s: &str) -> Vec<u8> {
    // base64url tanpa padding: bit sisa di akhir dibuang
    let mut inv = [255u8; 256];
    for (i, b) in B64.iter().enumerate() {
        inv[*b as usize] = i as u8;
    }
    let mut out = vec![];
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let c = match c {
            b'-' => b'+',
            b'_' => b'/',
            b'=' => break,
            other => other,
        };
        let v = inv[c as usize];
        if v == 255 {
            continue;
        }
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    out
}

// bagian 2: DER, X.509, JWT/JWS, fingerprint, HTTP date (buatan sendiri)

fn der_len(n: usize, out: &mut Vec<u8>) {
    if n < 0x80 {
        out.push(n as u8);
    } else {
        let nb = n.to_be_bytes();
        let mut i = 0;
        while i < nb.len() && nb[i] == 0 {
            i += 1;
        }
        out.push(0x80 | (nb.len() - i) as u8);
        out.extend_from_slice(&nb[i..]);
    }
}
fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut o = vec![tag];
    der_len(body.len(), &mut o);
    o.extend_from_slice(body);
    o
}
fn seq(items: &[Vec<u8>]) -> Vec<u8> {
    let mut body = vec![];
    for it in items {
        body.extend_from_slice(it);
    }
    tlv(0x30, &body)
}
fn oid_der(oid: &[u32]) -> Vec<u8> {
    let mut body: Vec<u8> = vec![];
    body.push(((oid[0] * 40 + oid[1]) & 0xff) as u8);
    for &c in &oid[2..] {
        let mut v = c;
        if v < 0x80 {
            body.push(v as u8);
        } else {
            let mut tmp: Vec<u8> = vec![];
            tmp.push((v & 0x7f) as u8);
            v >>= 7;
            while v > 0 {
                tmp.push(((v & 0x7f) as u8) | 0x80);
                v >>= 7;
            }
            tmp.reverse();
            body.extend_from_slice(&tmp);
        }
    }
    tlv(0x06, &body)
}
fn int_der(v: &[u8]) -> Vec<u8> {
    let mut b = v.to_vec();
    while b.len() > 1 && b[0] == 0 {
        b.remove(0);
    }
    if !b.is_empty() && b[0] & 0x80 != 0 {
        b.insert(0, 0);
    }
    tlv(0x02, &b)
}
fn utf8_der(s: &str) -> Vec<u8> {
    tlv(0x0c, s.as_bytes())
}
fn json_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            _ => o.push(c),
        }
    }
    o
}

// kalender dari unix seconds
fn civil_from_unix(t: u64) -> (u64, u64, u64, u64, u64, u64) {
    let days = t / 86400;
    let secs = t % 86400;
    let (h, mi, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    let mut y = 1970u64;
    let mut d = days;
    loop {
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let dy = if leap { 366 } else { 365 };
        if d < dy {
            break;
        }
        d -= dy;
        y += 1;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let months = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut mo = 0usize;
    while mo < 12 && d >= months[mo] {
        d -= months[mo];
        mo += 1;
    }
    (y, mo as u64 + 1, d + 1, h, mi, s)
}
fn utctime(t: u64) -> Vec<u8> {
    let (y, mo, d, h, mi, s) = civil_from_unix(t);
    format!("{:02}{:02}{:02}{:02}{:02}{:02}Z", y % 100, mo, d, h, mi, s).into_bytes()
}

const OID_EC_SIG256: [u32; 7] = [1, 2, 840, 10045, 4, 3, 2];
const OID_EC_PUBKEY: [u32; 6] = [1, 2, 840, 10045, 2, 1];
const OID_EC_P256: [u32; 7] = [1, 2, 840, 10045, 3, 1, 7];
const OID_CN: [u32; 4] = [2, 5, 4, 3];

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn p256_sign_hash(pv: &[u8; 32], h: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
    // k deterministik dari privat+hash (cukup untuk server sendiri)
    let mut seed = pv.to_vec();
    seed.extend_from_slice(h);
    let k_bytes = sha256(&seed);
    let k = U256::from_bytes_be(&k_bytes);
    let (r, s) = p256_sign(pv, h, &k).expect("sign");
    let mut ra = [0u8; 32];
    ra.copy_from_slice(&r);
    let mut sb = [0u8; 32];
    sb.copy_from_slice(&s);
    (ra, sb)
}

// sertifikat X.509 ECDSA P-256 self-signed (DER)
pub fn make_cert(pv: &[u8; 32], pub_x: &[u8; 32], pub_y: &[u8; 32], from: u64, to: u64) -> Vec<u8> {
    let sig_alg = seq(&[oid_der(&OID_EC_SIG256)]);
    let serial = int_der(&[1]);
    let atv = seq(&[oid_der(&OID_CN), utf8_der("brs-server")]);
    let name = seq(&[tlv(0x31, &seq(&[atv]))]);
    let validity = seq(&[tlv(0x17, &utctime(from)), tlv(0x17, &utctime(to))]);
    let mut ecp = vec![0x04u8];
    ecp.extend_from_slice(pub_x);
    ecp.extend_from_slice(pub_y);
    let octet = tlv(0x04, &ecp);
    let mut bit_body = vec![0u8];
    bit_body.extend_from_slice(&octet);
    let spki = seq(&[
        seq(&[oid_der(&OID_EC_PUBKEY), oid_der(&OID_EC_P256)]),
        tlv(0x03, &bit_body),
    ]);
    let version = tlv(0xa0, &int_der(&[2]));
    let tbs = seq(&[
        version,
        serial,
        sig_alg.clone(),
        name.clone(),
        validity,
        name,
        spki,
    ]);
    let (r, s) = p256_sign_hash(pv, &sha256(&tbs));
    let mut bit_body_sig = vec![0u8];
    bit_body_sig.extend_from_slice(&seq(&[int_der(&r), int_der(&s)]));
    seq(&[tbs, sig_alg, tlv(0x03, &bit_body_sig)])
}

pub fn jwk_pub(x: &[u8], y: &[u8]) -> String {
    format!(
        "{{\"kty\":\"EC\",\"crv\":\"P-256\",\"x\":\"{}\",\"y\":\"{}\"}}",
        b64url_encode(x),
        b64url_encode(y)
    )
}
pub fn jwt_selfsigned(pv: &[u8; 32], x: &[u8], y: &[u8], iss: &str) -> String {
    let header = b64url_encode(b"{\"alg\":\"ES256\",\"typ\":\"JWT\"}");
    let now = now_secs();
    let claims = format!(
        "{{\"iss\":\"{}\",\"sub\":\"{}\",\"iat\":{},\"exp\":{},\"cpk\":{}}}",
        iss,
        iss,
        now,
        now + 3650 * 86400,
        jwk_pub(x, y)
    );
    let payload = b64url_encode(claims.as_bytes());
    let input = format!("{}.{}", header, payload);
    let (r, s) = p256_sign_hash(pv, &sha256(input.as_bytes()));
    let mut sig = r.to_vec();
    sig.extend_from_slice(&s);
    format!("{}.{}", input, b64url_encode(&sig))
}
pub fn jws_detached(pv: &[u8; 32], payload: &str) -> String {
    let header = b64url_encode(b"{\"alg\":\"ES256\"}");
    let input = format!("{}.{}", header, b64url_encode(payload.as_bytes()));
    let (r, s) = p256_sign_hash(pv, &sha256(input.as_bytes()));
    let mut sig = r.to_vec();
    sig.extend_from_slice(&s);
    format!("{}..{}", header, b64url_encode(&sig))
}
pub fn canonical_fingerprints(fps: &[(String, String)]) -> String {
    let mut s = String::from("{\"fingerprint\":[");
    for (i, (alg, dig)) in fps.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            "{{\"algorithm\":\"{}\",\"digest\":\"{}\"}}",
            alg,
            dig.replace(':', "\\:")
        ));
    }
    s.push_str("]}");
    s
}
pub fn identity_envelope(pv: &[u8; 32], x: &[u8], y: &[u8], fingerprint_json: &str) -> String {
    let token = jwt_selfsigned(pv, x, y, "brs-server");
    let fingerprints = jws_detached(pv, fingerprint_json);
    let assertion = format!(
        "{{\\\"token\\\":\\\"{}\\\",\\\"fingerprints\\\":\\\"{}\\\"}}",
        json_escape(&token),
        json_escape(&fingerprints)
    );
    let inner = format!(
        "{{\\\"idp\\\":{{\\\"domain\\\":\\\"brs-server\\\",\\\"protocol\\\":\\\"default\\\"}},\\\"assertion\\\":\\\"{}\\\"}}",
        json_escape(&assertion)
    );
    base64_encode(inner.as_bytes())
}
pub fn http_date(t: u64) -> String {
    let (y, mo, d, h, mi, s) = civil_from_unix(t);
    let wd = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][((t / 86400 + 4) % 7) as usize];
    let mo_n = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
        [(mo - 1) as usize];
    format!("{}, {:02} {} {} {:02}:{:02}:{:02} GMT", wd, d, mo_n, y, h, mi, s)
}
pub fn fingerprint_hex(cert: &[u8]) -> String {
    let h = sha256(cert);
    let mut s = String::new();
    for (i, b) in h.iter().enumerate() {
        if i > 0 {
            s.push(':');
        }
        s.push_str(&format!("{:02X}", b));
    }
    s
}
// bagian 3: parser DER minimal untuk sertifikat & verifikasi JWT

struct Dr<'a> {
    b: &'a [u8],
    i: usize,
}
impl<'a> Dr<'a> {
    fn new(b: &'a [u8]) -> Dr<'a> {
        Dr { b, i: 0 }
    }
    fn tlv(&mut self) -> Result<(u8, Vec<u8>), String> {
        if self.i >= self.b.len() {
            return Err("DER: habis".into());
        }
        let tag = self.b[self.i];
        self.i += 1;
        if self.i >= self.b.len() {
            return Err("DER: panjang habis".into());
        }
        let mut l = self.b[self.i] as usize;
        self.i += 1;
        if l & 0x80 != 0 {
            let n = l & 0x7f;
            if n == 0 || n > 4 {
                return Err("DER: panjang gak wajar".into());
            }
            l = 0;
            for _ in 0..n {
                if self.i >= self.b.len() {
                    return Err("DER: panjang habis".into());
                }
                l = (l << 8) | self.b[self.i] as usize;
                self.i += 1;
            }
        }
        if self.i + l > self.b.len() {
            return Err("DER: isi kepanjangan".into());
        }
        let body = self.b[self.i..self.i + l].to_vec();
        self.i += l;
        Ok((tag, body))
    }
}

pub struct CertInfo {
    pub x: [u8; 32],
    pub y: [u8; 32],
    pub cn: String,
}
pub fn parse_cert(der: &[u8]) -> Result<CertInfo, String> {
    let mut r = Dr::new(der);
    let (t, cert_body) = r.tlv()?;
    if t != 0x30 {
        return Err("bukan SEQUENCE".into());
    }
    let mut c = Dr::new(&cert_body);
    let (t, tbs_body) = c.tlv()?;
    if t != 0x30 {
        return Err("tbs bukan SEQUENCE".into());
    }
    let tbs = tlv(0x30, &tbs_body); // TLV lengkap: yang ditandatangani
    let (_t, _alg) = c.tlv()?;
    let (_t, sigbs) = c.tlv()?;
    let mut tb = Dr::new(&tbs_body);
    let (_t, _v) = tb.tlv()?; // [0] version
    let (_t, _ser) = tb.tlv()?; // serial
    let (t, _sa) = tb.tlv()?; // sigalg
    if t != 0x30 {
        return Err("sigalg".into());
    }
    let (_t, _iss) = tb.tlv()?; // issuer
    let (_t, _val) = tb.tlv()?; // validity
    let (t, subj) = tb.tlv()?; // subject
    if t != 0x30 {
        return Err("subject".into());
    }
    let (t, spkib) = tb.tlv()?; // SPKI
    if t != 0x30 {
        return Err("spki".into());
    }
    let mut sp = Dr::new(&spkib);
    let (_t, _alg) = sp.tlv()?;
    let (t, bits) = sp.tlv()?;
    if t != 0x03 || bits.is_empty() {
        return Err("bit string".into());
    }
    let mut o = Dr::new(&bits[1..]);
    let (t, ecbody) = o.tlv()?;
    if t != 0x04 || ecbody.len() < 65 || ecbody[0] != 0x04 {
        return Err("ec point".into());
    }
    let mut x = [0u8; 32];
    let mut y = [0u8; 32];
    x.copy_from_slice(&ecbody[1..33]);
    y.copy_from_slice(&ecbody[33..65]);
    // verifikasi signature ECDSA atas tbs
    let mut s_ok = false;
    if sigbs.len() > 2 && sigbs[0] == 0 {
        let mut sd = Dr::new(&sigbs[1..]);
        if let Ok((0x30, body)) = sd.tlv() {
            let mut si = Dr::new(&body);
            if let (Ok((0x02, ri)), Ok((0x02, sv))) = (si.tlv(), si.tlv()) {
                s_ok = p256_verify(&x, &y, &sha256(&tbs), &ri, &sv);
            }
        }
    }
    if !s_ok {
        return Err("tanda tangan sertifikat gak valid".into());
    }
    // CN dari subject
    let cn = {
        let mut cn = String::new();
        let mut sn = Dr::new(&subj);
        if let Ok((0x31, atv)) = sn.tlv() {
            let mut a = Dr::new(&atv);
            if let Ok((0x30, body)) = a.tlv() {
                let mut b = Dr::new(&body);
                if let Ok((0x06, _oid)) = b.tlv() {
                    if let Ok((0x0c, val)) = b.tlv() {
                        cn = String::from_utf8_lossy(&val).to_string();
                    }
                }
            }
        }
        cn
    };
    Ok(CertInfo { x, y, cn })
}

// verifikasi JWT ES256 self-signed: mengembalikan (ok, x cpk)
pub fn verify_jwt(token: &str) -> (bool, [u8; 32]) {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return (false, [0u8; 32]);
    }
    let payload = String::from_utf8_lossy(&b64url_decode(parts[1])).to_string();
    // ekstrak x dan y dari klaim cpk
    let grab = |key: &str| -> Option<String> {
        let k = format!("\"{}\":\"", key);
        let p = payload.find(&k)? + k.len();
        let rest = &payload[p..];
        let e = rest.find('"')?;
        Some(rest[..e].to_string())
    };
    let xs = match grab("x") {
        Some(v) => v,
        None => return (false, [0u8; 32]),
    };
    let ys = match grab("y") {
        Some(v) => v,
        None => return (false, [0u8; 32]),
    };
    let xb = b64url_decode(&xs);
    let yb = b64url_decode(&ys);
    if xb.len() != 32 || yb.len() != 32 {
        return (false, [0u8; 32]);
    }
    let x: [u8; 32] = xb.try_into().unwrap();
    let y: [u8; 32] = yb.try_into().unwrap();
    let sigraw = b64url_decode(parts[2]);
    if sigraw.len() != 64 {
        return (false, x);
    }
    let input = format!("{}.{}", parts[0], parts[1]);
    let hash = sha256(input.as_bytes());
    let r: Vec<u8> = sigraw[..32].to_vec();
    let s: Vec<u8> = sigraw[32..].to_vec();
    (p256_verify(&x, &y, &hash, &r, &s), x)
}
// bagian 4: SDP (baca offer, buat answer) + server HTTP signaling NetherNet

pub struct Offer {
    pub ufrag: String,
    pub pwd: String,
    pub fingerprints: Vec<(String, String)>,
    pub setup: String,
    pub sctp_port: u32,
    pub max_msg: u32,
    pub candidates: Vec<String>,
    pub identity: Option<String>,
    pub network_id: String,
}

fn sdp_lines(sdp: &str) -> Vec<String> {
    sdp.lines().map(|l| l.trim().to_string()).collect()
}

pub fn parse_offer(sdp: &str, network_id: String) -> Offer {
    let mut o = Offer {
        ufrag: String::new(),
        pwd: String::new(),
        fingerprints: vec![],
        setup: "actpass".to_string(),
        sctp_port: 5000,
        max_msg: 262144,
        candidates: vec![],
        identity: None,
        network_id,
    };
    for l in sdp_lines(sdp) {
        if let Some(v) = l.strip_prefix("a=ice-ufrag:") {
            o.ufrag = v.to_string();
        } else if let Some(v) = l.strip_prefix("a=ice-pwd:") {
            o.pwd = v.to_string();
        } else if let Some(v) = l.strip_prefix("a=fingerprint:") {
            let mut it = v.splitn(2, ' ');
            let alg = it.next().unwrap_or("sha-256").to_string();
            let dig = it.next().unwrap_or("").to_string();
            o.fingerprints.push((alg, dig));
        } else if let Some(v) = l.strip_prefix("a=setup:") {
            o.setup = v.to_string();
        } else if let Some(v) = l.strip_prefix("a=sctp-port:") {
            o.sctp_port = v.parse().unwrap_or(5000);
        } else if let Some(v) = l.strip_prefix("a=max-message-size:") {
            o.max_msg = v.parse().unwrap_or(262144);
        } else if let Some(v) = l.strip_prefix("a=candidate:") {
            o.candidates.push(v.to_string());
        } else if let Some(v) = l.strip_prefix("a=identity:") {
            o.identity = Some(v.to_string());
        }
    }
    o
}

// buat SDP answer untuk sebuah offer. ip/port = kandidat host kita.
pub fn make_answer(offer: &Offer, local_ip: &str, local_port: u16, ufrag: &str, pwd: &str, cert_fp: &str, identity: &str) -> String {
    let mut s = String::new();
    s.push_str("v=0\r\n");
    let sid = now_secs();
    s.push_str(&format!("o=- {} 2 IN IP4 {}\r\n", sid, local_ip));
    s.push_str("s=-\r\n");
    s.push_str("t=0 0\r\n");
    s.push_str("a=group:BUNDLE 0\r\n");
    s.push_str("a=msid-semantic: WMS\r\n");
    s.push_str("m=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n");
    s.push_str(&format!("c=IN IP4 {}\r\n", local_ip));
    s.push_str(&format!("a=ice-ufrag:{}\r\n", ufrag));
    s.push_str(&format!("a=ice-pwd:{}\r\n", pwd));
    s.push_str(&format!("a=fingerprint:sha-256 {}\r\n", cert_fp));
    s.push_str("a=setup:active\r\n");
    s.push_str(&format!("a=identity:{}\r\n", identity));
    s.push_str("a=mid:0\r\n");
    s.push_str(&format!("a=sctp-port:{}\r\n", offer.sctp_port));
    s.push_str(&format!("a=max-message-size:{}\r\n", offer.max_msg));
    let prio = 2130706431u32;
    s.push_str(&format!(
        "a=candidate:1 1 udp {} {} {} typ host\r\n",
        prio, local_ip, local_port
    ));
    s.push_str("a=end-of-candidates\r\n");
    s
}

// ---------------- HTTP server kecil ----------------
pub struct HttpReq {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}
impl HttpReq {
    fn header(&self, k: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(a, _)| a.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.as_str())
    }
}

pub fn read_http_req(stream: &mut std::net::TcpStream) -> Result<HttpReq, String> {
    use std::io::Read;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .ok();
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    // baca sampai \r\n\r\n
    loop {
        let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("koneksi ditutup".into());
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        if buf.len() > 1 << 20 {
            return Err("header kebesaran".into());
        }
    }
    let head_end = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("header gak lengkap")?;
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.lines();
    let first = lines.next().ok_or("request kosong")?.to_string();
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let mut headers = vec![];
    for l in lines {
        if let Some(i) = l.find(':') {
            headers.push((l[..i].trim().to_string(), l[i + 1..].trim().to_string()));
        }
    }
    let mut body = buf[head_end + 4..].to_vec();
    if let Some(v) = headers
        .iter()
        .find(|(a, _)| a.eq_ignore_ascii_case("Content-Length"))
        .map(|(_, v)| v.clone())
    {
        if let Ok(n) = v.parse::<usize>() {
            while body.len() < n {
                let k = stream.read(&mut tmp).map_err(|e| e.to_string())?;
                if k == 0 {
                    break;
                }
                body.extend_from_slice(&tmp[..k]);
            }
            body.truncate(n);
        }
    }
    Ok(HttpReq {
        method,
        path,
        headers,
        body,
    })
}

pub fn http_response(status: &str, ctype: &str, body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 {}
Content-Type: {}
Content-Length: {}
Connection: close
Date: {}
Server: brs

",
        status, ctype, body.len(), http_date(now_secs())
    );
    let mut out = head.into_bytes();
    out.extend_from_slice(body);
    out
}

// string acak untuk ICE credential
pub fn random_ascii(len: usize) -> String {
    let mut s = String::new();
    let mut seed = [
        now_secs(),
        std::process::id() as u64,
        now_secs() ^ 0x9e3779b97f4a7c15,
    ];
    let chars = b"abcdefghijklmnopqrstuvwxyz0123456789";
    for _ in 0..len {
        seed[0] = seed[0].wrapping_mul(6364136223846793005).wrapping_add(1);
        let mut h = [0u8; 8];
        for i in 0..8 {
            seed[i % 3] ^= seed[0] >> (13 * (i % 3));
        }
        h.copy_from_slice(&sha256(&seed_to_bytes(&seed))[..8]);
        s.push(chars[(h[0] as usize) % chars.len()] as char);
    }
    s
}
fn seed_to_bytes(s: &[u64; 3]) -> Vec<u8> {
    let mut v = vec![];
    for x in s {
        v.extend_from_slice(&x.to_le_bytes());
    }
    v
}
const SDP_OFFER: &str = "v=0
o=- 123456789 2 IN IP4 127.0.0.1
s=-
t=0 0
a=group:BUNDLE 0
a=msid-semantic: WMS
m=application 9 UDP/DTLS/SCTP webrtc-datachannel
c=IN IP4 0.0.0.0
a=ice-ufrag:abcd
a=ice-pwd:abcdefghijklmnopqrstuvwx
a=ice-options:trickle
a=fingerprint:sha-256 AA:BB:CC:DD:EE:FF
a=setup:actpass
a=mid:0
a=sctp-port:5000
a=max-message-size:262144
a=candidate:1 1 udp 2130706431 192.168.1.100 12345 typ host
a=end-of-candidates
";



// SHA-1 + ICE/STUN (buatan sendiri) — untuk uji konektivitas

pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for blk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] =
                u32::from_be_bytes([blk[i * 4], blk[i * 4 + 1], blk[i * 4 + 2], blk[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        for i in 0..80 {
            let (f, k) = if i < 20 {
                ((b & c) | ((!b) & d), 0x5A827999u32)
            } else if i < 40 {
                (b ^ c ^ d, 0x6ED9EBA1)
            } else if i < 60 {
                ((b & c) | (b & d) | (c & d), 0x8F1BBCDC)
            } else {
                (b ^ c ^ d, 0xCA62C1D6)
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for i in 0..5 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

pub fn hmac_sha1(key: &[u8], msg: &[u8]) -> [u8; 20] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..20].copy_from_slice(&sha1(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = [0u8; 64];
    let mut outer = [0u8; 64];
    for i in 0..64 {
        inner[i] = k[i] ^ 0x36;
        outer[i] = k[i] ^ 0x5c;
    }
    let mut m1 = inner.to_vec();
    m1.extend_from_slice(msg);
    let ih = sha1(&m1).to_vec();
    let mut m2 = outer.to_vec();
    m2.extend_from_slice(&ih);
    sha1(&m2)
}

pub const STUN_COOKIE: u32 = 0x2112A442;
const ATTR_USERNAME: u16 = 0x0006;
const ATTR_INTEGRITY: u16 = 0x0008;
const ATTR_PRIORITY: u16 = 0x0024;
const ATTR_ICE_CONTROLLING: u16 = 0x8029;
const ATTR_USE_CANDIDATE: u16 = 0x0025;
const ATTR_XOR_MAPPED: u16 = 0x0020;

pub struct StunMsg {
    pub msg_type: u16,
    pub trans_id: [u8; 12],
    pub attrs: Vec<(u16, Vec<u8>)>,
    pub body_len: usize,
}

pub fn stun_parse(b: &[u8]) -> Option<StunMsg> {
    if b.len() < 20 {
        return None;
    }
    let t = u16::from_be_bytes([b[0], b[1]]);
    let len = u16::from_be_bytes([b[2], b[3]]) as usize;
    if u32::from_be_bytes([b[4], b[5], b[6], b[7]]) != STUN_COOKIE {
        return None;
    }
    if 20 + len > b.len() {
        return None;
    }
    let mut tid = [0u8; 12];
    tid.copy_from_slice(&b[8..20]);
    let mut attrs = vec![];
    let mut i = 20;
    while i + 4 <= 20 + len {
        let at = u16::from_be_bytes([b[i], b[i + 1]]);
        let al = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        if i + 4 + al > b.len() {
            break;
        }
        attrs.push((at, b[i + 4..i + 4 + al].to_vec()));
        i += 4 + al;
        i = (i + 3) & !3;
    }
    Some(StunMsg { msg_type: t, trans_id: tid, attrs, body_len: len })
}

pub fn stun_has(m: &StunMsg, want: u16) -> bool {
    m.attrs.iter().any(|(t, _)| (t & 0x01ff) == want || (t & 0x1fff) == want)
}

// Respons Binding Success (memuat XOR-MAPPED-ADDRESS + MESSAGE-INTEGRITY)
pub fn stun_binding_success(req: &StunMsg, src_ip: [u8; 4], src_port: u16, pwd: &str) -> Vec<u8> {
    let mut m: Vec<u8> = vec![];
    m.extend_from_slice(&0x0101u16.to_be_bytes());
    m.extend_from_slice(&[0u8; 2]);
    m.extend_from_slice(&STUN_COOKIE.to_be_bytes());
    m.extend_from_slice(&req.trans_id);
    let mut xma = vec![0u8, 0x02, 0, 0];
    let xport = src_port ^ (STUN_COOKIE >> 16) as u16;
    xma.extend_from_slice(&xport.to_be_bytes());
    let ck = STUN_COOKIE.to_be_bytes();
    for i in 0..4 {
        xma.push(src_ip[i] ^ ck[i]);
    }
    m.extend_from_slice(&ATTR_XOR_MAPPED.to_be_bytes());
    m.extend_from_slice(&(xma.len() as u16).to_be_bytes());
    m.extend_from_slice(&xma);
    let total = (m.len() - 20 + 24) as u16;
    m[2..4].copy_from_slice(&total.to_be_bytes());
    let mac = hmac_sha1(pwd.as_bytes(), &m);
    m.extend_from_slice(&ATTR_INTEGRITY.to_be_bytes());
    m.extend_from_slice(&20u16.to_be_bytes());
    m.extend_from_slice(&mac);
    m
}

// Binding Request kita ke client (connectivity check)
pub fn stun_binding_request(ufrag_local: &str, ufrag_remote: &str, use_candidate: bool) -> Vec<u8> {
    let mut out = vec![];
    out.extend_from_slice(&0x0001u16.to_be_bytes());
    out.extend_from_slice(&[0u8; 2]);
    out.extend_from_slice(&STUN_COOKIE.to_be_bytes());
    let tid = {
        let mut t = [0u8; 12];
        let s = sha256(&[
            now_secs().to_le_bytes(),
            (std::process::id() as u64).to_le_bytes(),
        ].concat());
        t.copy_from_slice(&s[..12]);
        t
    };
    out.extend_from_slice(&tid);
    let user = format!("{}:{}", ufrag_remote, ufrag_local);
    let mut ua = user.as_bytes().to_vec();
    while ua.len() % 4 != 0 {
        ua.push(0);
    }
    out.extend_from_slice(&ATTR_USERNAME.to_be_bytes());
    out.extend_from_slice(&(ua.len() as u16).to_be_bytes());
    out.extend_from_slice(&ua);
    out.extend_from_slice(&ATTR_PRIORITY.to_be_bytes());
    out.extend_from_slice(&4u16.to_be_bytes());
    out.extend_from_slice(&0x6e000001u32.to_be_bytes());
    out.extend_from_slice(&ATTR_ICE_CONTROLLING.to_be_bytes());
    out.extend_from_slice(&8u16.to_be_bytes());
    out.extend_from_slice(&sha256(&[1u8; 8])[..8]);
    if use_candidate {
        out.extend_from_slice(&ATTR_USE_CANDIDATE.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
    }
    let total = (out.len() - 20) as u16;
    out[2..4].copy_from_slice(&total.to_be_bytes());
    out
}

// true bila datagram adalah STUN (bukan rekam DTLS)
pub fn looks_like_stun(b: &[u8]) -> bool {
    if b.len() < 20 {
        return false;
    }
    if b[0] & 0xc0 != 0 {
        return false;
    }
    u32::from_be_bytes([b[4], b[5], b[6], b[7]]) == STUN_COOKIE
}
// DTLS 1.2 handshake + lapisan rekam AEAD — tulis sendiri.
// Server NetherNet adalah sisi "active" (mengirim ClientHello), karenA SDP answer kita a=setup:active.

pub const CT_CCS: u8 = 20;
pub const CT_ALERT: u8 = 21;
pub const CT_HANDSHAKE: u8 = 22;
pub const CT_APP: u8 = 23;
const PROTO_DTLS12: [u8; 2] = [0xfe, 0xfd];

// cipher suite ECDHE_ECDSA_WITH_AES_128_GCM_SHA256
const SUITE: u16 = 0xc02b;

pub struct DtlsCtx {
    pub client_random: [u8; 32],
    pub server_random: [u8; 32],
    pub session_id: Vec<u8>,
    pub cookie: Vec<u8>,
    pub got_cookie: bool,
    pub epoch: u16,
    pub seq: u64,         // sequence number dalam epoch
    pub handshake_seq: u16,
    pub pv: [u8; 32],
    pub cert: Vec<u8>,
    pub ecdh_priv: [u8; 32],
    pub ecdh_pub: ([u8; 32], [u8; 32]),
    pub server_pub: Option<([u8; 32], [u8; 32])>,
    pub master: Option<[u8; 48]>,
    pub ck_key: [u8; 16],
    pub sk_key: [u8; 16],
    pub ck_iv: [u8; 4],
    pub sk_iv: [u8; 4],
    pub finished: bool,
    pub sent: Vec<Vec<u8>>,       // pesan handshake terkirim (untuk hash Finished)
    pub received_seq: Vec<u16>,   // message_seq yang sudah diterima
    pub peer_cert: Option<Vec<u8>>,
}

pub fn new_ctx(pv: [u8; 32], cert: Vec<u8>) -> DtlsCtx {
    let rnd = {
        let mut r = [0u8; 32];
        let s = sha256(&[
            now_secs().to_le_bytes(),
            (now_secs() ^ 0x9e37).to_le_bytes(),
            (std::process::id() as u64).to_le_bytes(),
        ].concat());
        r.copy_from_slice(&s);
        let s2 = sha256(&s);
        for i in 0..32 {
            r[i] ^= s2[i];
        }
        r
    };
    let mut epriv = [0u8; 32];
    let mut seed = now_secs().to_le_bytes().to_vec();
    seed.extend_from_slice(b"ecdh seed");
    let s3 = sha256(&seed);
    epriv.copy_from_slice(&s3);
    epriv[0] &= 0x7f;
    let (x, y) = p256_pubkey(&epriv);
    DtlsCtx {
        client_random: rnd,
        server_random: [0u8; 32],
        session_id: vec![],
        cookie: vec![],
        got_cookie: false,
        epoch: 0,
        seq: 0,
        handshake_seq: 0,
        pv,
        cert,
        ecdh_priv: epriv,
        ecdh_pub: (x, y),
        server_pub: None,
        master: None,
        ck_key: [0u8; 16],
        sk_key: [0u8; 16],
        ck_iv: [0u8; 4],
        sk_iv: [0u8; 4],
        finished: false,
        sent: vec![],
        received_seq: vec![],
        peer_cert: None,
    }
}

// -------------------- rekam DTLS --------------------
pub fn record(ty: u8, epoch: u16, seq: u64, body: &[u8]) -> Vec<u8> {
    let mut r = vec![];
    r.push(ty);
    r.extend_from_slice(&PROTO_DTLS12);
    r.extend_from_slice(&epoch.to_be_bytes());
    r.extend_from_slice(&(seq as u64).to_be_bytes()[2..]);
    r.extend_from_slice(&(body.len() as u16).to_be_bytes());
    r.extend_from_slice(body);
    r
}

pub fn record_encrypted(ty: u8, epoch: u16, seq: u64, key: &[u8; 16], iv: &[u8; 4], plain: &[u8]) -> Vec<u8> {
    // explicit nonce = epoch || seq
    let mut nonce = [0u8; 12];
    nonce[..4].copy_from_slice(iv);
    let explicit = {
        let mut e = [0u8; 8];
        e[..2].copy_from_slice(&epoch.to_be_bytes());
        e[2..].copy_from_slice(&(seq as u64).to_be_bytes()[2..]);
        e
    };
    for i in 0..8 {
        nonce[4 + i] = explicit[i];
    }
    // AAD: seq(8) || type(1) || version(2) || len(2)
    // nonce = salt(4) || explicit(8) = 12 byte -- nonce tidak boleh di-xor ulang
    let mut full_nonce = [0u8; 12];
    full_nonce[..4].copy_from_slice(iv);
    full_nonce[4..].copy_from_slice(&explicit);
    let mut aad = vec![];
    aad.extend_from_slice(&explicit);
    aad.push(ty);
    aad.extend_from_slice(&PROTO_DTLS12);
    aad.extend_from_slice(&(plain.len() as u16).to_be_bytes());
    let (ct, tag) = gcm_seal(key, &full_nonce, &aad, plain);
    let mut r = vec![];
    r.push(ty);
    r.extend_from_slice(&PROTO_DTLS12);
    r.extend_from_slice(&epoch.to_be_bytes());
    r.extend_from_slice(&(seq as u64).to_be_bytes()[2..]);
    let len = (8 + ct.len() + 16) as u16;
    r.extend_from_slice(&len.to_be_bytes());
    r.extend_from_slice(&explicit);
    r.extend_from_slice(&ct);
    r.extend_from_slice(&tag);
    r
}

pub fn record_decrypt(ty: u8, epoch: u16, seq: u64, key: &[u8; 16], iv: &[u8; 4], rest: &[u8]) -> Option<Vec<u8>> {
    if rest.len() < 8 + 16 {
        return None;
    }
    let explicit = &rest[..8];
    let ct = &rest[8..rest.len() - 16];
    let tag: [u8; 16] = rest[rest.len() - 16..].try_into().ok()?;
    let mut nonce = [0u8; 12];
    nonce[..4].copy_from_slice(iv);
    for i in 0..8 {
        nonce[4 + i] = explicit[i];
    }
    let mut aad = vec![];
    aad.extend_from_slice(explicit);
    aad.push(ty);
    aad.extend_from_slice(&PROTO_DTLS12);
    aad.extend_from_slice(&(ct.len() as u16).to_be_bytes());
    let _ = (epoch, seq);
    gcm_open(key, &nonce, &aad, ct, &tag)
}

// -------------------- handshake --------------------
fn hs_header(t: u8, seq: u16, off: u32, frag_off: u32, frag_len: u32) -> Vec<u8> {
    let mut v = vec![t];
    v.extend_from_slice(&(frag_len + off as u32).to_be_bytes()[1..]);
    v.extend_from_slice(&seq.to_be_bytes());
    v.extend_from_slice(&(frag_off as u32).to_be_bytes()[1..]);
    v.extend_from_slice(&(frag_len as u32).to_be_bytes()[1..]);
    v
}
fn hs_msg(t: u8, seq: u16, body: &[u8]) -> Vec<u8> {
    let mut h = hs_header(t, seq, 0, 0, body.len() as u32);
    h.extend_from_slice(body);
    h
}

pub fn client_hello(ctx: &mut DtlsCtx) -> Vec<u8> {
    let mut b = vec![];
    b.push(ctx.cookie.len() as u8);
    b.extend_from_slice(&ctx.cookie);
    b.extend_from_slice(&PROTO_DTLS12);
    b.extend_from_slice(&ctx.client_random);
    b.push(ctx.session_id.len() as u8);
    b.extend_from_slice(&ctx.session_id);
    let suites: Vec<u16> = vec![SUITE, 0xc02c];
    b.extend_from_slice(&(suites.len() as u16).to_be_bytes());
    for s in &suites {
        b.extend_from_slice(&s.to_be_bytes());
    }
    b.push(1);
    b.push(0);
    let mut ext = vec![];
    let groups = vec![0x00, 0x17];
    let gp = {
        let mut v = vec![];
        v.extend_from_slice(&(groups.len() as u16).to_be_bytes());
        v.extend_from_slice(&groups);
        v
    };
    ext.extend_from_slice(&0x000au16.to_be_bytes());
    ext.extend_from_slice(&(gp.len() as u16).to_be_bytes());
    ext.extend_from_slice(&gp);
    let ecpf = vec![0u8, 1u8, 0u8];
    ext.extend_from_slice(&0x000bu16.to_be_bytes());
    ext.extend_from_slice(&(ecpf.len() as u16).to_be_bytes());
    ext.extend_from_slice(&ecpf);
    let sigalgs: Vec<u16> = vec![0x0403];
    let sa = {
        let mut v = vec![];
        v.extend_from_slice(&(sigalgs.len() as u16).to_be_bytes());
        for s in &sigalgs {
            v.extend_from_slice(&s.to_be_bytes());
        }
        v
    };
    ext.extend_from_slice(&0x000du16.to_be_bytes());
    ext.extend_from_slice(&(sa.len() as u16).to_be_bytes());
    ext.extend_from_slice(&sa);
    b.extend_from_slice(&(ext.len() as u16).to_be_bytes());
    b.extend_from_slice(&ext);
    let m = hs_msg(1, ctx.handshake_seq, &b);
    ctx.sent.push(m.clone());
    ctx.handshake_seq += 1;
    m
}

pub fn client_key_exchange(ctx: &mut DtlsCtx) -> Vec<u8> {
    let mut ep = vec![0x04u8];
    ep.extend_from_slice(&ctx.ecdh_pub.0);
    ep.extend_from_slice(&ctx.ecdh_pub.1);
    let mut b = vec![ep.len() as u8];
    b.extend_from_slice(&ep);
    let m = hs_msg(16, ctx.handshake_seq, &b);
    ctx.sent.push(m.clone());
    ctx.handshake_seq += 1;
    m
}

pub fn certificate_msg(ctx: &mut DtlsCtx) -> Vec<u8> {
    let mut b = vec![];
    let l = ctx.cert.len() as u32;
    b.extend_from_slice(&l.to_be_bytes()[1..]);
    b.extend_from_slice(&ctx.cert);
    let m = hs_msg(11, ctx.handshake_seq, &b);
    ctx.sent.push(m.clone());
    ctx.handshake_seq += 1;
    m
}

pub fn ccs() -> Vec<u8> {
    vec![1u8]
}

pub fn finished_msg(ctx: &mut DtlsCtx, label: &str) -> Vec<u8> {
    // verify_data dari PRF atas hash semua handshake terkirim
    let mut all = vec![];
    for m in &ctx.sent {
        all.extend_from_slice(m);
    }
    let h = sha256(&all);
    if label == "client finished" { println!("[core] hh len={} sha={:02x?}", all.len(), &h[..6]); }
    let vd = tls_prf(&ctx.master.clone().unwrap(), label, &h, 12);
    let m = hs_msg(20, ctx.handshake_seq, &vd);
    ctx.sent.push(m.clone());
    ctx.handshake_seq += 1;
    m
}

// turunkan kunci setelah menerima ServerKeyExchange
pub fn derive_keys(ctx: &mut DtlsCtx, pms: &[u8]) {
    let mut seed = ctx.client_random.to_vec();
    seed.extend_from_slice(&ctx.server_random);
    let ms = tls_prf(pms, "master secret", &seed, 48);
    let mut kb_seed = ctx.server_random.to_vec();
    kb_seed.extend_from_slice(&ctx.client_random);
    let kb = tls_prf(&ms, "key expansion", &kb_seed, 40);
    ctx.ck_key.copy_from_slice(&kb[0..16]);
    ctx.sk_key.copy_from_slice(&kb[16..32]);
    ctx.ck_iv.copy_from_slice(&kb[32..36]);
    ctx.sk_iv.copy_from_slice(&kb[36..40]);
    { let mut m = [0u8; 48]; m.copy_from_slice(&ms); ctx.master = Some(m); }
}

// hitung pre-master secret ECDH P-256 = X dari skalar klien * publik server
pub fn compute_pms(ctx: &DtlsCtx) -> Vec<u8> {
    let sp = ctx.server_pub.unwrap();
    p256_ecdh(&ctx.ecdh_priv, &sp.0, &sp.1)
}

// -------------------- parser pesanan masuk --------------------
pub struct Parsed {
    pub ty: u8,
    pub epoch: u16,
    pub seq: u64,
    pub body: Vec<u8>,
}

pub fn parse_records(buf: &[u8]) -> Vec<Vec<u8>> {
    let mut out = vec![];
    let mut i = 0;
    while i + 13 <= buf.len() {
        let len = u16::from_be_bytes([buf[i + 11], buf[i + 12]]) as usize;
        if i + 13 + len > buf.len() {
            break;
        }
        out.push(buf[i..i + 13 + len].to_vec());
        i += 13 + len;
    }
    out
}

pub fn record_fields(r: &[u8]) -> Option<Parsed> {
    if r.len() < 13 {
        return None;
    }
    let ty = r[0];
    let epoch = u16::from_be_bytes([r[3], r[4]]);
    let seq = u64::from_be_bytes([0, 0, 0, 0, r[5], r[6], r[7], r[8]]) as u64;
    let len = u16::from_be_bytes([r[11], r[12]]) as usize;
    if r.len() < 13 + len {
        return None;
    }
    Some(Parsed { ty, epoch, seq, body: r[13..13 + len].to_vec() })
}
// mesin state DTLS kita (client) + SCTP + data channel DCEP

pub struct DtlsPeer {
    pub ctx: DtlsCtx,
    pub state: u8, // 0=awal 1=kirim CHF 2=tunggu SH 3=kirim flight 4=selesai
    pub client_addr: Option<std::net::SocketAddrV4>,
    pub got_server_flight: bool,
    pub sctp: SctpPeer,
    pub sk_seq: u64,
    pub step: GameStep,
}

impl DtlsPeer {
    pub fn new(pv: [u8; 32], cert: Vec<u8>) -> DtlsPeer {
        let ctx = new_ctx(pv, cert);
        DtlsPeer {
            ctx,
            state: 0,
            client_addr: None,
            got_server_flight: false,
            sctp: SctpPeer::new(),
            sk_seq: 0,
            step: GameStep {
                stage: 0,
                threshold: 0,
                name: String::new(),
                uuid: String::new(),
                xuid: String::new(),
                entity_id: 1,
                protocol: 2225,
            },
        }
    }

    // bungkus plaintext menjadi record aplikasi (epoch 1) dengan kunci tulis kita
    pub fn enc_app(&mut self, plain: &[u8]) -> Vec<u8> {
        let r = record_encrypted(CT_APP, 1, self.ctx.seq, &self.ctx.ck_key, &self.ctx.ck_iv, plain);
        self.ctx.seq += 1;
        r
    }

    // setelah DTLS selesai: awali asosiasi SCTP (INIT)
    pub fn after_handshake(&mut self) -> Vec<Vec<u8>> {
        let mut out = vec![];
        if self.state != 4 || self.sctp.sent_init {
            return out;
        }
        self.sctp.sent_init = true;
        let ic = self.sctp.init_chunk();
        let pkt = self.sctp.packet(&[ic]);
        out.push(self.enc_app(&pkt));
        println!("[core] SCTP: INIT terkirim ({} byte)", pkt.len());
        out
    }

    // buat flight pertama (ClientHello), sudah termasuk HelloVerifyRequest bila ada
    pub fn first_flight(&mut self) -> Vec<u8> {
        let ch = client_hello(&mut self.ctx);
        let rec = record(CT_HANDSHAKE, 0, self.ctx.seq, &ch);
        self.ctx.seq += 1;
        self.state = 1;
        rec
    }

    // kiriman lagi setelah HelloVerifyRequest
    pub fn retransmit_hello(&mut self, cookie: Vec<u8>) -> Vec<u8> {
        // ulangi dari awal: ganti cookie, seq handshake = 0
        self.ctx.cookie = cookie;
        self.ctx.handshake_seq = 0;
        self.ctx.sent.clear();
        self.ctx.seq = 0;
        self.first_flight()
    }

    // proses satu datagram masuk. Mengembalikan aksi:
    //   Some(bytes) = kirim balik
    pub fn handle(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        let mut out = vec![];
        for r in parse_records(data) {
            let f = match record_fields(&r) {
                Some(f) => f,
                None => continue,
            };
            match f.ty {
                CT_HANDSHAKE => {
                    // epoch 1: pesan handshake terenkripsi (Finished server)
                    let body = if f.epoch >= 1 && self.ctx.master.is_some() {
                        match record_decrypt(CT_HANDSHAKE, f.epoch, f.seq, &self.ctx.sk_key, &self.ctx.sk_iv, &f.body) {
                            Some(p) => p,
                            None => continue,
                        }
                    } else {
                        f.body.clone()
                    };
                    for m in self.handle_handshake(&body) {
                        out.push(m);
                    }
                }
                CT_CCS => {
                    out.push(self.on_server_ccs());
                }
                CT_ALERT => {}
                CT_APP => {
                    if self.ctx.master.is_some() {
                        if let Some(plain) = record_decrypt(CT_APP, f.epoch, f.seq, &self.ctx.sk_key, &self.ctx.sk_iv, &f.body) {
                            println!("[core] app plain {} byte -> SCTP", plain.len());
                            let sctps = self.sctp.handle(&plain);
                            println!("[core] SCTP -> {} balasan paket", sctps.len());
                            for sp in sctps {
                                out.push(self.enc_app(&sp));
                            }
                        } else {
                            eprintln!("[core] app record gagal dekripsi ({} byte)", f.body.len());
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn handle_handshake(&mut self, body: &[u8]) -> Vec<Vec<u8>> {
        let mut out = vec![];
        // handshake: type, len24, msg_seq, frag_off, frag_len
        if body.len() < 12 {
            return out;
        }
        let t = body[0];
        let mlen = u24(body[1], body[2], body[3]);
        let mseq = u16::from_be_bytes([body[4], body[5]]);
        let foff = u24(body[6], body[7], body[8]) as usize;
        let flen = u24(body[9], body[10], body[11]) as usize;
        if foff != 0 || flen == 0 || flen + foff > body.len() - 12 {
            // fragmen: belum didukung (pesan kita kecil; sertifikat bisa 1 fragmen)
            if flen + foff != mlen as usize {
                // fragmen ganda -> tolak untuk saat ini
                return out;
            }
        }
        let payload = &body[12..12 + flen.min(body.len() - 12)];
        if self.ctx.received_seq.contains(&mseq) {
            return out; // duplikat (retransmisi)
        }
        self.ctx.received_seq.push(mseq);

        match t {
            3 => {
                // HelloVerifyRequest: cookie
                if payload.len() >= 1 {
                    let n = payload[0] as usize;
                    if payload.len() >= 1 + n {
                        let cookie = payload[1..1 + n].to_vec();
                        out.push(self.retransmit_hello(cookie));
                    }
                }
            }
            2 => {
                self.parse_server_hello(payload);
                self.state = 2;
            }
            11 => {
                self.parse_cert(payload);
            }
            12 => {
                self.parse_server_key_exchange(payload);
            }
            14 => {
                // ServerHelloDone: kirim Certificate + CKE + CCS + Finished
                out.push(self.send_flight());
            }
            20 => {
                // Finished dari server -> kita selesai
                self.state = 4;
            }
            _ => {}
        }
        out
    }

    fn parse_server_hello(&mut self, p: &[u8]) {
        if p.len() < 34 {
            return;
        }
        self.ctx.server_random.copy_from_slice(&p[2..34]);
        let mut i = 34;
        if i < p.len() {
            let n = p[i] as usize;
            i += 1;
            self.ctx.session_id = p[i..i + n].to_vec();
            i += n;
        }
        if i < p.len() {
            let n = p[i] as usize;
            i += 1;
            self.ctx.cookie = p[i..i + n].to_vec();
            i += n;
        }
        let _ = i;
    }

    fn parse_cert(&mut self, p: &[u8]) {
        // daftar sertifikat: total_len(3), lalu tiap cert: len(3)+data
        if p.len() < 3 {
            return;
        }
        let total = u24(p[0], p[1], p[2]) as usize;
        if p.len() < 3 + total {
            return;
        }
        let mut i = 3;
        if i + 3 <= p.len() {
            let n = u24(p[i], p[i + 1], p[i + 2]) as usize;
            i += 3;
            if i + n <= p.len() {
                self.ctx.peer_cert = Some(p[i..i + n].to_vec());
            }
        }
    }

    fn parse_server_key_exchange(&mut self, p: &[u8]) {
        // curve_type(1)=3, namedcurve(2)=23, point len(1), point, sig alg(2), sig len(2), sig
        if p.len() < 6 {
            return;
        }
        if p[0] != 3 {
            return;
        }
        let curve = u16::from_be_bytes([p[1], p[2]]);
        if curve != 23 {
            return;
        }
        let plen = p[3] as usize;
        if p.len() < 4 + plen {
            return;
        }
        let point = &p[4..4 + plen];
        if plen >= 65 && point[0] == 0x04 {
            let mut x = [0u8; 32];
            let mut y = [0u8; 32];
            x.copy_from_slice(&point[1..33]);
            y.copy_from_slice(&point[33..65]);
            self.ctx.server_pub = Some((x, y));
        }
    }

    pub fn send_flight_probe(&mut self) -> Vec<u8> {
        // untuk uji: pakai server_pub buatan
        let (sx, sy) = p256_pubkey(&[9u8; 32]);
        self.ctx.server_pub = Some((sx, sy));
        self.ctx.server_random = [7u8; 32];
        self.send_flight()
    }

    fn send_flight(&mut self) -> Vec<u8> {
        // turunkan kunci
        let pms = compute_pms(&self.ctx);
        derive_keys(&mut self.ctx, &pms);
        println!("[core] PMS: {:02x?} ck: {:02x?} sk: {:02x?} ck_iv: {:02x?}", &pms[..4], &self.ctx.ck_key[..4], &self.ctx.sk_key[..4], &self.ctx.ck_iv[..4]);
        let mut out = vec![];
        let mut seq = self.ctx.seq;
        // Certificate
        let cert = certificate_msg(&mut self.ctx);
        out.extend_from_slice(&record(CT_HANDSHAKE, 0, seq, &cert));
        seq += 1;
        // ClientKeyExchange
        let cke = client_key_exchange(&mut self.ctx);
        out.extend_from_slice(&record(CT_HANDSHAKE, 0, seq, &cke));
        seq += 1;
        // ChangeCipherSpec
        out.extend_from_slice(&record(CT_CCS, 0, seq, &ccs()));
        seq += 1;
        self.ctx.seq = seq;
        // Finished (AEAD epoch 1, kunci tulis client)
        let fin = finished_msg(&mut self.ctx, "client finished");
        let enc = record_encrypted(
            CT_HANDSHAKE,
            1,
            0,
            &self.ctx.ck_key,
            &self.ctx.ck_iv,
            &fin,
        );
        out.extend_from_slice(&enc);
        self.ctx.epoch = 1;
        self.ctx.seq = 1;
        out
    }

    fn on_server_ccs(&mut self) -> Vec<u8> {
        self.state = 4;
        vec![]
    }
}

fn u24(a: u8, b: u8, c: u8) -> u32 {
    ((a as u32) << 16) | ((b as u32) << 8) | c as u32
}

// ===================== RAKNET (Minecraft Bedrock) =====================
// Implementasi dari nol, std-only, tanpa dependensi pihak ketiga.
// RakNet adalah protokol jaringan asli MCPE Bedrock.
// Referensi: https://wiki.vg/RakNet_Protocol

const RAKNET_MAGIC: [u8; 16] = [
    0x00, 0xFF, 0xFF, 0x00, 0xFE, 0xFE, 0xFE, 0xFE,
    0xFD, 0xFD, 0xFD, 0xFD, 0x12, 0x34, 0x56, 0x78,
];

const RAKNET_OFFLINE_PING_ID: u8 = 0x01;
const RAKNET_OFFLINE_PONG_ID: u8 = 0x1C;
const RAKNET_OPEN_CONNECTION_REQUEST_1: u8 = 0x05;
const RAKNET_OPEN_CONNECTION_RESPONSE_1: u8 = 0x06;
const RAKNET_OPEN_CONNECTION_REQUEST_2: u8 = 0x07;
const RAKNET_OPEN_CONNECTION_RESPONSE_2: u8 = 0x08;
const RAKNET_CONNECTION_REQUEST: u8 = 0x09;
const RAKNET_CONNECTION_ACCEPTED: u8 = 0x0F;
const RAKNET_DATAGRAM_RELIABLE: u8 = 0x80;
const RAKNET_DATAGRAM_RELIABLE_ORDERED: u8 = 0x81;
const RAKNET_DATAGRAM_RELIABLE_SEQUENCED: u8 = 0x82;
const RAKNET_DATAGRAM_UNRELIABLE: u8 = 0x84;
const RAKNET_DATAGRAM_UNRELIABLE_SEQUENCED: u8 = 0x85;
const RAKNET_DATAGRAM_RELIABLE_ACK: u8 = 0xC0;

// Tanda paket Bedrock dimulai setelah header RakNet (paket game dalam payload RakNet).
const BEDROCK_PACKET_OFFSET: usize = 17; // magic(16) + pid(1)

// ========== Variabel utilitas biner (tanpa crate luar) ==========

fn rn_write_be_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn rn_write_be_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn rn_write_be_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn rn_read_be_u16(b: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([b[o], b[o + 1]])
}
fn rn_read_be_u32(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn rn_read_be_u64(b: &[u8], o: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[o..o + 8]);
    u64::from_be_bytes(a)
}

// Write a magic + ping id (offline header).
fn rn_write_offline_header(out: &mut Vec<u8>, pid: u8, ping_id: u64) {
    out.extend_from_slice(&RAKNET_MAGIC);
    out.push(pid);
    rn_write_be_u64(out, ping_id);
}

// ========== State RakNet klien yang terhubung ==========

#[derive(Clone, Debug)]
struct RakNetClient {
    addr: std::net::SocketAddr,
    guid: u64,
    system_address: u32, // IP sebagai u32 LE (digunakan handshake)
    connected: bool,
    last_activity: std::time::Instant,
    send_sequence: u16,
    recv_sequence: u16,
    ack_bitfield: u64,
}

impl RakNetClient {
    fn new(addr: std::net::SocketAddr) -> Self {
        let guid = raknet_client_guid(addr);
        let ip = match addr {
            std::net::SocketAddr::V4(a) => u32::from_le_bytes(a.ip().octets()),
            _ => 0,
        };
        Self {
            addr,
            guid,
            system_address: ip,
            connected: false,
            last_activity: std::time::Instant::now(),
            send_sequence: 0,
            recv_sequence: 0,
            ack_bitfield: 0,
        }
    }
}

// FNV-1a hash untuk GUID tanpa dependensi luar
fn raknet_client_guid(addr: std::net::SocketAddr) -> u64 {
    let s = addr.to_string();
    let mut h: u64 = 14695981039346656037; // FNV offset
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211); // FNV prime
    }
    h
}

fn raknet_server_guid() -> u64 {
    raknet_client_guid(std::net::SocketAddr::V4(std::net::SocketAddrV4::new(
        std::net::Ipv4Addr::new(0, 0, 0, 0),
        0,
    )))
}

static RAKNET_CLIENTS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<std::net::SocketAddr, RakNetClient>>> =
    std::sync::OnceLock::new();

fn raknet_clients() -> std::sync::MutexGuard<'static, std::collections::HashMap<std::net::SocketAddr, RakNetClient>> {
    RAKNET_CLIENTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

// ========== Offline ping/pong (server discovery) ==========

fn raknet_handle_offline_ping(
    sock: &std::net::UdpSocket,
    data: &[u8],
    src: std::net::SocketAddr,
) -> Result<(), String> {
    if data.len() < 17 {
        return Err("offline ping terlalu pendek".to_string());
    }
    // Verifikasi magic
    if &data[0..16] != &RAKNET_MAGIC {
        return Err("magic RakNet tidak cocok".to_string());
    }
    let pid = data[16];
    if pid != RAKNET_OFFLINE_PING_ID {
        return Ok(());
    }
    let ping_id = if data.len() >= 25 {
        rn_read_be_u64(data, 17)
    } else {
        0
    };
    // Bangun pong: magic + pong_id + ping_id + server_timestamp + guid + data
    let mut out = Vec::new();
    rn_write_offline_header(&mut out, RAKNET_OFFLINE_PONG_ID, ping_id);
    rn_write_be_u64(&mut out, std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0));
    // GUID (kita pakai 0 untuk sementara, bisa diisi sistem address)
    rn_write_be_u64(&mut out, 0);
    // Server GUID (bagi MCPE, ini adalah server identifier acak)
    let server_guid: u64 = raknet_server_guid();
    rn_write_be_u64(&mut out, server_guid);
    // Data kosong (MCPE akan isi sendiri)
    out.push(0); // payload kosong

    sock.send_to(&out, src).map_err(|e| e.to_string())?;
    log_event(&format!("[raknet] UnconnectedPong ke {} ({} byte)", src, out.len()));
    Ok(())
}

// ========== Connection handshake ==========

fn raknet_handle_open_connection_request_1(
    sock: &std::net::UdpSocket,
    data: &[u8],
    src: std::net::SocketAddr,
) -> Result<(), String> {
    if data.len() < 17 {
        return Err("OCR1 terlalu pendek".to_string());
    }
    if &data[0..16] != &RAKNET_MAGIC {
        return Err("magic tidak cocok OCR1".to_string());
    }
    let pid = data[16];
    if pid != RAKNET_OPEN_CONNECTION_REQUEST_1 {
        return Ok(());
    }
    // Offline ping id diambil dari data
    let _ping_id = if data.len() >= 25 {
        rn_read_be_u64(data, 17)
    } else {
        0
    };
    // Client GUID (offset 25 setelah magic+pid+ping_id)
    let _client_guid = if data.len() >= 33 {
        rn_read_be_u64(data, 25)
    } else {
        0
    };

    // Buat respons OpenConnectionReply1 (0x06)
    let mut out = Vec::new();
    out.extend_from_slice(&RAKNET_MAGIC);
    out.push(RAKNET_OPEN_CONNECTION_RESPONSE_1);
    rn_write_be_u64(&mut out, 0); // server guid placeholder
    // Security: isi cookie sederhana (client harus mengembalikan di OCR2)
    let cookie: u32 = 0xDEAD_BEEF;
    rn_write_be_u32(&mut out, cookie);
    // MTU size (1400 byte standar)
    rn_write_be_u16(&mut out, 1400);

    sock.send_to(&out, src).map_err(|e| e.to_string())?;
    log_event(&format!("[raknet] OCR1→OCR1Resp ke {}", src));
    Ok(())
}

fn raknet_handle_open_connection_request_2(
    sock: &std::net::UdpSocket,
    data: &[u8],
    src: std::net::SocketAddr,
) -> Result<(), String> {
    if data.len() < 17 {
        return Err("OCR2 terlalu pendek".to_string());
    }
    if &data[0..16] != &RAKNET_MAGIC {
        return Err("magic tidak cocok OCR2".to_string());
    }
    let pid = data[16];
    if pid != RAKNET_OPEN_CONNECTION_REQUEST_2 {
        return Ok(());
    }
    // Simpan klien ke registry
    let mut clients = raknet_clients();
    let client = clients.entry(src).or_insert_with(|| RakNetClient::new(src));
    client.connected = true;
    client.last_activity = std::time::Instant::now();
    drop(clients);

    // Kirim OpenConnectionResponse2 (0x08)
    let mut out = Vec::new();
    out.extend_from_slice(&RAKNET_MAGIC);
    out.push(RAKNET_OPEN_CONNECTION_RESPONSE_2);
    rn_write_be_u64(&mut out, 0); // server guid
    // Client address + port (system address)
    rn_write_be_u32(&mut out, 0); // placeholder system address index
    rn_write_be_u16(&mut out, src.port());
    // MTU
    rn_write_be_u16(&mut out, 1400);
    // Encryption off
    out.push(0);

    sock.send_to(&out, src).map_err(|e| e.to_string())?;
    log_event(&format!("[raknet] OCR2→OCR2Resp ke {} (terhubung)", src));
    Ok(())
}

fn raknet_handle_connection_request(
    sock: &std::net::UdpSocket,
    data: &[u8],
    src: std::net::SocketAddr,
) -> Result<(), String> {
    if data.len() < 17 {
        return Err("ConnectionRequest terlalu pendek".to_string());
    }
    if &data[0..16] != &RAKNET_MAGIC {
        return Err("magic tidak cocok CR".to_string());
    }
    let pid = data[16];
    if pid != RAKNET_CONNECTION_REQUEST {
        return Ok(());
    }
    // Kirim Connect (0x0F) - koneksi diterima
    let mut out = Vec::new();
    out.extend_from_slice(&RAKNET_MAGIC);
    out.push(RAKNET_CONNECTION_ACCEPTED);
    rn_write_be_u64(&mut out, 0); // server guid
    // System address index + port
    rn_write_be_u32(&mut out, 0);
    rn_write_be_u16(&mut out, src.port());
    // Outgoing bandwidth, incoming bandwidth (0 = unlimited)
    rn_write_be_u32(&mut out, 0);
    rn_write_be_u32(&mut out, 0);

    sock.send_to(&out, src).map_err(|e| e.to_string())?;
    // Tandai klien sebagai terhubung sepenuhnya
    {
        let mut clients = raknet_clients();
        if let Some(c) = clients.get_mut(&src) {
            c.connected = true;
            c.last_activity = std::time::Instant::now();
        }
    }
    log_event(&format!("[raknet] CR→Connect ke {} (sesi aktif)", src));
    Ok(())
}

// ========== Routing paket RakNet online ==========

fn raknet_handle_online_packet(
    _sock: &std::net::UdpSocket,
    data: &[u8],
    src: std::net::SocketAddr,
    sock_ref: &std::net::UdpSocket,
    peers: &std::sync::Arc<std::sync::Mutex<PeerMap>>,
) -> Result<(), String> {
    if data.len() < 17 {
        return Err("online paket terlalu pendek".to_string());
    }
    if &data[0..16] != &RAKNET_MAGIC {
        return Err("magic tidak cocok online".to_string());
    }
    let pid = data[16];
    let payload = &data[17..];

    // Perbarui aktivitas klien
    {
        let mut clients = raknet_clients();
        if let Some(c) = clients.get_mut(&src) {
            c.last_activity = std::time::Instant::now();
        }
    }

    match pid {
        RAKNET_DATAGRAM_RELIABLE | RAKNET_DATAGRAM_RELIABLE_ORDERED | RAKNET_DATAGRAM_RELIABLE_SEQUENCED | RAKNET_DATAGRAM_UNRELIABLE | RAKNET_DATAGRAM_UNRELIABLE_SEQUENCED => {
            // Ekstrak payload Bedrock (setelah header reliability: sequence(2) + ack(8) + ...)
            // Untuk saat ini, asumsikan payload game dimulai segera setelah pid.
            // Bedrock: sequence(2) + length(2) atau hanya sequence(2) tergantung tipe.
            let game_payload = if payload.len() >= 2 {
                // Skip sequence number (2 byte LE)
                &payload[2..]
            } else {
                payload
            };
            // Forward ke game handler sebagai paket Bedrock biasa
            let _ = game_handle_inner(sock_ref, game_payload, src, peers);
            Ok(())
        }
        RAKNET_DATAGRAM_RELIABLE_ACK => {
            // Hanya terima ACK, tidak perlu merespons
            Ok(())
        }
        _ => {
            log_event(&format!("[raknet] paket online id=0x{:02x} diabaikan", pid));
            Ok(())
        }
    }
}

// ========== Deteksi & routing utama ==========

fn is_raknet_packet(data: &[u8]) -> bool {
    data.len() >= 16 && &data[0..16] == &RAKNET_MAGIC
}

fn raknet_handle_packet(
    sock: &std::net::UdpSocket,
    data: &[u8],
    src: std::net::SocketAddr,
    peers: &std::sync::Arc<std::sync::Mutex<PeerMap>>,
) -> Result<(), String> {
    if data.len() < 17 {
        return Err("paket terlalu pendek".to_string());
    }
    let pid = data[16];
    match pid {
        RAKNET_OFFLINE_PING_ID => raknet_handle_offline_ping(sock, data, src),
        RAKNET_OPEN_CONNECTION_REQUEST_1 => raknet_handle_open_connection_request_1(sock, data, src),
        RAKNET_OPEN_CONNECTION_REQUEST_2 => raknet_handle_open_connection_request_2(sock, data, src),
        RAKNET_CONNECTION_REQUEST => raknet_handle_connection_request(sock, data, src),
        RAKNET_DATAGRAM_RELIABLE | RAKNET_DATAGRAM_RELIABLE_ORDERED | RAKNET_DATAGRAM_RELIABLE_SEQUENCED
        | RAKNET_DATAGRAM_UNRELIABLE | RAKNET_DATAGRAM_UNRELIABLE_SEQUENCED
        | RAKNET_DATAGRAM_RELIABLE_ACK => {
            raknet_handle_online_packet(sock, data, src, sock, peers)
        }
        _ => Ok(()),
    }
}

// ========== Wrapper untuk game handler (bedrock packet via RakNet) ==========

fn game_handle_inner(
    sock: &std::net::UdpSocket,
    payload: &[u8],
    src: std::net::SocketAddr,
    peers: &std::sync::Arc<std::sync::Mutex<PeerMap>>,
) -> Result<(), String> {
    if payload.is_empty() {
        return Ok(());
    }
    let pid = payload[0];
    let pbody = &payload[1..];
    // Gabungkan dengan format paket Bedrock yang sudah ada: id + payload
    // game_handle sudah menangani id u32 + payload; kita buat wrapper.
    let mut game_msg = Vec::new();
    game_msg.push(pid);
    game_msg.extend_from_slice(pbody);
    // Panggil game_handle dengan format paket Bedrock mentah
    // game_handle expects: id u32, payload; kita pakai varian sederhana
    // Untuk saat ini, langsung panggil handle melalui game_handle dengan wrapper.
    // Kita perlu memanggil game_handle yang ada. Karena signature-nya berbeda,
    // kita akan menangani paket-paket penting di sini.
    match pid as u32 {
        PK_LOGIN => {
            // Login lewat RakNet: parse sederhana
            let _ = pbody;
            log_event(&format!("[raknet] Login paket dari {}", src));
            // Balas PlayStatus LoginSuccess
            let mut p = vec![];
            p.extend_from_slice(&0i32.to_le_bytes());
            // Kirim via RakNet reliable datagram
            send_raknet_game_packet(sock, src, PK_PLAY_STATUS, &p, peers)?;
        }
        PK_REQUEST_CHUNK_RADIUS => {
            let mut p = vec![];
            put_vz(&mut p, 8);
            send_raknet_game_packet(sock, src, PK_CHUNK_RADIUS_UPDATED, &p, peers)?;
        }
        PK_NETWORK_SETTINGS => {
            // Abaikan (sudah ditangani handshake)
        }
        PK_TEXT => {
            log_event(&format!("[raknet] Text paket dari {}", src));
        }
        PK_SUBCHUNK_REQUEST => {
            // Balas semua udara
            let mut p = vec![];
            p.push(0);
            put_vz(&mut p, 0);
            put_i32(&mut p, 0);
            put_i32(&mut p, 0);
            put_i32(&mut p, 0);
            put_uv32(&mut p, 0);
            for _ in 0..1 {
                p.push(0); p.push(0); p.push(6); p.push(0); p.push(0); p.push(0); p.push(0); p.push(0); p.push(0); p.push(0);
            }
            send_raknet_game_packet(sock, src, PK_SUBCHUNK, &p, peers)?;
        }
        _ => {
            log_event(&format!("[raknet] paket game id={} diabaikan", pid));
        }
    }
    Ok(())
}

fn send_raknet_game_packet(
    sock: &std::net::UdpSocket,
    src: std::net::SocketAddr,
    pid: u32,
    payload: &[u8],
    _peers: &std::sync::Arc<std::sync::Mutex<PeerMap>>,
) -> Result<(), String> {
    // Bangun paket Bedrock: varuint id + payload
    let mut inner = Vec::new();
    pk_put_varuint32(&mut inner, pid);
    inner.extend_from_slice(payload);
    // Framing Bedrock: 0xff + varuint length + data
    let mut framed = vec![0xffu8];
    framed.extend_from_slice(&pk_len_varuint(&inner));
    framed.extend_from_slice(&inner);
    // Kirim sebagai RakNet reliable datagram
    let mut out = Vec::new();
    out.extend_from_slice(&RAKNET_MAGIC);
    out.push(RAKNET_DATAGRAM_RELIABLE);
    out.extend_from_slice(&0u16.to_le_bytes()); // sequence placeholder
    out.extend_from_slice(&framed);
    sock.send_to(&out, src).map_err(|e| e.to_string())?;
    Ok(())
}

// ========== Integrasi ke UDP listener ==========

fn udp_packet_raknet_or_dtls(
    sock: &std::net::UdpSocket,
    data: &[u8],
    src: std::net::SocketAddr,
    sess: &std::sync::Arc<std::sync::Mutex<std::collections::HashMap<std::string::String, Session>>>,
    op: &OpKeyRef,
    peers: &std::sync::Arc<std::sync::Mutex<PeerMap>>,
) -> Result<(), String> {
    if is_raknet_packet(data) {
        return raknet_handle_packet(sock, data, src, peers);
    }
    // Bukan RakNet → anggap DTLS/ICE (kode lama)
    udp_packet(sock, data, src, sess, op, peers)
}

// ===================== UDP: ICE + DTLS =====================
// 1) STUN: jawab setiap binding request supaya uji konektivitas ICE berhasil.
// 2) DTLS: setelah ICE lolos, kita (a=setup:active) mengirim ClientHello.
type PeerMap = std::collections::HashMap<std::net::SocketAddr, DtlsPeer>;

fn udp_packet(
    sock: &std::net::UdpSocket,
    data: &[u8],
    src: std::net::SocketAddr,
    sess: &Arc<Mutex<HashMap<String, Session>>>,
    op: &OpKeyRef,
    peer: &Arc<Mutex<PeerMap>>,
) -> Result<(), String> {
    if std::env::var("BRS_UDP_DEBUG").is_ok() {
        println!("[core] UDP {} byte dari {} data={:02x?}", data.len(), src, &data[..data.len().min(16)]);
    }
    if looks_like_stun(data) {
        if let Some(m) = stun_parse(data) {
            // kelas STUN: bit 0x0100 = request; 0x0100<<1 = success response
            let is_req = (m.msg_type & 0x0110) == 0x0000;
            if is_req {
                let pwd = {
                    let g = sess.lock().map_err(|e| e.to_string())?;
                    // Coba semua session untuk mencocokkan local_pwd (STUN auth)
                    g.values()
                        .find_map(|s| if s.offer.local_pwd.is_empty() { None } else { Some(s.offer.local_pwd.clone()) })
                        .unwrap_or_else(|| "empty-password-empty".to_string())
                };
                let ip4 = match src {
                    std::net::SocketAddr::V4(a) => a.ip().octets(),
                    _ => [127, 0, 0, 1],
                };
                let resp = stun_binding_success(&m, ip4, src.port(), &pwd);
                sock.send_to(&resp, src).map_err(|e| e.to_string())?;
                let mut g = peer.lock().map_err(|e| e.to_string())?;
                if !g.contains_key(&src) {
                    // SDP answer kita a=setup:active -> kita adalah DTLS client.
                    let mut np = DtlsPeer::new(op.pv_key, op.cert.clone());
                    let ch = np.first_flight();
                    let _ = sock.send_to(&ch, src);
                    g.insert(src, np);
                    println!("[core] DTLS: ClientHello terkirim ke {}", src);
                }
                return Ok(());
            }
        }
        return Ok(());
    }
    let recs = parse_records(data);
    if recs.is_empty() {
        return Ok(());
    }
    let mut g = peer.lock().map_err(|e| e.to_string())?;
    if let Some(np) = g.get_mut(&src) {
        let mut replies = np.handle(data);
        // DTLS selesai -> SCTP mulai
        replies.extend(np.after_handshake());
        for r in replies {
            let _ = sock.send_to(&r, src);
            println!("[core] DTLS: balasan {} byte ke {}", r.len(), src);
        }
        // pesan game dari data channel reliable
        if !np.sctp.inbox.is_empty() {
            let msgs = std::mem::take(&mut np.sctp.inbox);
            for m in &msgs {
                if let Err(e) = game_message(np, m, sock, src, &peer) {
                    eprintln!("[core] game: {}", e);
                }
            }
        }
    }
    Ok(())
}


// ===================== SCTP (RFC 4960) + DCEP (RFC 8832) =====================
// Data channel WebRTC: SCTP di atas DTLS, lalu DCEP untuk membuka channel.
// Semuanya hasil inversi sendiri: CRC32C, chunk INIT/ACK/COOKIE/DATA/SACK,
// DCEP (DATA_CHANNEL_OPEN/ACK) dan framing pesan NetherNet 1 byte header.

const CHUNK_DATA: u8 = 0;
const CHUNK_INIT: u8 = 1;
const CHUNK_INIT_ACK: u8 = 2;
const CHUNK_SACK: u8 = 3;
const CHUNK_HEARTBEAT: u8 = 4;
const CHUNK_HEARTBEAT_ACK: u8 = 5;
const CHUNK_ABORT: u8 = 6;
const CHUNK_SHUTDOWN: u8 = 7;
const CHUNK_COOKIE_ECHO: u8 = 10;
const CHUNK_COOKIE_ACK: u8 = 11;

// PPID payload protocol SCTP untuk WebRTC
pub const PPID_DCEP: u32 = 50; // WebRTC Control (DATA_CHANNEL_OPEN, ACK)
pub const PPID_STRING: u32 = 51; // WebRTC String
pub const PPID_BINARY: u32 = 53; // WebRTC Binary

// CRC32C (Castagnoli) — dipakai checksum SCTP (bukan CRC-32 zip).
fn crc32c(mut crc: u32, b: u8) -> u32 {
    crc ^= b as u32;
    for _ in 0..8 {
        let mask = (crc & 1).wrapping_neg();
        crc = (crc >> 1) ^ (0x82F6_3B78 & mask);
    }
    crc
}

// helper umum chunk SCTP: type(1)+flags(1)+length(2)+body, panjang termasuk padding
fn sctp_chunk(t: u8, flags: u8, body: &[u8]) -> Vec<u8> {
    let mut c = vec![t, flags];
    let n = 4 + body.len();
    sctp_put16(&mut c, ((n + 3) / 4 * 4) as u16);
    c.extend_from_slice(body);
    while c.len() % 4 != 0 {
        c.push(0);
    }
    c
}

fn sctp_put16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_be_bytes());
}
fn sctp_put32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_be_bytes());
}

#[derive(Clone)]
pub struct DataChannel {
    pub sid: u16,
    pub label: String,
    pub ch_type: u8,
    pub acked: bool,
}

// satu asosiasi SCTP (dummy port 5000 di kedua sisi, seperti WebRTC)
#[derive(Clone)]
pub struct SctpPeer {
    pub my_port: u16,
    pub peer_port: u16,
    pub vtag: u32,
    pub a_rwnd: u32,
    pub tsn: u32,
    pub peer_tsn: u32,
    pub peer_tag: u32,
    pub established: bool,
    pub sent_init: bool,
    pub got_init_ack: bool,
    pub sent_cookie_ack: bool,
    pub channels: Vec<DataChannel>,
    // reassembly pesan NetherNet (header 1 byte = sisa fragmen)
    pub frag_remaining: u8,
    pub frag_buf: Vec<u8>,
    pub frag_active: bool,
    pub frag_sid: u8,
    // pesan game utuh yang menunggu diproses
    pub inbox: Vec<Vec<u8>>,
}

impl SctpPeer {
    pub fn new() -> SctpPeer {
        SctpPeer {
            my_port: 5000,
            peer_port: 5000,
            vtag: 0x5a5a_5a5a,
            a_rwnd: 5 << 20,
            tsn: 1,
            peer_tsn: 0,
            peer_tag: 0,
            established: false,
            sent_init: false,
            got_init_ack: false,
            sent_cookie_ack: false,
            channels: vec![],
            frag_remaining: 0,
            frag_buf: vec![],
            frag_active: false,
            frag_sid: 0,
            inbox: vec![],
        }
    }

    pub fn reliable_sid(&self) -> Option<u16> {
        self.channels
            .iter()
            .find(|c| c.label == "ReliableDataChannel")
            .map(|c| c.sid)
    }

    // parameter TLV SCTP (tipe 2 byte + panjang 2 byte + body, padding 4)
    pub fn sctp_param(t: u16, body: &[u8]) -> Vec<u8> {
        let n = 4 + body.len();
        let mut v = vec![];
        sctp_put16(&mut v, t);
        sctp_put16(&mut v, ((n + 3) / 4 * 4) as u16);
        v.extend_from_slice(body);
        while v.len() % 4 != 0 {
            v.push(0);
        }
        v
    }

    // bangun paket SCTP (checksum dihitung di akhir)
    fn packet(&self, chunks: &[Vec<u8>]) -> Vec<u8> {
        let mut p = vec![];
        sctp_put16(&mut p, self.my_port);
        sctp_put16(&mut p, self.peer_port);
        sctp_put32(&mut p, self.vtag);
        sctp_put32(&mut p, 0); // checksum diisi nanti
        for c in chunks {
            p.extend_from_slice(c);
        }
        let mut crc: u32 = 0xffff_ffff;
        for &b in &p {
            crc = crc32c(crc, b);
        }
        let cs = !crc;
        p[8..12].copy_from_slice(&cs.to_be_bytes());
        p
    }


    pub fn init_chunk(&mut self) -> Vec<u8> {
        let mut params = vec![];
        params.extend_from_slice(&SctpPeer::sctp_param(11, &[])); // supported extensions
        let mut os = vec![];
        sctp_put32(&mut os, 16);
        params.extend_from_slice(&SctpPeer::sctp_param(0x8001, &os)); // outbound streams
        let mut is = vec![];
        sctp_put32(&mut is, 16);
        params.extend_from_slice(&SctpPeer::sctp_param(0x8002, &is)); // inbound streams
        let mut b = vec![];
        sctp_put32(&mut b, self.vtag); // initiate tag
        sctp_put32(&mut b, self.a_rwnd);
        sctp_put16(&mut b, 16); // outbound streams
        sctp_put16(&mut b, 16); // inbound streams
        sctp_put32(&mut b, self.tsn); // initial tsn
        b.extend_from_slice(&params);
        let c = sctp_chunk(CHUNK_INIT, 0, &b);
        c
    }

    pub fn init_ack_chunk(&mut self, cookie: &[u8]) -> Vec<u8> {
        let mut params = vec![];
        params.extend_from_slice(&SctpPeer::sctp_param(11, &[]));
        let mut os = vec![];
        sctp_put32(&mut os, 16);
        params.extend_from_slice(&SctpPeer::sctp_param(0x8001, &os));
        let mut is = vec![];
        sctp_put32(&mut is, 16);
        params.extend_from_slice(&SctpPeer::sctp_param(0x8002, &is));
        params.extend_from_slice(&SctpPeer::sctp_param(7, cookie)); // state cookie
        let mut b = vec![];
        sctp_put32(&mut b, self.vtag);
        sctp_put32(&mut b, self.a_rwnd);
        sctp_put16(&mut b, 16);
        sctp_put16(&mut b, 16);
        sctp_put32(&mut b, self.tsn);
        b.extend_from_slice(&params);
        let c = sctp_chunk(CHUNK_INIT_ACK, 0, &b);
        c
    }

    pub fn cookie_echo_chunk(&self, cookie: &[u8]) -> Vec<u8> {
        sctp_chunk(CHUNK_COOKIE_ECHO, 0, cookie)
    }

    pub fn cookie_ack_chunk() -> Vec<u8> {
        sctp_chunk(CHUNK_COOKIE_ACK, 0, &[])
    }

    pub fn sack_chunk(&self) -> Vec<u8> {
        let mut b = vec![];
        sctp_put32(&mut b, self.peer_tsn.wrapping_sub(1)); // cumulative ack
        sctp_put32(&mut b, self.a_rwnd);
        sctp_put16(&mut b, 0); // gap ack blocks
        sctp_put16(&mut b, 0); // duplicate tsn
        sctp_chunk(CHUNK_SACK, 0, &b)
    }

    pub fn heartbeat_chunk() -> Vec<u8> {
        let info = vec![0u8; 0];
        let mut pb = vec![];
        sctp_put16(&mut pb, 1); // parameter heartbeat info
        sctp_put16(&mut pb, ((4 + info.len() + 3) / 4 * 4) as u16);
        pb.extend_from_slice(&info);
        while pb.len() % 4 != 0 {
            pb.push(0);
        }
        sctp_chunk(CHUNK_HEARTBEAT, 0, &pb)
    }

    // kirim data pada stream tertentu; ppid menentukan payload protocol
    pub fn data_chunk(&mut self, sid: u16, ppid: u32, payload: &[u8], unordered: bool) -> Vec<u8> {
        let flags = if unordered { 0x07u8 } else { 0x03u8 }; // B|E (+U)
        let mut b = vec![];
        sctp_put32(&mut b, self.tsn);
        sctp_put16(&mut b, sid);
        sctp_put16(&mut b, 0); // stream sequence
        sctp_put32(&mut b, ppid);
        b.extend_from_slice(payload);
        let c = sctp_chunk(CHUNK_DATA, flags, &b);
        self.tsn = self.tsn.wrapping_add(1);
        c
    }

    // DCEP: DATA_CHANNEL_ACK
    pub fn dcep_ack_bytes() -> Vec<u8> {
        let mut b = vec![0x02u8]; // DATA_CHANNEL_ACK
        b.extend_from_slice(&[0x00, 0x00]); // message stream
        b
    }

    // pesan dari data channel: header 1 byte = sisa fragmen
    pub fn nethernet_deliver(&mut self, sid: u16, ppid: u32, payload: &[u8]) {
        if payload.is_empty() {
            return;
        }
        // klien mengirim batch game langsung (dimulai marker kompresi 0xff = tanpa kompresi)
        if payload[0] == 0xff {
            if ppid != PPID_DCEP {
                self.inbox.push(payload.to_vec());
            }
            return;
        }
        let seg = payload[0];
        let data = &payload[1..];
        if seg > 0 {
            if !self.frag_active || sid as u8 != self.frag_sid {
                self.frag_active = true;
                self.frag_sid = sid as u8;
                self.frag_buf.clear();
            }
            self.frag_remaining = seg;
            self.frag_buf.extend_from_slice(data);
            if self.frag_remaining > 0 {
                self.frag_remaining -= 1;
            }
            return;
        }
        // seg == 0: pesan utuh atau fragmen terakhir
        let mut full = vec![];
        if self.frag_active && !self.frag_buf.is_empty() {
            full.extend_from_slice(&self.frag_buf);
            self.frag_active = false;
            self.frag_buf.clear();
            self.frag_remaining = 0;
        }
        full.extend_from_slice(data);
        if ppid != PPID_DCEP && !full.is_empty() {
            self.inbox.push(full);
        }
    }

    // proses satu paket SCTP masuk; balas = daftar paket SCTP keluar
    pub fn handle(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        let mut out = vec![];
        if data.len() < 12 {
            return out;
        }
        for (t, body) in sctp_parse_chunks(data) {
            match t {
                CHUNK_INIT => {
                    let peer_tag = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                    let peer_tsn = u32::from_be_bytes([body[12], body[13], body[14], body[15]]);
                    self.peer_tag = peer_tag;
                    self.peer_tsn = peer_tsn;
                    let cookie = [self.vtag, peer_tag, peer_tsn]
                        .iter()
                        .flat_map(|x| x.to_be_bytes())
                        .collect::<Vec<u8>>();
                    let ck = self.init_ack_chunk(&cookie);
                    out.push(self.packet(&[ck]));
                    // kita juga mengirim INIT bila belum (asosiasi dua arah)
                    if !self.sent_init {
                        self.sent_init = true;
                        let ic = self.init_chunk();
                        let p2 = self.packet(&[ic]);
                        out.push(p2);
                    }
                    self.established = true; // siap menerima data (menunggu cookie echo)
                }
                CHUNK_INIT_ACK => {
                    let peer_tag = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                    self.peer_tag = peer_tag;
                    self.got_init_ack = true;
                    // ambil cookie dari params lalu balas COOKIE_ECHO
                    if let Some(cookie) = sctp_find_param(7, &body[20..]) {
                        let ce = self.cookie_echo_chunk(&cookie);
                        out.push(self.packet(&[ce]));
                    }
                }
                CHUNK_COOKIE_ECHO => {
                    let ca = SctpPeer::cookie_ack_chunk();
                    out.push(self.packet(&[ca]));
                    self.sent_cookie_ack = true;
                    self.established = true;
                }
                CHUNK_COOKIE_ACK => {
                    self.established = true;
                }
                CHUNK_SACK => {}
                CHUNK_HEARTBEAT => {
                    let info = vec![];
                    let mut pb = vec![];
                    sctp_put16(&mut pb, 1);
                    sctp_put16(&mut pb, ((4 + info.len() + 3) / 4 * 4) as u16);
                    pb.extend_from_slice(&info);
                    while pb.len() % 4 != 0 {
                        pb.push(0);
                    }
                    out.push(self.packet(&[sctp_chunk(CHUNK_HEARTBEAT_ACK, 0, &pb)]));
                }
                CHUNK_HEARTBEAT_ACK => {}
                CHUNK_DATA => {
                    if body.len() < 12 {
                        continue;
                    }
                    let tsn = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                    let sid = u16::from_be_bytes([body[4], body[5]]);
                    let ppid = u32::from_be_bytes([body[8], body[9], body[10], body[11]]);
                    let payload = &body[12..];
                    if tsn == self.peer_tsn {
                        self.peer_tsn = self.peer_tsn.wrapping_add(1);
                        if ppid == PPID_DCEP {
                            if let Some(d) = sctp_parse_dcep(payload) {
                                match d {
                                    DcepMsg::Open(_sid2, ch_type, label) => {
                                        if !self.channels.iter().any(|c| c.label == label) {
                                            self.channels.push(DataChannel {
                                                sid,
                                                label: label.clone(),
                                                ch_type,
                                                acked: true,
                                            });
                                        }
                                        let ack = self.data_chunk(sid, PPID_DCEP, &SctpPeer::dcep_ack_bytes(), false);
                                        out.push(self.packet(&[ack]));
                                        println!("[core] data channel '{}' terbuka (stream {})", label, sid);
                                    }
                                    DcepMsg::Ack => {}
                                }
                            }
                        } else {
                            self.nethernet_deliver(sid, ppid, payload);
                        }
                        // SACK agar peer tahu paket diterima
                        let sk = self.sack_chunk();
                        out.push(self.packet(&[sk]));
                    }
                }
                _ => {}
            }
        }
        out
    }

    // kirim pesan game ke data channel reliable (atau unreliable bila dipilih)
    pub fn send_message(&mut self, payload: &[u8], reliable: bool) -> Vec<Vec<u8>> {
        let sid = if reliable {
            self.channels
                .iter()
                .find(|c| c.label == "ReliableDataChannel")
                .map(|c| c.sid)
        } else {
            self.channels
                .iter()
                .find(|c| c.label == "UnreliableDataChannel")
                .map(|c| c.sid)
        };
        let sid = match sid {
            Some(s) => s,
            None => return vec![],
        };
        // pecah menjadi segment max ~10000 byte seperti NetherNet
        let segment: usize = 10000;
        let total = if payload.is_empty() {
            1
        } else {
            (payload.len() + segment - 1) / segment
        };
        let mut msgs = vec![];
        let mut remaining = total as u8 - 1;
        let mut i = 0usize;
        while i < payload.len() || (total == 1 && i == 0) {
            let end = (i + segment).min(payload.len());
            let mut m = vec![remaining];
            m.extend_from_slice(&payload[i..end]);
            let c = self.data_chunk(sid, PPID_BINARY, &m, !reliable);
            msgs.push(self.packet(&[c]));
            i = end;
            remaining = remaining.saturating_sub(1);
            if end == i && end == payload.len() && total == 1 {
                break;
            }
        }
        msgs
    }
}

// frag_sid ditambahkan ke struct SctpPeer secara terpisah di bawah.
pub struct DcepLabel {
    pub sid: u16,
    pub label: String,
    pub ch_type: u8,
}

// parser: daftar (tipe chunk, body)
pub fn sctp_parse_chunks(p: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut out = vec![];
    if p.len() < 12 {
        return out;
    }
    let mut i = 12;
    while i + 4 <= p.len() {
        let t = p[i];
        let len = u16::from_be_bytes([p[i + 2], p[i + 3]]) as usize;
        if len < 4 || i + len > p.len() {
            break;
        }
        out.push((t, p[i + 4..i + len].to_vec()));
        i += (len + 3) & !3;
    }
    out
}

// cari parameter TLV di dalam chunk (setelah 20 byte header INIT)
pub fn sctp_find_param(want: u16, params: &[u8]) -> Option<Vec<u8>> {
    let mut i = 0;
    while i + 4 <= params.len() {
        let t = u16::from_be_bytes([params[i], params[i + 1]]);
        let l = u16::from_be_bytes([params[i + 2], params[i + 3]]) as usize;
        if l < 4 || i + l > params.len() {
            return None;
        }
        if t == want {
            return Some(params[i + 4..i + l].to_vec());
        }
        i += (l + 3) & !3;
    }
    None
}

pub enum DcepMsg {
    Open(u16, u8, String),
    Ack,
}

// ===================== game session (protokol Bedrock/NetherNet) =====================

// header paket game: varuint32 (id | sender << 10 | target << 12)
fn pk_put_varuint32(v: &mut Vec<u8>, x: u32) {
    let mut x = x;
    while x > 0x7f {
        v.push((x as u8) | 0x80);
        x >>= 7;
    }
    v.push(x as u8);
}

fn pk_get_varuint32(p: &[u8], pos: &mut usize) -> Option<u32> {
    let mut result: u32 = 0;
    let mut shift = 0u32;
    for _ in 0..5 {
        if *pos >= p.len() {
            return None;
        }
        let b = p[*pos];
        *pos += 1;
        result |= ((b & 0x7f) as u32) << shift;
        if b & 0x80 == 0 {
            return Some(result);
        }
        shift += 7;
    }
    None
}

fn put_uv32(v: &mut Vec<u8>, x: u32) {
    pk_put_varuint32(v, x);
}

// string Bedrock: varuint32 panjang + byte UTF-8
fn put_gstr(v: &mut Vec<u8>, s: &str) {
    put_uv32(v, s.len() as u32);
    v.extend_from_slice(s.as_bytes());
}

fn get_gstr(p: &[u8], pos: &mut usize) -> Option<String> {
    let l = pk_get_varuint32(p, pos)? as usize;
    if *pos + l > p.len() {
        return None;
    }
    let s = String::from_utf8_lossy(&p[*pos..*pos + l]).to_string();
    *pos += l;
    Some(s)
}

// baca pesan NetherNet -> (id paket, payload)
fn unpack_game_message(msg: &[u8]) -> Option<(u32, Vec<u8>)> {
    let mut pos = 0usize;
    let hdr = pk_get_varuint32(msg, &mut pos)?;
    let id = hdr & 0x3ff;
    Some((id, msg[pos..].to_vec()))
}

// panjang paket sebagai varuint32 di depan (mengikuti framing batch RakNet)
fn pk_len_varuint(body: &[u8]) -> Vec<u8> {
    let mut v = vec![];
    pk_put_varuint32(&mut v, body.len() as u32);
    v
}

// kirim satu paket game (tanpa kompresi: threshold 0, marker 0xff)
fn send_game_packet(peer: &mut DtlsPeer, sock: &std::net::UdpSocket, src: std::net::SocketAddr, id: u32, payload: &[u8]) -> Result<(), String> {
    let sid = peer
        .sctp
        .reliable_sid()
        .ok_or_else(|| "data channel belum siap".to_string())?;
    let mut inner = vec![];
    pk_put_varuint32(&mut inner, id);
    inner.extend_from_slice(payload);
    let mut framed = vec![];
    framed.push(0xffu8); // kompresi: none
    framed.extend_from_slice(&pk_len_varuint(&inner));
    framed.extend_from_slice(&inner);
    let chunk = peer.sctp.data_chunk(sid, PPID_BINARY, &framed, false);
    let pkt = peer.sctp.packet(&[chunk]);
    let rec = peer.enc_app(&pkt);
    sock.send_to(&rec, src).map_err(|e| e.to_string())?;
    Ok(())
}

// status sesi login
#[derive(Clone)]
pub struct GameStep {
    pub stage: u8, // 0=awal 1=tunggu login 2=sedang join 3=di dunia
    pub threshold: u16,
    pub name: String,
    pub uuid: String,
    pub xuid: String,
    pub entity_id: i64,
    pub protocol: u32,
}

pub fn game_message(
    peer: &mut DtlsPeer,
    msg: &[u8],
    sock: &std::net::UdpSocket,
    src: std::net::SocketAddr,
    peers: &Arc<Mutex<PeerMap>>,
) -> Result<(), String> {
    // batch: [marker kompresi][varuint panjang][paket game...]
    let mut body: &[u8] = msg;
    if msg.first() == Some(&0xff) {
        let mut pos = 1usize;
        if let Some(_l) = pk_get_varuint32(msg, &mut pos) {
            body = &msg[pos..];
        }
    }
    let (id, payload) = unpack_game_message(body).ok_or_else(|| "pesan game rusak".to_string())?;
    game_handle(peer, id, &payload, sock, src, peers)
}



// ===================== urutan login paket Bedrock =====================
// ID paket protokol 2225 (1.26.x) hasil analisa statis sendiri.
const PK_LOGIN: u32 = 1;
const PK_PLAY_STATUS: u32 = 2;
const PK_DISCONNECT: u32 = 5;
const PK_RESPONSE: u32 = 8;
const PK_STACK: u32 = 7;
const PK_START_GAME: u32 = 11;
const PK_TEXT: u32 = 9;
const PK_NETWORK_SETTINGS: u32 = 143;
const PK_RESOURCE_PACKS_INFO: u32 = 6;
const PK_ITEM_REGISTRY: u32 = 162;
const PK_GAME_RULES: u32 = 72;
const PK_ACTOR_IDS: u32 = 119;
const PK_DIMENSION_DATA: u32 = 180;
const PK_BIOME_DEF: u32 = 122;
const PK_VOXEL_SHAPES: u32 = 337;
const PK_JIGSAW: u32 = 313;
const PK_LEVEL_CHUNK: u32 = 58;
const PK_NETWORK_CHUNK_PUBLISHER: u32 = 121;
const PK_SET_LOCAL_PLAYER: u32 = 113;
const PK_REQUEST_CHUNK_RADIUS: u32 = 69;
const PK_CHUNK_RADIUS_UPDATED: u32 = 70;
const PK_PLAYER_LIST: u32 = 63;
const PK_SUBCHUNK: u32 = 174;
const PK_SUBCHUNK_REQUEST: u32 = 175;

// Paket gameplay (dari analisa protokol Bedrock 1.26.x — perlu diverifikasi
// terhadap klien MCPE asli; nilai ini adalah estimasi awal).
const PK_PLAYER_AUTH_INPUT: u32 = 85;  // gerakan pemain dari klien
const PK_INVENTORY_TRANSACTION: u32 = 73;  // pecah/pasang blok
const PK_COMMAND_REQUEST: u32 = 84;  // perintah /give, /tp, dst.
const PK_ADD_ACTOR: u32 = 81;   // menambahkan pemain/entitas ke klien lain
const PK_MOVE_ACTOR: u32 = 87;  // gerakkan pemain/entitas di klien lain
const PK_REMOVE_ACTOR: u32 = 86; // hapus pemain/entitas dari klien lain

fn put_f32(v: &mut Vec<u8>, x: f32) {
    v.extend_from_slice(&x.to_le_bytes());
}

// varint LEB128 unsigned + zigzag (protokol Bedrock)
fn put_uv(v: &mut Vec<u8>, mut x: u64) {
    while x > 0x7f {
        v.push((x as u8) | 0x80);
        x >>= 7;
    }
    v.push(x as u8);
}
fn put_vz(v: &mut Vec<u8>, x: i64) {
    put_uv(v, ((x << 1) ^ (x >> 63)) as u64);
}
fn get_uv(p: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result: u64 = 0;
    let mut shift = 0u32;
    for _ in 0..10 {
        if *pos >= p.len() {
            return None;
        }
        let b = p[*pos];
        *pos += 1;
        result |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Some(result);
        }
        shift += 7;
    }
    None
}
fn get_vz(p: &[u8], pos: &mut usize) -> Option<i64> {
    let u = get_uv(p, pos)?;
    Some(((u >> 1) as i64) ^ -((u & 1) as i64))
}

// -------------------- registri pemain, dunia, log --------------------
// Dipakai urutan login dan console (list/say). Semua buatan sendiri.
#[derive(Clone)]
pub struct PlayerEntry {
    pub addr: String,
    pub name: String,
    pub uuid: String,
    pub xuid: String,
    pub entity_id: u64,
    pub x: f32,   // posisi dunia (diperbarui lewat PlayerAuthInput)
    pub y: f32,
    pub z: f32,
    pub pitch: f32,
    pub yaw: f32,
}
static PLAYERS: std::sync::OnceLock<std::sync::Mutex<Vec<PlayerEntry>>> = std::sync::OnceLock::new();
static NEXT_EID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static SHUTDOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// Blok dunia yang diubah pemain (persistensi Issue #2).
// Kunci = (x, y, z), nilai = runtime id blok (0 = hapus/air).
use std::collections::HashMap;
static WORLD_BLOCKS: std::sync::OnceLock<std::sync::Mutex<HashMap<(i32, i32, i32), u32>>> = std::sync::OnceLock::new();

fn world_blocks_ref() -> std::sync::MutexGuard<'static, HashMap<(i32, i32, i32), u32>> {
    WORLD_BLOCKS
        .get_or_init(|| std::sync::Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn world_blocks_set(x: i32, y: i32, z: i32, runtime_id: u32) {
    let mut m = world_blocks_ref();
    if runtime_id == 0 {
        m.remove(&(x, y, z));
    } else {
        m.insert((x, y, z), runtime_id);
    }
}

fn world_blocks_get(x: i32, y: i32, z: i32) -> Option<u32> {
    world_blocks_ref().get(&(x, y, z)).copied()
}

fn world_blocks_path(dir: &str, world: &str) -> std::path::PathBuf {
    PathBuf::from(dir).join("worlds").join(world).join("blocks.dat")
}

fn world_blocks_save(dir: &str, world: &str) {
    let path = world_blocks_path(dir, world);
    if let Some(p) = path.parent() {
        let _ = fs::create_dir_all(p);
    }
    let m = world_blocks_ref();
    let mut lines: Vec<String> = Vec::new();
    for ((x, y, z), id) in m.iter() {
        lines.push(format!("{} {} {} {}", x, y, z, id));
    }
    let _ = fs::write(&path, lines.join("\n").as_bytes());
    log_event(&format!("[world] blok tersimpan: {} entri ke {}", m.len(), path.display()));
}

fn world_blocks_load(dir: &str, world: &str) {
    let path = world_blocks_path(dir, world);
    if let Ok(data) = fs::read_to_string(&path) {
        let mut m = world_blocks_ref();
        let mut n = 0usize;
        for line in data.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 {
                if let (Ok(x), Ok(y), Ok(z), Ok(id)) =
                    (parts[0].parse(), parts[1].parse(), parts[2].parse(), parts[3].parse())
                {
                    m.insert((x, y, z), id);
                    n += 1;
                }
            }
        }
        log_event(&format!("[world] blok dimuat: {} entri dari {}", n, path.display()));
    } else {
        log_event(&format!("[world] tidak ada blocks.dat, mulai dengan dunia baru"));
    }
}

fn players_ref() -> std::sync::MutexGuard<'static, Vec<PlayerEntry>> {
    PLAYERS
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
fn next_entity_id() -> u64 {
    NEXT_EID.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}
fn player_join(addr: &std::net::SocketAddr, name: &str, uuid: &str, xuid: &str) -> u64 {
    let eid = next_entity_id();
    let mut ps = players_ref();
    ps.retain(|p| p.addr != addr.to_string());
    ps.push(PlayerEntry {
        addr: addr.to_string(),
        name: name.to_string(),
        uuid: uuid.to_string(),
        xuid: xuid.to_string(),
        entity_id: eid,
        x: 0.0,
        y: 64.0,
        z: 0.0,
        pitch: 0.0,
        yaw: 0.0,
    });
    eid
}
fn player_leave(addr: &std::net::SocketAddr) -> Option<PlayerEntry> {
    let mut ps = players_ref();
    let a = addr.to_string();
    let i = ps.iter().position(|p| p.addr == a)?;
    Some(ps.remove(i))
}
fn players_names() -> String {
    players_ref()
        .iter()
        .map(|p| p.name.clone())
        .collect::<Vec<_>>()
        .join(", ")
}

// Baca allowlist.json -> daftar nama yang diizinkan (kosong = semua diizinkan).
fn read_allowlist(dir: &str) -> Vec<String> {
    let path = PathBuf::from(dir).join("allowlist.json");
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    match parse(&text) {
        Ok(J::Arr(v)) => v
            .iter()
            .filter_map(|e| e.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()))
            .collect(),
        _ => Vec::new(),
    }
}

// Baca permissions.json -> map nama -> level izin (default 1 = member).
fn read_permission_level(dir: &str, name: &str) -> u8 {
    let path = PathBuf::from(dir).join("permissions.json");
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return 1,
    };
    match parse(&text) {
        Ok(J::Arr(v)) => {
            for e in v {
                if let Some(n) = e.get("name").and_then(|v| v.as_str()) {
                    if n == name {
                        if let Some(J::Num(p)) = e.get("permission") {
                            return *p as u8;
                        }
                        return 1;
                    }
                }
            }
            1
        }
        _ => 1,
    }
}

// Periksa apakah pemain diizinkan join (allowlist). Jika allow-list diaktifkan
// di server.properties dan nama pemain tidak ada dalam allowlist, tolak.
fn check_allowlist(dir: &str, name: &str) -> Result<(), String> {
    let prop_path = PathBuf::from(dir).join("server.properties");
    let props = match fs::read_to_string(&prop_path) {
        Ok(t) => t,
        Err(_) => return Ok(()), // tidak ada properti -> biarkan semua
    };
    let mut allow_enabled = false;
    for line in props.lines() {
        let l = line.trim();
        if l.starts_with("allow-list=") {
            allow_enabled = l.splitn(2, '=').nth(1).unwrap_or("false") == "true";
            break;
        }
    }
    if !allow_enabled {
        return Ok(());
    }
    let allowed = read_allowlist(dir);
    if allowed.is_empty() || allowed.contains(&name.to_string()) {
        Ok(())
    } else {
        Err(format!("pemain '{}' tidak ada dalam allowlist", name))
    }
}

// antrian pesan console -> siap dibroadcast oleh thread UDP
static CHATQ: std::sync::OnceLock<std::sync::Mutex<Vec<String>>> = std::sync::OnceLock::new();
fn chat_push(line: String) {
    CHATQ
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(line);
}
fn chat_take() -> Vec<String> {
    let mut q = CHATQ
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut *q)
}

#[derive(Clone)]
pub struct WorldInfo {
    pub level_name: String,
    pub seed: i64,
    pub gamemode: u32,
    pub motd: String,
    pub version: String,
}
static WORLD: std::sync::OnceLock<std::sync::Mutex<WorldInfo>> = std::sync::OnceLock::new();
static SERVER_DIR: std::sync::OnceLock<std::sync::Mutex<String>> = std::sync::OnceLock::new();
static LOGDIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

fn world_init(info: &CoreInfo, seed: i64) {
    let w = WorldInfo {
        level_name: info.level.clone(),
        seed,
        gamemode: info.gamemode,
        motd: info.motd.clone(),
        version: info.version.clone(),
    };
    let m = WORLD.get_or_init(|| std::sync::Mutex::new(w.clone()));
    *m.lock().unwrap_or_else(|e| e.into_inner()) = w;
}
// versi engine yang dikirim ke klien mengikuti protokol yang dinegosiasi
fn version_for_protocol(p: u32) -> String {
    if p >= 2259 {
        "1.26.71.1".to_string()
    } else {
        "1.26.60".to_string()
    }
}

fn world_ref() -> std::sync::MutexGuard<'static, WorldInfo> {
    let d = WorldInfo {
        level_name: "Bedrock level".to_string(),
        seed: 0,
        gamemode: 0,
        motd: "Server brs".to_string(),
        version: "1.26.60".to_string(),
    };
    WORLD
        .get_or_init(|| std::sync::Mutex::new(d))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
fn log_init(dir: &Path) {
    let logs = dir.join("logs");
    let _ = fs::create_dir_all(&logs);
    let _ = LOGDIR.set(logs);
}
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}
fn stamp() -> String {
    let t = now_secs();
    let (y, m, d) = civil_from_days((t / 86400) as i64);
    let sec = t % 86400;
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        y,
        m,
        d,
        sec / 3600,
        (sec % 3600) / 60,
        sec % 60
    )
}
pub fn log_event(msg: &str) {
    println!("{}", msg);
    let ts = stamp();
    if let Some(d) = LOGDIR.get() {
        let name = format!("server-{}.log", &ts[..10]);
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(d.join(name))
        {
            let _ = writeln!(f, "[{}] {}", ts, msg);
        }
    }
}

// NBT jaringan Bedrock: little-endian, panjang string u16 (berbeda dari level.dat network NBT)
fn net_value(out: &mut Vec<u8>, t: &Tag) {
    match t.kind {
        1 => out.push(t.byte as u8),
        2 => put_u16(out, t.int as i16 as u16),
        3 => put_i32(out, t.int),
        4 => put_i64(out, t.long),
        5 => put_f32(out, t.real as f32),
        6 => put_f64(out, t.real),
        7 => {
            put_i32(out, t.byte_array.len() as i32);
            out.extend_from_slice(&t.byte_array);
        }
        8 => put_string(out, &t.string),
        9 => {
            out.push(t.list_item_type);
            put_i32(out, t.list.len() as i32);
            for it in &t.list {
                net_value(out, it);
            }
        }
        10 => {
            for (n, f) in &t.fields {
                out.push(f.kind);
                put_string(out, n);
                net_value(out, f);
            }
            out.push(0);
        }
        11 => {
            put_i32(out, t.int_array.len() as i32);
            for v in &t.int_array {
                put_i32(out, *v);
            }
        }
        12 => {
            put_i32(out, t.long_array.len() as i32);
            for v in &t.long_array {
                put_i64(out, *v);
            }
        }
        _ => {}
    }
}
fn tag_i32(v: i32) -> Tag {
    let mut t = Tag::new(3);
    t.int = v;
    t
}
fn tag_i64(v: i64) -> Tag {
    let mut t = Tag::new(4);
    t.long = v;
    t
}
fn tag_f32(v: f32) -> Tag {
    let mut t = Tag::new(5);
    t.real = v as f64;
    t
}
fn tag_str(s: &str) -> Tag {
    let mut t = Tag::new(8);
    t.string = s.to_string();
    t
}
fn tag_list(items: Vec<Tag>) -> Tag {
    let k = items.first().map(|x| x.kind).unwrap_or(0);
    let mut t = Tag::new(9);
    t.list_item_type = k;
    t.list = items;
    t
}
fn tag_comp(fields: Vec<(String, Tag)>) -> Tag {
    let mut t = Tag::new(10);
    t.fields = fields;
    t
}
fn nbten(out: &mut Vec<u8>, t: &Tag) {
    put_i32(out, 0);
    let mut tmp = vec![];
    net_value(&mut tmp, t);
    out.extend_from_slice(&tmp);
}

// NBT jaringan untuk paket: root compound bernama kosong (little-endian)
fn nbt_root(out: &mut Vec<u8>, t: &Tag) {
    out.push(t.kind);
    put_string(out, "");
    net_value(out, t);
}

// uuid empat-byte ganda (2 x u64 LE), semua nol dipakai untuk world/template
fn put_uuid_zero(out: &mut Vec<u8>) {
    for _ in 0..2 {
        put_i64(out, 0);
    }
}

// Tulis UUID dari string format "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxuuid".
// Bedrock pakai 2 x u64 LE (dua long).
fn put_uuid_from_str(out: &mut Vec<u8>, uuid_str: &str) {
    let clean: String = uuid_str.chars().filter(|c| *c != '-').collect();
    let mut buf = [0u8; 16];
    for i in 0..16 {
        if i * 2 + 1 < clean.len() {
            let hi = hex_val(clean.as_bytes()[i * 2]);
            let lo = hex_val(clean.as_bytes()[i * 2 + 1]);
            buf[i] = (hi << 4) | lo;
        }
    }
    // Bedrock: dua u64 LE
    let v1 = u64::from_le_bytes([buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7]]);
    let v2 = u64::from_le_bytes([buf[8], buf[9], buf[10], buf[11], buf[12], buf[13], buf[14], buf[15]]);
    put_i64(out, v1 as i64);
    put_i64(out, v2 as i64);
}

// Konversi satu karakter hex ke nilai 0..15.
fn hex_val(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

// Tulis versi pack sebagai daftar int (misal [1, 0, 0]).
fn put_version_vec(out: &mut Vec<u8>, version: &str) {
    let parts: Vec<i32> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    put_i32(out, parts.len() as i32);
    for p in parts {
        put_i32(out, p);
    }
}

fn put_text_chat(out: &mut Vec<u8>, source: &str, message: &str) {
    out.push(0); // needsTranslation = false
    out.push(1); // category = authored
    out.push(1); // type = chat
    put_gstr(out, source);
    put_gstr(out, message);
    put_gstr(out, ""); // xuid
    put_gstr(out, ""); // platformChatId
    out.push(0); // hasFilteredMessage = false
}

fn put_skin_empty(out: &mut Vec<u8>) {
    put_gstr(out, ""); // skinId
    put_gstr(out, ""); // skinResourcePack
    put_i32(out, 0); // SkinImage width (li32)
    put_i32(out, 0); // SkinImage height
    put_uv32(out, 0); // SkinImage data
    put_uv32(out, 0); // animations
    put_i32(out, 0); // cape width
    put_i32(out, 0); // cape height
    put_uv32(out, 0); // cape data
    put_gstr(out, ""); // geometryData
    put_gstr(out, ""); // geometryDataVersion
    put_gstr(out, ""); // animationData
    put_gstr(out, ""); // capeId
    put_gstr(out, ""); // fullSkinId
    out.push(1); // armSize wide
    put_i32(out, 0); // skinColor
    put_uv32(out, 0); // personalPieces
    put_uv32(out, 0); // pieceTintColors
    out.push(0); // premium
    out.push(0); // persona
    out.push(0); // capeOnClassic
    out.push(0); // primaryUser
    out.push(0); // overridingPlayerAppearance
    put_gstr(out, "false"); // trusted (1.26.40: string)
    put_gstr(out, ""); // profileHash
}

fn put_player_add(out: &mut Vec<u8>, name: &str, _uuid: &str, xuid: &str, eid: u64) {
    put_uv32(out, 1); // type = add
    put_u8(out, 0); // legacyType = add
    put_uuid_zero(out); // UUID (tidak dipakai, cascade identitas aman)
    put_vz(out, eid as i64); // entityUniqueId
    put_gstr(out, name);
    put_gstr(out, xuid); // xboxUserId
    put_gstr(out, ""); // playFabId
    put_gstr(out, ""); // platformChatId
    put_i32(out, 0); // buildPlatform
    put_skin_empty(out);
    out.push(0); // teacher
    out.push(1); // host = server
    out.push(0); // subclient
    put_i32(out, 0); // playerColor (ARGB)
}

// AddActor dengan posisi (untuk menampilkan pemain lain kepada klien).
fn put_player_add_full(
    out: &mut Vec<u8>,
    name: &str,
    _uuid: &str,
    xuid: &str,
    eid: u64,
    x: f32,
    y: f32,
    z: f32,
    pitch: f32,
    yaw: f32,
) {
    put_uv32(out, 1); // type = add
    put_u8(out, 0); // legacyType = add
    put_uuid_zero(out);
    put_vz(out, eid as i64); // entityUniqueId
    put_gstr(out, name);
    put_gstr(out, xuid);
    put_gstr(out, ""); // playFabId
    put_gstr(out, ""); // platformChatId
    put_i32(out, 0); // buildPlatform
    put_skin_empty(out);
    out.push(0); // teacher
    out.push(1); // host = server
    out.push(0); // subclient
    put_i32(out, 0); // playerColor
    put_f32(out, x); // posisi X
    put_f32(out, y); // posisi Y
    put_f32(out, z); // posisi Z
    put_f32(out, pitch);
    put_f32(out, yaw);
}

// MoveActor: gerakkan entitas di klien lain.
fn put_player_move(out: &mut Vec<u8>, eid: u64, x: f32, y: f32, z: f32, pitch: f32, yaw: f32) {
    put_uv32(out, eid as u32); // runtimeEntityId
    put_vz(out, eid as i64); // entityUniqueId
    put_f32(out, x);
    put_f32(out, y);
    put_f32(out, z);
    put_f32(out, pitch);
    put_f32(out, yaw);
    put_f32(out, 0.0); // velocity X
    put_f32(out, 0.0); // velocity Y
    put_f32(out, 0.0); // velocity Z
    out.push(0); // onGround
    out.push(0); // teleported? flags
}

// RemoveActor: hapus entitas dari klien.
fn put_player_remove(out: &mut Vec<u8>, eid: u64) {
    put_uv32(out, eid as u32);
    put_vz(out, eid as i64);
}

// Broadcast posisi semua pemain ke setiap peer (selain pemilik, jika diinginkan).
fn broadcast_players(
    sock: &std::net::UdpSocket,
    peers: &std::sync::Mutex<PeerMap>,
    exclude_addr: Option<std::net::SocketAddr>,
) {
    let ps = players_ref();
    let me: Vec<PlayerEntry> = ps.clone();
    drop(ps);
    let mut g = peers.lock().unwrap_or_else(|e| e.into_inner());
    for (addr, peer) in g.iter_mut() {
        if let Some(ex) = exclude_addr {
            if *addr == ex {
                continue;
            }
        }
        if peer.step.stage < 3 {
            continue;
        }
        let sid = match peer.sctp.reliable_sid() {
            Some(s) => s,
            None => continue,
        };
        for p in &me {
            let mut b = vec![];
            put_player_add_full(
                &mut b,
                &p.name,
                &p.uuid,
                &p.xuid,
                p.entity_id,
                p.x,
                p.y,
                p.z,
                p.pitch,
                p.yaw,
            );
            let chunk = peer.sctp.data_chunk(sid, PPID_BINARY, &b, false);
            let pkt = peer.sctp.packet(&[chunk]);
            let rec = peer.enc_app(&pkt);
            let _ = sock.send_to(&rec, *addr);
        }
    }
}

// Kirim AddActor untuk semua pemain lain kepada pemain baru (exclude_addr = pemain baru).
fn send_others_to_new_player(
    peer: &mut DtlsPeer,
    sock: &std::net::UdpSocket,
    src: std::net::SocketAddr,
    new_eid: u64,
) {
    let ps = players_ref();
    let me: Vec<PlayerEntry> = ps.iter().filter(|p| p.entity_id != new_eid).cloned().collect();
    drop(ps);
    let sid = match peer.sctp.reliable_sid() {
        Some(s) => s,
        None => return,
    };
    for p in &me {
        let mut b = vec![];
        put_player_add_full(
            &mut b,
            &p.name,
            &p.uuid,
            &p.xuid,
            p.entity_id,
            p.x,
            p.y,
            p.z,
            p.pitch,
            p.yaw,
        );
        let chunk = peer.sctp.data_chunk(sid, PPID_BINARY, &b, false);
        let pkt = peer.sctp.packet(&[chunk]);
        let rec = peer.enc_app(&pkt);
        let _ = sock.send_to(&rec, src);
    }
}
// Runtime ID blok: hasil analisa tabel state BDS/minecraft-data.
// 1.26.60/2225: air 18894, stone 3317
// 1.26.70.x/2259 (BDS terbaru): air 19888, stone 3524
fn block_air(p: u32) -> u32 {
    if p >= 2259 { 19888 } else { 18894 }
}
fn block_stone(p: u32) -> u32 {
    if p >= 2259 { 3524 } else { 3317 }
}

// Paletted Storage "uniform": header 0 + satu runtime id, tanpa array indeks.
fn write_uniform_storage(out: &mut Vec<u8>, runtime_id: u32) {
    out.push(0); // bits = 0 -> semua sel memakai satu entri
    put_uv(out, runtime_id as u64);
}

// Biome storage 16^3: 1 bit per indeks, 128 word u32 LE = 0, palet 1 biome.
fn write_biome_storage(out: &mut Vec<u8>) {
    out.push((1 << 1) | 1); // bits = 1, network palette
    for _ in 0..128 {
        put_i32(out, 0); // 32 indeks nol per word
    }
    put_uv32(out, 1); // jumlah entri palet
    put_uv32(out, 0); // biome id 0 -> "plains"
}

// Dunia flat minimum: 9 seksi (-64..79), seksi 7 (48..63) batu sebagai lantai.
fn flat_chunk_payload(protocol: u32) -> Vec<u8> {
    const SECTIONS: u8 = 9;
    let mut b = vec![];
    for sec in 0..SECTIONS {
        b.push(9); // versi subchunk 9
        b.push(2); // dua layer: blok + fluid
        b.push(sec); // Y relatif terhadap minimum dimension
        if sec == 7 {
            write_uniform_storage(&mut b, block_stone(protocol));
        } else {
            write_uniform_storage(&mut b, block_air(protocol));
        }
        write_uniform_storage(&mut b, block_air(protocol)); // layer fluid
    }
    for _ in 0..SECTIONS {
        write_biome_storage(&mut b);
    }
    b.push(0); // border blocks: tidak ada
    b.push(0); // block entities: TAG_End
    b
}

// Indeks sel dalam subchunk 16x16x16: x paling cepat berubah, lalu z, lalu y.
fn cell_index(x: i32, y: i32, z: i32) -> usize {
    (y as usize * 16 + z as usize) * 16 + x as usize
}

// Paletted Storage (non-uniform): header + kata indeks (bit-packed) + palet runtime id.
// `cells` berisi (indeks sel 0..4095, indeks palet). default_palette_idx diisi ke semua sel yang tidak disebutkan.
fn write_palette_storage_full(
    out: &mut Vec<u8>,
    palette: &[u32],
    cells: &[(usize, u8)], // (indeks sel, indeks palet)
    default_palette_idx: u8,
) {
    let n = palette.len();
    let mut bits: u8 = 0;
    while (1u32 << bits) < n as u32 {
        bits += 1;
    }
    if bits == 0 {
        bits = 1;
    }
    out.push((bits << 1) | 1); // header: bits per indeks + flag network palette
    let cells_per_word = 32usize / bits as usize;
    let words = 4096usize / cells_per_word;
    let mut word_buf: Vec<u32> = vec![default_palette_idx as u32; words];
    for (cell_idx, pal_idx) in cells {
        let w = cell_idx / cells_per_word;
        let boff = (cell_idx % cells_per_word) * bits as usize;
        let mask: u32 = ((1u32 << bits) - 1) << boff;
        word_buf[w] = (word_buf[w] & !mask) | (((*pal_idx as u32) & ((1u32 << bits) - 1)) << boff);
    }
    for w in word_buf {
        put_i32(out, w as i32);
    }
    put_uv32(out, n as u32);
    for id in palette {
        put_uv32(out, *id);
    }
}

// ItemRegistry (paket 162): daftar item/blok yang dikenal server agar klien
// dapat menampilkan nama dan ukuran tumpukan di inventori kreatif.
struct ItemEntry {
    runtime_id: u32,
    name: &'static str,
    max_stack: u32,
    damage: u32,
    creative_category: u32, // 0=tidak dikategorikan, 1=bangunan, 2=alamat
}

fn item_entries(protocol: u32) -> Vec<ItemEntry> {
    let air = block_air(protocol);
    let stone = block_stone(protocol);
    vec![
        ItemEntry { runtime_id: air, name: "minecraft:air", max_stack: 64, damage: 0, creative_category: 0 },
        ItemEntry { runtime_id: stone, name: "minecraft:stone", max_stack: 64, damage: 0, creative_category: 1 },
        ItemEntry { runtime_id: 101, name: "minecraft:dirt", max_stack: 64, damage: 0, creative_category: 1 },
        ItemEntry { runtime_id: 102, name: "minecraft:grass_block", max_stack: 64, damage: 0, creative_category: 1 },
        ItemEntry { runtime_id: 103, name: "minecraft:oak_log", max_stack: 64, damage: 0, creative_category: 1 },
        ItemEntry { runtime_id: 104, name: "minecraft:oak_leaves", max_stack: 64, damage: 0, creative_category: 2 },
        ItemEntry { runtime_id: 105, name: "minecraft:oak_sapling", max_stack: 64, damage: 0, creative_category: 2 },
        ItemEntry { runtime_id: 106, name: "minecraft:cobblestone", max_stack: 64, damage: 0, creative_category: 1 },
    ]
}

fn item_registry_payload(protocol: u32) -> Vec<u8> {
    let mut b = vec![];
    let entries = item_entries(protocol);
    put_uv32(&mut b, entries.len() as u32);
    for e in &entries {
        put_uv32(&mut b, e.runtime_id);
        put_gstr(&mut b, e.name);
        put_uv32(&mut b, e.max_stack);
        put_uv32(&mut b, e.damage);
        put_uv32(&mut b, e.creative_category);
    }
    b
}

// Pohon ok sederhana di bagian atas lantai (section 8, y=64..79).
// Batang pada (4, 64..69, 4), daun di sekitarnya.
fn oak_tree_cells() -> Vec<(usize, u32)> {
    let mut cells = vec![];
    let log: u32 = 1; // indeks palet oak_log
    let leaf: u32 = 2; // indeks palet oak_leaves
    // Section 8: Y absolut 64..79, relatif Y = absolut - 64 (0..15).
    for y in 0..=5 { // relatif 0..5 (absolut 64..69) = batang pohon
        cells.push((cell_index(4, y, 4), log));
    }
    // daun lapis atas y=70 -> relatif 6, blok 3x3
    for x in 3..=5 {
        for z in 3..=5 {
            cells.push((cell_index(x, 6, z), leaf));
        }
    }
    // daun di bawah y=69 -> relatif 5, sudut-sudut
    for (x, z) in [(3, 3), (3, 5), (5, 3), (5, 5)] {
        cells.push((cell_index(x, 5, z), leaf));
    }
    cells
}

// Chunk dunia dengan lantai batu + pohon ok di tengah.
// Section 0..6 udara, section 7 lantai batu, section 8 udara + pohon.
fn world_chunk_payload(protocol: u32, chunk_x: i32, chunk_z: i32) -> Vec<u8> {
    const SECTIONS: u8 = 9;
    let mut b = vec![];
    let air_id = block_air(protocol) as u32;
    let stone_id = block_stone(protocol) as u32;

    // World origin untuk chunk ini (minY = -64)
    let wx0 = chunk_x * 16;
    let wz0 = chunk_z * 16;

    // Kumpulkan blok tersimpan yang berada dalam chunk ini dari WORLD_BLOCKS.
    let mut saved_by_section: Vec<Vec<(usize, u32)>> = vec![Vec::new(); SECTIONS as usize];
    let wb = world_blocks_ref();
    for ((x, y, z), id) in wb.iter() {
        // Hanya blok dalam chunk ini
        if *x >= wx0 && *x < wx0 + 16 && *z >= wz0 && *z < wz0 + 16 {
            let sec = (*y as i32 + 64) as usize;
            if sec < SECTIONS as usize {
                let rel_y = *y as i32 - (sec as i32 * 16 - 64);
                if rel_y >= 0 && rel_y < 16 {
                    let cell = cell_index(*x - wx0, rel_y, *z - wz0);
                    saved_by_section[sec].push((cell, *id));
                }
            }
        }
    }
    drop(wb);

    for sec in 0..SECTIONS {
        b.push(9); // versi subchunk
        let saved = &saved_by_section[sec as usize];
        let sec_y = sec as i32 * 16 - 64; // Y absolute untuk section ini

        if sec_y <= 0 && sec_y + 15 >= -64 {
            // Section di bawah atau di permukaan: batu default
            if saved.is_empty() {
                b.push(1); b.push(sec);
                write_uniform_storage(&mut b, stone_id);
                write_uniform_storage(&mut b, air_id); // fluid
            } else {
                let mut palette: Vec<u32> = vec![stone_id];
                let mut pal_cells: Vec<(usize, u8)> = Vec::new();
                for (cell, id) in saved {
                    if *id != stone_id {
                        let pi = if palette.contains(id) {
                            palette.iter().position(|v| *v == *id).unwrap() as u8
                        } else {
                            palette.push(*id);
                            (palette.len() - 1) as u8
                        };
                        pal_cells.push((*cell, pi));
                    }
                }
                b.push(1); b.push(sec);
                write_palette_storage_full(&mut b, &palette, &pal_cells, 0);
                write_uniform_storage(&mut b, air_id);
            }
        } else if sec_y > 0 {
            // Section di atas permukaan: udara default
            if saved.is_empty() {
                b.push(1); b.push(sec);
                write_uniform_storage(&mut b, air_id);
                write_uniform_storage(&mut b, air_id);
            } else {
                let mut palette: Vec<u32> = vec![air_id];
                let mut pal_cells: Vec<(usize, u8)> = Vec::new();
                for (cell, id) in saved {
                    if *id != air_id {
                        let pi = if palette.contains(id) {
                            palette.iter().position(|v| *v == *id).unwrap() as u8
                        } else {
                            palette.push(*id);
                            (palette.len() - 1) as u8
                        };
                        pal_cells.push((*cell, pi));
                    }
                }
                b.push(1); b.push(sec);
                write_palette_storage_full(&mut b, &palette, &pal_cells, 0);
                write_uniform_storage(&mut b, air_id);
            }
        } else {
            // Section di bawah -64: air (void)
            b.push(1); b.push(sec);
            write_uniform_storage(&mut b, air_id);
            write_uniform_storage(&mut b, air_id);
        }
    }
    for _ in 0..SECTIONS {
        write_biome_storage(&mut b);
    }
    b.push(0); // border blocks
    b.push(0); // block entities TAG_End
    b
}

// LevelSettings: urutan field hasil riset protokol (seed, spawn, gamerule, dll).
fn write_level_settings(out: &mut Vec<u8>, w: &WorldInfo, permission_level: u8) {
    // Seed lu64 (8 byte LE) + SpawnSettings
    put_i64(out, w.seed);
    put_i16(out, 0); // biomeType = Default
    put_gstr(out, ""); // biomeName
    put_vz(out, 0); // dimension = overworld
    put_vz(out, 2); // generator = flat (tidak ada terrain bawaan)
    put_vz(out, w.gamemode as i64); // world gamemode
    out.push(1); // hardcore (sesuai 'brs harden')
    put_vz(out, 3); // difficulty = hard
    put_vz(out, 0); // spawn X
    put_vz(out, 64); // spawn Y
    put_vz(out, 0); // spawn Z
    out.push(0); // achievementsDisabled (true bisa crash di creative)
    put_vz(out, 0); // editorWorldType
    out.push(0); // createdInEditor
    out.push(0); // exportedFromEditor
    put_u8(out, 0); // editorLevelMigrationVersion
    put_vz(out, 0); // dayCycleStopTime
    put_uv32(out, 0); // eduOffer
    out.push(0); // eduFeaturesEnabled
    put_gstr(out, ""); // eduProductUuid
    put_f32(out, 0.0); // rainLevel
    put_f32(out, 0.0); // lightningLevel
    out.push(0); // hasConfirmedPlatformLockedContent
    out.push(1); // isMultiplayer
    out.push(0); // broadcastToLan
    put_uv32(out, 4); // xboxLiveBroadcastMode = Public
    put_uv32(out, 4); // platformBroadcastMode = Public
    out.push(1); // enableCommands
    out.push(0); // isTexturePacksRequired
    put_uv32(out, 0); // gamerules (dikirim terpisah)
    put_i32(out, 0); // experiments count (li32 = 4 byte)
    out.push(0); // experimentsPreviouslyUsed
    out.push(0); // bonusChest
    out.push(0); // mapEnabled
    put_u8(out, permission_level); // permissionLevel dari permissions.json
    put_i32(out, 4); // serverChunkTickRange
    out.push(0); // hasLockedBehaviorPack
    out.push(0); // hasLockedResourcePack
    out.push(0); // isFromLockedWorldTemplate
    out.push(0); // msaGamertagsOnly
    out.push(0); // isFromWorldTemplate
    out.push(0); // isWorldTemplateOptionLocked
    out.push(0); // onlySpawnV1Villagers
    out.push(0); // personaDisabled
    out.push(0); // customSkinsDisabled
    out.push(0); // emoteChatMuted
    put_gstr(out, w.version.as_str()); // gameVersion
    put_i32(out, 0); // limitedWorldWidth
    put_i32(out, 0); // limitedWorldLength
    out.push(0); // isNewNether
    put_gstr(out, ""); // eduResourceUri.buttonName
    put_gstr(out, ""); // eduResourceUri.linkUri
    out.push(0); // experimentalGameplayOverride
    put_u8(out, 0); // chatRestrictionLevel
    out.push(0); // disablePlayerInteractions
    put_vz(out, 0); // serverEditorConnectionPolicy
    out.push(0); // allowAnonymousBlockDropsInEditorWorlds
}

fn rule_push(out: &mut Vec<u8>, name: &str, ty: u32, val: u32) {
    put_gstr(out, name);
    out.push(1); // editable
    put_uv32(out, ty); // 1=bool 2=int 3=float
    match ty {
        1 => out.push(val as u8),
        2 => put_i32(out, val as i32),
        3 => put_f32(out, val as f32),
        _ => {}
    }
}

// tahap: 0=awal 1=tunggu Response pack 2=tunggu Response stack 3=sudah StartGame
fn login_sequence(
    peer: &mut DtlsPeer,
    sock: &std::net::UdpSocket,
    src: std::net::SocketAddr,
    name: &str,
) -> Result<(), String> {
    log_event(&format!("[game] {} (xuid {}) login diterima", name, peer.step.xuid));
    let mut p = vec![];
    p.extend_from_slice(&0i32.to_le_bytes()); // PlayStatus = LoginSuccess
    send_game_packet(peer, sock, src, PK_PLAY_STATUS, &p)?;
    // ResourcePacksInfo dengan pack dari folder resource_packs/
    let dir = SERVER_DIR
        .get_or_init(|| std::sync::Mutex::new(String::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let rp_packs = read_pack_manifests(&PathBuf::from(&dir).join("resource_packs"));
    let bp_packs = read_pack_manifests(&PathBuf::from(&dir).join("behavior_packs"));
    let mut rp = vec![];
    rp.push(0); // mustAccept
    rp.push(if bp_packs.is_empty() { 0 } else { 1 }); // hasAddons
    rp.push(0); // hasScripts
    rp.push(1); // disableVibrantVisuals
    put_uuid_zero(&mut rp); // worldTemplate.uuid
    put_gstr(&mut rp, "0.0.0"); // worldTemplate.version
    put_uv32(&mut rp, rp_packs.len() as u32); // texturePacks count
    for (uuid, version, _name) in &rp_packs {
        put_uuid_from_str(&mut rp, uuid);
        put_version_vec(&mut rp, version);
    }
    send_game_packet(peer, sock, src, PK_RESOURCE_PACKS_INFO, &rp)?;
    peer.step.stage = 1;
    Ok(())
}

fn send_resource_pack_stack(
    peer: &mut DtlsPeer,
    sock: &std::net::UdpSocket,
    src: std::net::SocketAddr,
) -> Result<(), String> {
    let mut w = world_ref().clone();
    w.version = version_for_protocol(peer.step.protocol);
    let dir = SERVER_DIR
        .get_or_init(|| std::sync::Mutex::new(String::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let rp_packs = read_pack_manifests(&PathBuf::from(&dir).join("resource_packs"));
    let mut rp = vec![];
    rp.push(0); // mustAccept
    put_uv32(&mut rp, rp_packs.len() as u32); // resourcePacks count
    for (uuid, version, _name) in &rp_packs {
        put_uuid_from_str(&mut rp, uuid);
        put_version_vec(&mut rp, version);
    }
    put_gstr(&mut rp, w.version.as_str()); // gameVersion
    put_i32(&mut rp, 0); // experiments count (li32)
    rp.push(0); // experimentsPreviouslyUsed
    rp.push(0); // hasEditorPacks
    send_game_packet(peer, sock, src, PK_STACK, &rp)?;
    peer.step.stage = 2;
    Ok(())
}

fn enter_world(
    peer: &mut DtlsPeer,
    sock: &std::net::UdpSocket,
    src: std::net::SocketAddr,
    _name: &str,
    peers: &Arc<Mutex<PeerMap>>,
) -> Result<(), String> {
    let mut w = world_ref().clone();
    w.version = version_for_protocol(peer.step.protocol);
    let name = peer.step.name.clone();
    let uuid = peer.step.uuid.clone();
    let xuid = peer.step.xuid.clone();
    let eid = next_entity_id();
    peer.step.entity_id = eid as i64;

    // Muat blok tersimpan (Issue #2: persistensi dunia)
    let dir = {
        let guard = SERVER_DIR
            .get_or_init(|| std::sync::Mutex::new(String::new()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        (*guard).clone()
    };
    let world_name = w.level_name.clone();
    world_blocks_load(&dir, &world_name);

    // Enforce allowlist (Issue #4)
    if let Err(e) = check_allowlist(&dir, &name) {
        log_event(&format!("[game] {} ditolak (allowlist): {}", name, e));
        // Kirim disconnect ke klien
        let mut d = vec![];
        put_gstr(&mut d, &e);
        let _ = send_game_packet(peer, sock, src, PK_DISCONNECT, &d);
        return Err(e);
    }

    // Baca permission level dari permissions.json (Issue #4)
    let permission_level = read_permission_level(&dir, &name);

    // ---- StartGame(11) ----
    let mut p = vec![];
    put_vz(&mut p, eid as i64); // entityId (zigzag64)
    put_uv(&mut p, eid); // runtimeEntityId (varuint64)
    put_vz(&mut p, w.gamemode as i64); // playerGamemode
    put_f32(&mut p, 0.0); // posisi x
    put_f32(&mut p, 64.0); // posisi y
    put_f32(&mut p, 0.0); // posisi z
    put_f32(&mut p, 0.0); // pitch
    put_f32(&mut p, 0.0); // yaw
    write_level_settings(&mut p, &w, permission_level);
    put_gstr(&mut p, "brs-world"); // levelId
    put_gstr(&mut p, w.level_name.as_str()); // worldName
    put_gstr(&mut p, ""); // premiumWorldTemplateId
    p.push(0); // isTrial
    put_vz(&mut p, 0); // rewindHistorySize
    p.push(0); // serverAuthoritativeBlockBreaking
    put_i64(&mut p, (now_secs() * 20) as i64); // currentTick (li64)
    put_vz(&mut p, 12345); // enchantmentSeed
    put_uv32(&mut p, 0); // blockProperties
    put_gstr(&mut p, "brs"); // multiplayerCorrelationId
    p.push(0); // serverAuthoritativeInventory
    put_gstr(&mut p, w.version.as_str()); // engine
    let mut np = vec![];
    nbt_root(&mut np, &tag_comp(vec![])); // propertyData (NBT jaringan)
    p.extend_from_slice(&np);
    put_i64(&mut p, 0); // blockPaletteChecksum (lu64)
    put_uuid_zero(&mut p); // worldTemplateId
    p.push(0); // clientSideGeneration
    p.push(0); // blockNetworkIdsAreHashes
    p.push(0); // serverControlledSound
    p.push(0); // hasServerJoinInfo
    put_gstr(&mut p, "brs"); // serverIdentifier
    put_gstr(&mut p, ""); // scenarioIdentifier
    put_gstr(&mut p, "brs-world"); // worldIdentifier
    put_gstr(&mut p, ""); // ownerIdentifier
    send_game_packet(peer, sock, src, PK_START_GAME, &p)?;

    // ---- registri item (paket 162): daftar blok/item yang dikenal server ----
    let ir = item_registry_payload(peer.step.protocol);
    send_game_packet(peer, sock, src, PK_ITEM_REGISTRY, &ir)?;

    let mut gr = vec![];
    put_uv32(&mut gr, 2);
    rule_push(&mut gr, "doimmediaterespawn", 1, 1);
    rule_push(&mut gr, "showcoordinates", 1, 1);
    send_game_packet(peer, sock, src, PK_GAME_RULES, &gr)?;

    let mut ai = vec![];
    nbt_root(
        &mut ai,
        &tag_comp(vec![(
            "idlist".to_string(),
            tag_list(vec![tag_str("minecraft:player"), tag_str("minecraft:npc")]),
        )]),
    );
    send_game_packet(peer, sock, src, PK_ACTOR_IDS, &ai)?;

    let mut dd = vec![];
    put_uv32(&mut dd, 1);
    put_gstr(&mut dd, "minecraft:overworld"); // id
    put_vz(&mut dd, -64); // minY
    put_vz(&mut dd, 384); // heightRange
    put_vz(&mut dd, 1); // generator = overworld
    put_vz(&mut dd, 0); // dimensionType
    put_uuid_zero(&mut dd); // packId
    put_gstr(&mut dd, "plains"); // defaultBiome
    put_uv(&mut dd, 320); // cloudHeight (varint)
    dd.push(1); // renderClouds
    send_game_packet(peer, sock, src, PK_DIMENSION_DATA, &dd)?;

    let mut bd = vec![];
    put_uv32(&mut bd, 1);
    put_i16(&mut bd, 0); // nameIndex -> stringList[0]
    put_i16(&mut bd, 0); // biomeId (lu16 = 2 byte LE)
    put_f32(&mut bd, 0.8); // temperature
    put_f32(&mut bd, 0.4); // downfall
    put_f32(&mut bd, 0.05); // snowFoliage
    put_f32(&mut bd, 0.125); // depth
    put_f32(&mut bd, 0.05); // scale
    put_i32(&mut bd, 0x3f76e4); // mapWaterColour
    bd.push(1); // rain
    put_uv32(&mut bd, 0); // tags
    bd.push(0); // chunkGeneration tidak ada
    put_uv32(&mut bd, 1); // stringList count
    put_gstr(&mut bd, "plains");
    send_game_packet(peer, sock, src, PK_BIOME_DEF, &bd)?;

    let mut vs = vec![];
    put_uv32(&mut vs, 0); // shapes
    put_uv32(&mut vs, 0); // nameMap
    put_u16(&mut vs, 0); // customShapeCount
    send_game_packet(peer, sock, src, PK_VOXEL_SHAPES, &vs)?;

    let mut jg = vec![];
    nbt_root(&mut jg, &tag_comp(vec![])); // jigsaw structure NBT kosong
    send_game_packet(peer, sock, src, PK_JIGSAW, &jg)?;

    // ---- chunk dunia: lantai batu (chunk 0,0) ----
    let chunk_payload = world_chunk_payload(peer.step.protocol, 0, 0);
    let mut lc = vec![];
    put_vz(&mut lc, 0); // chunk X
    put_vz(&mut lc, 0); // chunk Z
    put_vz(&mut lc, 0); // dimension
    put_uv32(&mut lc, 9); // subChunkCount (seksi 0..8)
    lc.push(0); // cacheEnabled
    put_uv32(&mut lc, 0); // blobs count
    put_uv32(&mut lc, chunk_payload.len() as u32);
    lc.extend_from_slice(&chunk_payload);
    lc.push(0); // clientBiomeUpdate
    send_game_packet(peer, sock, src, PK_LEVEL_CHUNK, &lc)?;

    let mut cp = vec![];
    put_vz(&mut cp, 0); // block pos x
    put_vz(&mut cp, 64); // block pos y
    put_vz(&mut cp, 0); // block pos z
    put_uv(&mut cp, 64); // radius dalam blok (4 chunk * 16)
    put_uv32(&mut cp, 0); // savedChunks
    send_game_packet(peer, sock, src, PK_NETWORK_CHUNK_PUBLISHER, &cp)?;

    let mut ps = vec![];
    ps.extend_from_slice(&3i32.to_le_bytes()); // PlayStatus = PlayerSpawn
    send_game_packet(peer, sock, src, PK_PLAY_STATUS, &ps)?;
    let mut sl = vec![];
    put_uv(&mut sl, eid);
    send_game_packet(peer, sock, src, PK_SET_LOCAL_PLAYER, &sl)?;

    let mut pl = vec![];
    put_uv32(&mut pl, 1);
    put_player_add(&mut pl, &name, &uuid, &xuid, eid);
    send_game_packet(peer, sock, src, PK_PLAYER_LIST, &pl)?;

    let mut tx = vec![];
    put_text_chat(&mut tx, "[brs]", &format!("Selamat datang, {}!", name));
    send_game_packet(peer, sock, src, PK_TEXT, &tx)?;

    peer.step.stage = 3;
    // Kirim pemain lain ke pemain baru, dan siarkan pemain baru ke pemain lain.
    send_others_to_new_player(peer, sock, src, eid);
    broadcast_players(sock, peers, Some(src));
    log_event(&format!("[game] {} masuk ke dunia '{}'", name, w.level_name));
    chat_push(format!("[brs] {} bergabung dengan server", name));
    Ok(())
}

fn broadcast_chat(sock: &std::net::UdpSocket, peers: &Arc<Mutex<PeerMap>>) {
    let lines = chat_take();
    if lines.is_empty() {
        return;
    }
    let mut g = peers.lock().unwrap_or_else(|e| e.into_inner());
    for (addr, p) in g.iter_mut() {
        if p.step.stage < 3 {
            continue;
        }
        for line in &lines {
            let mut tx = vec![];
            put_text_chat(&mut tx, "[Server]", line);
            if let Err(e) = send_game_packet(p, sock, *addr, PK_TEXT, &tx) {
                eprintln!("[chat] broadcast ke {}: {}", addr, e);
            }
        }
    }
}

// penanganan paket game dari klien
fn game_handle(
    peer: &mut DtlsPeer,
    id: u32,
    payload: &[u8],
    sock: &std::net::UdpSocket,
    src: std::net::SocketAddr,
    peers: &Arc<Mutex<PeerMap>>,
) -> Result<(), String> {
    log_event(&format!("[game] paket masuk id={} ({} byte)", id, payload.len()));
    match id {
        PK_NETWORK_SETTINGS => {} // dikirim klien; abaikan bila ada
        193 => {
            // RequestNetworkSettings: i32 BE protocol version + field lain (diabaikan)
            if payload.len() >= 4 {
                let v = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                if v >= 2100 && v <= 2400 {
                    peer.step.protocol = v;
                }
            }
            // threshold 0 = kompresi mati. Protokol 2259+ menambah SCTP Recovery Profile.
            let mut p = vec![];
            p.extend_from_slice(&0u16.to_le_bytes()); // compression threshold
            p.extend_from_slice(&0u16.to_le_bytes()); // compression algorithm
            p.push(0); // client throttle enabled
            p.push(0); // throttle threshold
            p.extend_from_slice(&0f32.to_le_bytes()); // throttle scalar
            if peer.step.protocol >= 2259 {
                p.push(0); // SCTP recovery profile = default
            }
            send_game_packet(peer, sock, src, PK_NETWORK_SETTINGS, &p)?;
            peer.step.stage = 1;
            log_event(&format!(
                "[game] NetworkSettings terkirim ke protokol {} (kompresi mati)",
                peer.step.protocol
            ));
        }
        PK_LOGIN => {
            let (name, uuid, xuid) = parse_login(payload);
            peer.step.name = name.clone();
            peer.step.uuid = uuid.clone();
            peer.step.xuid = xuid.clone();
            let eid = player_join(&src, &name, &uuid, &xuid);
            peer.step.entity_id = eid as i64;
            login_sequence(peer, sock, src, &name)?;
        }
        PK_RESPONSE => {
            let status = payload.first().copied().unwrap_or(0);
            if peer.step.stage == 1 && status >= 2 {
                send_resource_pack_stack(peer, sock, src)?;
            } else if peer.step.stage == 2 && status >= 2 {
                let name = peer.step.name.clone();
                enter_world(peer, sock, src, &name, peers)?;
            } else if status < 2 {
                log_event(&format!("[game] klien menolak resource pack (status {})", status));
            }
        }
        PK_REQUEST_CHUNK_RADIUS => {
            let mut pos = 0usize;
            let want = get_vz(payload, &mut pos).unwrap_or(8).clamp(1, 32);
            let mut p = vec![];
            put_vz(&mut p, want); // chunk_radius (zigzag32)
            send_game_packet(peer, sock, src, PK_CHUNK_RADIUS_UPDATED, &p)?;
        }
        PK_TEXT => {
            // needs_translation | category | type | source/message | xuid | platform | filtered
            let mut pos = 3usize;
            if payload.len() > 3 {
                let _source = get_gstr(payload, &mut pos).unwrap_or_default();
                if let Some(msg) = get_gstr(payload, &mut pos) {
                    if !msg.is_empty() {
                        let line = format!("<{}> {}", peer.step.name, msg);
                        log_event(&format!("[chat] {}", line));
                        chat_push(line);
                    }
                }
            }
        }
        PK_SUBCHUNK_REQUEST => {
            // Klien menarik seksi di luar chunk awal. Cek blok tersimpan dulu.
            let mut pos = 0usize;
            let dim = get_vz(payload, &mut pos).unwrap_or(0);
            let n = pk_get_varuint32(payload, &mut pos).unwrap_or(0) as usize;
            let mut reqs: Vec<(i8, i8, i8)> = vec![];
            for _ in 0..n.min(256) {
                if pos + 3 > payload.len() {
                    break;
                }
                reqs.push((
                    payload[pos] as i8,
                    payload[pos + 1] as i8,
                    payload[pos + 2] as i8,
                ));
                pos += 3;
            }
            if pos + 12 <= payload.len() {
                let rd = |b: &[u8], o: usize| i32::from_le_bytes([b[o], b[o+1], b[o+2], b[o+3]]);
                let (ox, oy, oz) = (rd(payload, pos), rd(payload, pos + 4), rd(payload, pos + 8));
                // Cek mana subchunk yang punya blok tersimpan (ambil data sebelum drop lock).
                let wb = world_blocks_ref();
                let mut saved_subchunks: Vec<(i8, i8, i8, Vec<u32>, Vec<(usize, u8)>)> = Vec::new();
                for (dx, dy, dz) in &reqs {
                    let sub_x0 = ox + (*dx as i32) * 16;
                    let sub_y0 = oy + (*dy as i32) * 16;
                    let sub_z0 = oz + (*dz as i32) * 16;
                    let mut palette: Vec<u32> = vec![block_air(peer.step.protocol)];
                    let mut pal_cells: Vec<(usize, u8)> = Vec::new();
                    for ((wx, wy, wz), id) in wb.iter() {
                        if *wx >= sub_x0 && *wx < sub_x0 + 16
                            && *wy >= sub_y0 && *wy < sub_y0 + 16
                            && *wz >= sub_z0 && *wz < sub_z0 + 16
                        {
                            let rel_x = *wx - sub_x0;
                            let rel_y = *wy - sub_y0;
                            let rel_z = *wz - sub_z0;
                            let cell = cell_index(rel_x, rel_y, rel_z);
                            let pi = if palette.contains(id) {
                                palette.iter().position(|v| *v == *id).unwrap() as u8
                            } else {
                                palette.push(*id);
                                (palette.len() - 1) as u8
                            };
                            pal_cells.push((cell, pi));
                        }
                    }
                    if !pal_cells.is_empty() {
                        saved_subchunks.push((*dx, *dy, *dz, palette, pal_cells));
                    }
                }
                drop(wb);

                let mut p = vec![];
                p.push(0); // cacheEnabled
                put_vz(&mut p, dim);
                put_i32(&mut p, ox);
                put_i32(&mut p, oy);
                put_i32(&mut p, oz);
                put_uv32(&mut p, reqs.len() as u32);
                for (dx, dy, dz) in &reqs {
                    p.push(*dx as u8);
                    p.push(*dy as u8);
                    p.push(*dz as u8);
                    // Cek apakah subchunk ini punya blok tersimpan.
                    if let Some((_, _, _, palette, pal_cells)) = saved_subchunks.iter()
                        .find(|(sdx, sdy, sdz, _, _)| *sdx == *dx && *sdy == *dy && *sdz == *dz)
                    {
                        p.push(7); // result = success_with_data
                        p.push(9); // versi subchunk
                        p.push(2); // dua layer
                        p.push(*dy as u8); // Y relatif
                        write_palette_storage_full(&mut p, palette, pal_cells, 0);
                        // Fluid layer: semua air
                        p.push(0); // bits=0, uniform
                        p.push(block_air(peer.step.protocol) as u8); // air runtime id
                        p.push(0); // heightmapType = no_data
                        p.push(0); // heightmap tidak ada
                        p.push(0); // renderHeightmapType = no_data
                        p.push(0); // renderHeightmap tidak ada
                        p.push(0); // blobId tidak ada
                    } else {
                        p.push(6); // result = success_all_air
                        p.push(0); // payload tidak ada
                        p.push(0); // heightmapType = no_data
                        p.push(0); // heightmap tidak ada
                        p.push(0); // renderHeightmapType = no_data
                        p.push(0); // renderHeightmap tidak ada
                        p.push(0); // blobId tidak ada
                    }
                }
                send_game_packet(peer, sock, src, PK_SUBCHUNK, &p)?;
            }
        }
        PK_DISCONNECT => {
            if let Some(pl) = player_leave(&src) {
                log_event(&format!("[game] {} keluar", pl.name));
                chat_push(format!("[brs] {} keluar dari server", pl.name));
            }
            // Simpan blok saat pemain keluar (Issue #2)
            let dir = {
                let guard = SERVER_DIR
                    .get_or_init(|| std::sync::Mutex::new(String::new()))
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                (*guard).clone()
            };
            if !dir.is_empty() {
                let world_name = {
                    let g = peers.lock().unwrap_or_else(|e| e.into_inner());
                    g.get(&src).map(|p| p.step.name.clone()).unwrap_or_default()
                };
                if !world_name.is_empty() {
                    world_blocks_save(&dir, &world_name);
                }
            }
        }
        PK_PLAYER_AUTH_INPUT => {
            // Pemain mengirim input gerakan. Parse posisi (approximasi format Bedrock).
            if payload.len() >= 20 {
                let mut pos = 0usize;
                // Baca tick (varint) lalu posisi (3 float LE)
                let _tick = get_uv(payload, &mut pos).unwrap_or(0);
                if pos + 12 <= payload.len() {
                    let x = f32::from_le_bytes([payload[pos], payload[pos+1], payload[pos+2], payload[pos+3]]);
                    let y = f32::from_le_bytes([payload[pos+4], payload[pos+5], payload[pos+6], payload[pos+7]]);
                    let z = f32::from_le_bytes([payload[pos+8], payload[pos+9], payload[pos+10], payload[pos+11]]);
                    // Perbarui posisi pemain di registri
                    let mut ps = players_ref();
                    if let Some(p) = ps.iter_mut().find(|p| p.addr == src.to_string()) {
                        p.x = x;
                        p.y = y;
                        p.z = z;
                        if pos + 20 <= payload.len() {
                            p.pitch = f32::from_le_bytes([payload[pos+12], payload[pos+13], payload[pos+14], payload[pos+15]]);
                            p.yaw = f32::from_le_bytes([payload[pos+16], payload[pos+17], payload[pos+18], payload[pos+19]]);
                        }
                    }
                    drop(ps);
                    // Siarkan posisi baru ke semua pemain lain
                    broadcast_players(sock, peers, Some(src));
                }
            }
        }
        PK_INVENTORY_TRANSACTION => {
            // Pemain pecah atau pasang blok. Simpan perubahan ke WORLD_BLOCKS (Issue #2).
            // Format pendekatan: baca posisi blok (3 i32 LE) dan runtime id (u32 LE).
            if payload.len() >= 16 {
                // Skip header sederhana (transaction type, dll.)
                let _tt = payload.first().copied().unwrap_or(0);
                let pos = 1usize;
                if pos + 15 <= payload.len() {
                    let x = i32::from_le_bytes([payload[pos], payload[pos+1], payload[pos+2], payload[pos+3]]);
                    let y = i32::from_le_bytes([payload[pos+4], payload[pos+5], payload[pos+6], payload[pos+7]]);
                    let z = i32::from_le_bytes([payload[pos+8], payload[pos+9], payload[pos+10], payload[pos+11]]);
                    let runtime_id = u32::from_le_bytes([payload[pos+12], payload[pos+13], payload[pos+14], payload[pos+15]]);
                    world_blocks_set(x, y, z, runtime_id);
                    log_event(&format!("[game] blok di ({},{},{}) -> runtime {}", x, y, z, runtime_id));
                }
            }
        }
        PK_COMMAND_REQUEST => {
            // Perintah dalam game (/give, /tp, /stop, /help, dst.)
            let cmd = String::from_utf8_lossy(payload).trim().to_string();
            let parts: Vec<&str> = cmd.split_whitespace().collect();
            if parts.is_empty() {
                return Ok(());
            }
            let response = match parts[0] {
                "/help" | "help" => {
                    "[brs] Perintah: /help, /stop, /tp <x> <y> <z>, /give <item>".to_string()
                }
                "/stop" | "stop" => {
                    SHUTDOWN.store(true, std::sync::atomic::Ordering::SeqCst);
                    "[brs] Server akan berhenti...".to_string()
                }
                "/tp" | "tp" => {
                    if parts.len() >= 4 {
                        if let (Ok(x), Ok(y), Ok(z)) = (parts[1].parse::<f32>(), parts[2].parse::<f32>(), parts[3].parse::<f32>()) {
                            let mut ps = players_ref();
                            if let Some(p) = ps.iter_mut().find(|p| p.addr == src.to_string()) {
                                p.x = x;
                                p.y = y;
                                p.z = z;
                            }
                            drop(ps);
                            broadcast_players(sock, peers, Some(src));
                            format!("[brs] Dipindahkan ke ({:.1}, {:.1}, {:.1})", x, y, z)
                        } else {
                            "[brs] Penggunaan: /tp <x> <y> <z>".to_string()
                        }
                    } else {
                        "[brs] Penggunaan: /tp <x> <y> <z>".to_string()
                    }
                }
                _ => {
                    format!("[brs] Perintah tidak dikenal: {}", parts[0])
                }
            };
            let mut tx = vec![];
            put_text_chat(&mut tx, "[brs]", &response);
            let _ = send_game_packet(peer, sock, src, PK_TEXT, &tx);
        }
        _ => {
            if std::env::var("BRS_UDP_DEBUG").is_ok() {
                eprintln!("[game] paket id={} belum ditangani ({} byte)", id, payload.len());
            }
        }
    }
    Ok(())
}

// LittleString: panjang i32 LE + UTF-8 (dipakai LoginTokens 1.21.90+)
fn get_lstr(p: &[u8], pos: &mut usize) -> Option<String> {
    if *pos + 4 > p.len() {
        return None;
    }
    let n = i32::from_le_bytes([p[*pos], p[*pos + 1], p[*pos + 2], p[*pos + 3]]);
    *pos += 4;
    if n < 0 || *pos + n as usize > p.len() {
        return None;
    }
    let s = String::from_utf8_lossy(&p[*pos..*pos + n as usize]).to_string();
    *pos += n as usize;
    Some(s)
}

// ambil displayName/identity/XUID dari klaim JWT terakhir pada chain
fn claims_from_chain(chain: &str) -> (String, String, String) {
    let mut out = (String::new(), String::new(), String::new());
    if let Ok(j) = parse(chain) {
        let toks = match j {
            J::Arr(v) => v,
            J::Obj(_) => {
                // 1.21.90+: {"Certificate": "{ \"chain\": [...] }"}
                match j.get("Certificate").and_then(|v| v.as_str()) {
                    Some(c) => match parse(c) {
                        Ok(cc) => match cc.get("chain").and_then(|v| v.as_arr()) {
                            Some(v) => v.clone(),
                            None => return out,
                        },
                        Err(_) => return out,
                    },
                    None => return out,
                }
            }
            _ => return out,
        };
        if let Some(tok) = toks.last().and_then(|v| v.as_str()) {
            let parts: Vec<&str> = tok.split('.').collect();
            if parts.len() >= 2 {
                if let Ok(c) = parse(&String::from_utf8_lossy(&b64url_decode(parts[1]))) {
                    if let Some(ex) = c.get("extraData") {
                        out.0 = ex
                            .get("displayName")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        out.1 = ex
                            .get("identity")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        out.2 = ex
                            .get("XUID")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                    }
                }
            }
        }
    }
    out
}

// baca connection request Login: [int32 LE chainLen][chain JSON][int32 LE tokenLen][token]
fn parse_login(p: &[u8]) -> (String, String, String) {
    let mut name = String::new();
    let mut uuid = String::new();
    let mut xuid = String::new();
    if p.len() < 4 {
        return (name, uuid, xuid);
    }
    let ver_be = i32::from_be_bytes([p[0], p[1], p[2], p[3]]);
    // 1.21.90+: protocol i32 BE + varint length + LoginTokens{identity, client}
    if ver_be >= 2193 && ver_be <= 2272 {
        let mut pos = 4usize;
        if let Some(_len) = get_uv(p, &mut pos) {
            if let Some(identity) = get_lstr(p, &mut pos) {
                if let Some(client) = get_lstr(p, &mut pos) {
                    if let Ok(j) = parse(&client) {
                        name = j.get("displayName").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        uuid = j.get("SelfSignedId").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        xuid = j.get("xuid").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    }
                    if name.is_empty() {
                        let (n, u, x) = claims_from_chain(&identity);
                        name = n;
                        uuid = u;
                        xuid = x;
                    }
                }
            }
        }
    } else {
        // format lama: [int32 LE chainLen][chain][int32 LE tokenLen][client JSON]
        let n = i32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        if n >= 0 && (n as usize) + 4 <= p.len() {
            let chain = String::from_utf8_lossy(&p[4..4 + n as usize]).to_string();
            let mut pos = 4 + n as usize;
            if pos + 4 <= p.len() {
                let tlen = i32::from_le_bytes([p[pos], p[pos + 1], p[pos + 2], p[pos + 3]]);
                pos += 4;
                if tlen >= 0 {
                    let end = (pos + tlen as usize).min(p.len());
                    if let Ok(j) = parse(&String::from_utf8_lossy(&p[pos..end])) {
                        name = j.get("displayName").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        uuid = j.get("SelfSignedId").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        xuid = j.get("xuid").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    }
                }
            }
            if name.is_empty() {
                let (n, u, x) = claims_from_chain(&chain);
                name = n;
                uuid = u;
                xuid = x;
            }
        }
    }
    if name.is_empty() {
        name = "Player".to_string();
    }
    if uuid.is_empty() {
        uuid = format!("{:016x}", now_secs());
    }
    (name, uuid, xuid)
}

// console server: stop, list, say, help
// Jalankan satu perintah console. Mengembalikan (lanjut?, baris balasan) supaya
// bisa dipakai baik dari stdin maupun dari console TCP lokal (dipakai TUI).
pub fn console_exec(line: &str) -> (bool, Vec<String>) {
    let cmd = line.split_whitespace().next().unwrap_or("").to_lowercase();
    let arg = line.trim_start();
    let arg = arg[cmd.len()..].trim();
    let mut out: Vec<String> = vec![];
    match cmd.as_str() {
        "stop" | "exit" | "quit" => {
            out.push("[core] console: sinyal dihentikan diterima".to_string());
            SHUTDOWN.store(true, std::sync::atomic::Ordering::SeqCst);
            return (false, out);
        }
        "list" => {
            let snap: Vec<String> = players_ref().iter().map(|p| p.name.clone()).collect();
            out.push(format!("[console] {} pemain online: {}", snap.len(), snap.join(", ")));
        }
        "say" => {
            if arg.is_empty() {
                out.push("[console] pakai: say <pesan>".to_string());
            } else {
                let l = format!("[Server] {}", arg);
                log_event(&format!("[chat] {}", l));
                chat_push(l.clone());
                out.push(format!("[chat] {}", l));
            }
        }
        "kick" => {
            let mut ps = players_ref();
            if let Some(i) = ps.iter().position(|p| p.name.eq_ignore_ascii_case(arg)) {
                let p = ps.remove(i);
                log_event(&format!("[core] {} dikick (console)", p.name));
                out.push(format!("[core] {} dikick", p.name));
            } else {
                out.push(format!("[console] pemain '{}' tidak ditemukan", arg));
            }
        }
        "help" => out.push(
            "[console] perintah: stop, list, say <pesan>, kick <nama>, help".to_string(),
        ),
        "" => {}
        _ => out.push(format!("[console] '{}' tidak dikenal (ketik help)", cmd)),
    }
    for l in &out {
        log_event(l);
    }
    (true, out)
}

pub fn console_command(line: &str) -> bool {
    let (go, out) = console_exec(line);
    for l in out {
        println!("{}", l);
    }
    go
}

// ===================== DDNS (nama tetap, IP berubah) =====================
// Konfigurasi disimpan di <dir>/ddns.conf supaya TUI, Web UI, dan core memakai
// sumber yang sama. Update otomatis dijalankan oleh core bila aktif.
#[derive(Clone)]
pub struct DdnsCfg {
    pub enabled: bool,
    pub kind: String,   // duckdns | noip | custom
    pub domain: String, // DuckDNS
    pub token: String,  // DuckDNS
    pub host: String,   // No-IP
    pub user: String,   // No-IP
    pub pass: String,   // No-IP
    pub url: String,    // custom (dengan penanda {IP})
    pub interval: u64,  // detik
}

impl Default for DdnsCfg {
    fn default() -> Self {
        DdnsCfg {
            enabled: false,
            kind: "duckdns".to_string(),
            domain: String::new(),
            token: String::new(),
            host: String::new(),
            user: String::new(),
            pass: String::new(),
            url: String::new(),
            interval: 600,
        }
    }
}

fn ddns_path(dir: &str) -> PathBuf {
    PathBuf::from(dir).join("ddns.conf")
}
fn ddns_status_path(dir: &str) -> PathBuf {
    PathBuf::from(dir).join("ddns.status")
}

pub fn ddns_load(dir: &str) -> DdnsCfg {
    let mut c = DdnsCfg::default();
    if let Ok(text) = fs::read_to_string(ddns_path(dir)) {
        for line in text.lines() {
            let mut it = line.splitn(2, '=');
            let k = it.next().unwrap_or("").trim().to_string();
            let v = it.next().unwrap_or("").trim().to_string();
            match k.as_str() {
                "enabled" => c.enabled = v == "1" || v == "true",
                "kind" => c.kind = v,
                "domain" => c.domain = v,
                "token" => c.token = v,
                "host" => c.host = v,
                "user" => c.user = v,
                "pass" => c.pass = v,
                "url" => c.url = v,
                "interval" => c.interval = v.parse().unwrap_or(600),
                _ => {}
            }
        }
    }
    c
}

pub fn ddns_save(dir: &str, c: &DdnsCfg) -> Result<(), String> {
    let text = format!(
        "enabled={}\nkind={}\ndomain={}\ntoken={}\nhost={}\nuser={}\npass={}\nurl={}\ninterval={}\n",
        if c.enabled { "1" } else { "0" },
        c.kind,
        c.domain,
        c.token,
        c.host,
        c.user,
        c.pass,
        c.url,
        c.interval
    );
    write_file(&ddns_path(dir), text.as_bytes())
}

fn ddns_url(c: &DdnsCfg, ip: &str) -> String {
    let raw = match c.kind.as_str() {
        "duckdns" => format!(
            "https://www.duckdns.org/update?domains={}&token={}&ip={}",
            c.domain, c.token, ip
        ),
        "noip" => format!(
            "http://{}:{}@dynupdate.no-ip.com/nic/update?hostname={}&myip={}",
            c.user, c.pass, c.host, ip
        ),
        _ => c.url.replace("{IP}", ip).replace("{LAN}", ip),
    };
    raw
}

fn ddns_write_status(dir: &str, msg: &str) {
    let now = stamp();
    let _ = write_file(
        &ddns_status_path(dir),
        format!("time={}\nmsg={}\n", now, msg).as_bytes(),
    );
}

pub fn ddns_status(dir: &str) -> String {
    match fs::read_to_string(ddns_status_path(dir)) {
        Ok(t) => {
            let mut out = String::new();
            for line in t.lines() {
                if let Some(v) = line.strip_prefix("time=") {
                    out.push_str(v);
                    out.push(' ');
                }
                if let Some(v) = line.strip_prefix("msg=") {
                    out.push_str(v);
                }
            }
            if out.trim().is_empty() {
                "belum pernah diuji".to_string()
            } else {
                out.trim().to_string()
            }
        }
        Err(_) => "belum pernah diuji".to_string(),
    }
}

// satu kali update; mengembalikan baris hasil
pub fn ddns_update_once(dir: &str) -> String {
    let c = ddns_load(dir);
    if !c.enabled {
        return "DDNS nonaktif".to_string();
    }
    let ip = match stun_reflexive(std::time::Duration::from_millis(1200)) {
        Some((i, _)) => i,
        None => match http_public_ip(std::time::Duration::from_millis(2500)) {
            Some(i) => i,
            None => {
                ddns_write_status(dir, "gagal: IP publik tidak terdeteksi");
                return "gagal: IP publik tidak terdeteksi".to_string();
            }
        },
    };
    let url = ddns_url(&c, &ip);
    let host = if c.kind == "duckdns" {
        format!("{}.duckdns.org", c.domain)
    } else {
        c.host.clone()
    };
    let res = if url.starts_with("https://") {
        // butuh TLS -> pakai curl (tersedia di Termux), bukan crate luar
        let out = Command::new("curl").arg("-s").arg("-m").arg("15").arg(&url).output();
        match out {
            Ok(o) if o.status.success() => {
                format!("HTTP {}", String::from_utf8_lossy(&o.stdout).trim())
            }
            Ok(o) => format!("curl gagal ({})", o.status),
            Err(e) => format!("curl tidak ada: {}", e),
        }
    } else {
        match http_get_simple(&url, std::time::Duration::from_millis(6000)) {
            Some(r) => format!("{}", r),
            None => "gagal menghubungi layanan".to_string(),
        }
    };
    let msg = format!("{} -> {} [{}]", host, ip, res);
    ddns_write_status(dir, &msg);
    msg
}

// thread: cek konfigurasi berkala (30 detik) dan update sesuai interval
pub fn ddns_loop(dir: String) {
    let mut last: u64 = 0;
    loop {
        let cfg = ddns_load(&dir);
        if cfg.enabled {
            let now = now_secs();
            if now.saturating_sub(last) >= cfg.interval.max(60) {
                last = now;
                let m = ddns_update_once(&dir);
                log_event(&format!("[ddns] {}", m));
            }
        }
        thread::sleep(Duration::from_millis(2000));
    }
}

// Console TCP lokal di port 19132+1: TUI (atau alat lain) mengirim satu baris
// perintah dan membaca balasannya. Tanpa pustaka luar.
pub fn console_tcp_loop(port: u16) {
    let bind = format!("127.0.0.1:{}", port);
    let ls = match std::net::TcpListener::bind(&bind) {
        Ok(l) => l,
        Err(_) => return,
    };
    for conn in ls.incoming() {
        match conn {
            Ok(mut st) => {
                st.set_nodelay(true).ok();
                let mut rdr = std::io::BufReader::new(match st.try_clone() {
                    Ok(s) => s,
                    Err(_) => continue,
                });
                let mut line = String::new();
                // baca perintah sampai koneksi ditutup
                loop {
                    line.clear();
                    match std::io::BufRead::read_line(&mut rdr, &mut line) {
                        Ok(0) => break,
                        Ok(_) => {
                            let (go, out) = console_exec(line.trim());
                            let mut txt = out.join("\n");
                            if !txt.is_empty() {
                                txt.push('\n');
                            }
                            if st.write_all(txt.as_bytes()).is_err() {
                                break;
                            }
                            let _ = st.flush();
                            if !go {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
            Err(_) => continue,
        }
    }
}



// parse DCEP: DATA_CHANNEL_OPEN (0x03) atau DATA_CHANNEL_ACK (0x02)
pub fn sctp_parse_dcep(b: &[u8]) -> Option<DcepMsg> {
    if b.len() < 1 {
        return None;
    }
    if b.len() < 1 {
        return None;
    }
    match b[0] {
        0x02 => Some(DcepMsg::Ack),
        0x03 => {
            // channel type(1) priority(2) reliability(4) label_len(2) proto_len(2) label proto
            if b.len() < 12 {
                return None;
            }
            let ch_type = b[1];
            let prio = u16::from_be_bytes([b[2], b[3]]);
            let reliab = u32::from_be_bytes([b[4], b[5], b[6], b[7]]);
            let ll = u16::from_be_bytes([b[8], b[9]]) as usize;
            let pl = u16::from_be_bytes([b[10], b[11]]) as usize;
            if b.len() < 12 + ll + pl {
                return None;
            }
            let label = String::from_utf8_lossy(&b[12..12 + ll]).to_string();
            let _ = (prio, reliab);
            Some(DcepMsg::Open(0, ch_type, label))
        }
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_roundtrip() {
        for x in [0u64, 1, 127, 128, 300, 16383, 1_000_000, u64::MAX] {
            let mut b = vec![];
            put_uv(&mut b, x);
            let mut p = 0usize;
            assert_eq!(get_uv(&b, &mut p), Some(x));
            assert_eq!(p, b.len());
        }
        for x in [0i64, -1, 1, -64, 64, i32::MIN as i64, i32::MAX as i64] {
            let mut b = vec![];
            put_vz(&mut b, x);
            let mut p = 0usize;
            assert_eq!(get_vz(&b, &mut p), Some(x));
        }
    }

    #[test]
    fn login_new_format_roundtrip() {
        let identity = "{\"Certificate\":\"{\\\"chain\\\":[]}\"}";
        let client = "{\"displayName\":\"Uji\",\"SelfSignedId\":\"uuid-uji\",\"xuid\":\"42\"}";
        let mut tok = vec![];
        put_i32(&mut tok, identity.len() as i32);
        tok.extend_from_slice(identity.as_bytes());
        put_i32(&mut tok, client.len() as i32);
        tok.extend_from_slice(client.as_bytes());
        let mut p = vec![];
        p.extend_from_slice(&2225i32.to_be_bytes());
        put_uv(&mut p, tok.len() as u64);
        p.extend_from_slice(&tok);
        let (n, u, x) = parse_login(&p);
        assert_eq!(n, "Uji");
        assert_eq!(u, "uuid-uji");
        assert_eq!(x, "42");
    }

    #[test]
    fn flat_chunk_payload_shape() {
        let b = flat_chunk_payload(2225);
        let b70 = flat_chunk_payload(2259);
        let mut p = 0usize;
        for sec in 0..9u8 {
            assert_eq!(b[p], 9); // versi subchunk
            p += 1;
            assert_eq!(b[p], 2); // dua layer
            p += 1;
            assert_eq!(b[p], sec); // Y relatif
            p += 1;
            for _ in 0..2 {
                assert_eq!(b[p], 0); // storage uniform
                p += 1;
                let mut q = p;
                assert!(get_uv(&b, &mut q).is_some());
                p = q;
            }
        }
        for _ in 0..9 {
            assert_eq!(b[p], 3); // biome: 1 bit/network
            p += 1 + 512 + 1 + 1;
        }
        assert_eq!(&b[p..], &[0, 0]); // border blocks + TAG_End
        // protokol 2259 (BDS 1.26.70.3) memakai runtime id blok berbeda
        assert_ne!(b, b70); // ID blok berbeda sesuai protokol
    }

    #[test]
    fn network_nbt_empty_compound() {
        let mut b = vec![];
        nbt_root(&mut b, &tag_comp(vec![]));
        // 10 (compound), u16 LE panjang nama = 0, 0 (end)
        assert_eq!(b, vec![10, 0, 0, 0]);
    }

#[test]
    fn crc32_known_values() {
        assert_eq!(crc32(b"hello"), 0x3610_a686);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn zip_magic_and_roundtrip() {
        // Build a temp tree: root dir entry + one nested dir + one file.
        let root = std::env::temp_dir().join("brserver_zip_test_tree");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("db")).unwrap();
        std::fs::write(root.join("level.dat"), b"level-payload").unwrap();
        std::fs::write(root.join("db/000001.ldb"), vec![0u8, 1, 2, 3, 255]).unwrap();

        let out = std::env::temp_dir().join("brserver_zip_test_tree.mcworld");
        let n = write_dir_zip(&root, &out).unwrap();

        // entries: db/ + db/000001.ldb + level.dat
        assert_eq!(n, 3);

        let data = std::fs::read(&out).unwrap();
        assert!(data.len() > 22);
        assert_eq!(&data[0..4], &[0x50, 0x4b, 0x03, 0x04]);
        // EOCD signature sits at data.len()-22.
        assert_eq!(
            &data[data.len() - 22..data.len() - 18],
            &[0x50, 0x4b, 0x05, 0x06]
        );

        // Verify the stored payload is intact and CRC matches.
        let pos = find(&data, b"level-payload").unwrap();
        assert!(pos > 30);
        assert_eq!(data[pos..pos + 13], b"level-payload"[..]);

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&out);
    }

    fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
        hay.windows(needle.len()).position(|w| w == needle)
    }

#[test]
    fn roundtrip_object() {
        let src = r#"[{"name":"Alex","xuid":"123","ignore":true}]"#;
        let j = parse(src).unwrap();
        assert_eq!(j.as_arr().unwrap().len(), 1);
        assert_eq!(j.get("missing"), None);
        println!("decoded: {}", j.encode());
    }

    #[test]
    fn encode_escapes() {
        let j = J::Obj(vec![(
            "t".to_string(),
            J::Str("a\"b\\c\nd".to_string()),
        )]);
        let out = j.encode();
        assert_eq!(out, r#"{"t":"a\"b\\c\nd"}"#);
    }

    #[test]
    fn rejects_trailing() {
        assert!(parse("{} x").is_err());
    }
}

// ===================== uilite (UI kit) =====================
// ------------------------------ ANSI core ------------------------------

pub fn esc(s: &str, code: &str) -> String {
    format!("\u{1b}[{}m{}\u{1b}[0m", code, s)
}

pub fn dim(s: &str) -> String {
    esc(s, "2")
}
pub fn cyan(s: &str) -> String {
    esc(s, "36")
}
pub fn green(s: &str) -> String {
    esc(s, "32")
}
pub fn yellow(s: &str) -> String {
    esc(s, "33")
}
pub fn red(s: &str) -> String {
    esc(s, "31")
}
pub fn blue(s: &str) -> String {
    esc(s, "34")
}
pub fn magenta(s: &str) -> String {
    esc(s, "35")
}

pub fn status_color(status: &str) -> String {
    match status {
        "RUNNING" => green("● RUNNING"),
        "EXITED" => cyan("● EXITED"),
        "STOPPED" => yellow("● STOPPED"),
        "ERROR" => red("● ERROR"),
        _ => dim("● IDLE"),
    }
}

pub fn visual_len(s: &str) -> usize {
    let mut chars = s.chars();
    let mut n = 0usize;
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c2 in chars.by_ref() {
                if c2 == 'm' {
                    break;
                }
            }
        } else {
            n += 1;
        }
    }
    n
}

pub fn truncate_visual(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut n = 0usize;
    let mut escape = false;

    for c in s.chars() {
        if escape {
            out.push(c);
            if c == 'm' {
                escape = false;
            }
        } else if c == '\u{1b}' {
            out.push(c);
            escape = true;
        } else if n < max {
            out.push(c);
            n += 1;
        }
    }
    out
}

pub fn pad_visual(s: &str, width: usize) -> String {
    let n = width.saturating_sub(visual_len(s));
    format!("{}{}", s, " ".repeat(n))
}

pub fn kv(key: &str, value: String) -> String {
    format!("{}{}", dim(&format!("{:<8} ", key)), value)
}

pub fn boxed(title: &str, lines: &[String], width: usize) -> String {
    let inner = width.saturating_sub(2);
    let title_line = format!(" {} ", title);
    let used = visual_len(&title_line);
    let fill = inner.saturating_sub(used);

    let mut out = String::new();
    out.push_str(&format!("┌{}{}┐\n", title_line, "─".repeat(fill)));

    for line in lines {
        let safe = truncate_visual(line, inner.saturating_sub(2));
        let pad = inner.saturating_sub(visual_len(&safe).saturating_add(2));
        out.push_str(&format!("│ {}{} │\n", safe, " ".repeat(pad)));
    }

    out.push_str(&format!("└{}┘\n", "─".repeat(inner)));
    out
}

// ------------------------------ HTML core -------------------------------

pub fn html_escape(s: &str) -> String {
    s.replace('&', "\u{26}amp;")
        .replace('<', "\u{26}lt;")
        .replace('>', "\u{26}gt;")
        .replace('"', "\u{26}quot;")
        .replace('\'', "\u{26}apos;")
}

pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let h = &bytes[i + 1..=i + 2];
                if let Ok(hex) = std::str::from_utf8(h) {
                    if let Ok(v) = u8::from_str_radix(hex, 16) {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                }
                out.push(bytes[i]);
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{:02X}", other)),
        }
    }
    out
}

pub fn query_value(path: &str, key: &str) -> Option<String> {
    let qs = path.splitn(2, '?').nth(1)?;
    for pair in qs.split('&') {
        let mut it = pair.splitn(2, '=');
        if it.next() == Some(key) {
            return it.next().map(|v| url_decode(v));
        }
    }
    None
}

#[allow(dead_code)]
pub fn html_attr(name: &str, value: &str) -> String {
    format!("{}=\"{}\"", name, html_escape(value))
}

pub fn html_page(title: &str, body: &str) -> String {
    let css = r#####"
*{box-sizing:border-box}
body{margin:0;font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;
background:#0b0e14;color:#e6edf3;min-height:100vh}
header{position:sticky;top:0;z-index:5;display:flex;gap:.75rem;align-items:center;
justify-content:space-between;padding:.9rem 1rem;background:rgba(13,17,23,.86);
backdrop-filter:blur(8px);border-bottom:1px solid #263041}
header .brand{font-weight:700;letter-spacing:.02em}
header .brand span{color:#79c0ff}
.wrap{max-width:1080px;margin:0 auto;padding:1rem}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(280px,1fr));gap:.85rem}
.card{background:#0d1117;border:1px solid #263041;border-radius:14px;padding:.95rem;
box-shadow:0 1px 0 rgba(255,255,255,.02),0 10px 30px rgba(1,4,9,.25)}
.card h2{margin:0 0 .7rem;font-size:.82rem;letter-spacing:.12em;text-transform:uppercase;color:#8b949e}
.stat{display:flex;justify-content:space-between;gap:.5rem;padding:.28rem 0;border-bottom:1px dashed #21262d}
.stat:last-child{border-bottom:0}
.stat b{color:#e6edf3;font-weight:600}
.kv{color:#8b949e}
.btn{display:inline-flex;align-items:center;gap:.4rem;padding:.55rem .8rem;margin:.18rem .3rem .18rem 0;
border:0;border-radius:10px;background:#1f6feb;color:#fff;font:inherit;font-size:.85rem;cursor:pointer;
text-decoration:none;transition:transform .05s ease,filter .15s ease}
.btn:hover{filter:brightness(1.08)}
.btn:active{transform:translateY(1px)}
.btn.warn{background:#da3633}
.btn.ok{background:#238636}
.btn.ghost{background:#30363d}
.btn.blue{background:#388bfd}
form{display:flex;flex-wrap:wrap;gap:.5rem;margin-top:.5rem}
input,select{background:#161b22;color:#e6edf3;border:1px solid #30363d;border-radius:8px;
padding:.5rem .6rem;font:inherit;font-size:.85rem;min-width:120px}
table{width:100%;border-collapse:collapse;font-size:.85rem}
th,td{text-align:left;padding:.45rem .35rem;border-bottom:1px solid #21262d}
th{color:#8b949e;font-weight:600;font-size:.75rem;letter-spacing:.06em;text-transform:uppercase}
code{color:#79c0ff;word-break:break-all}
.badge{display:inline-block;padding:.16rem .5rem;border-radius:999px;font-size:.72rem;letter-spacing:.04em}
.b-ok{background:rgba(35,134,54,.18);color:#56d364;border:1px solid rgba(35,134,54,.45)}
.b-idle{background:rgba(139,148,158,.15);color:#c9d1d9;border:1px solid rgba(139,148,158,.35)}
.b-run{background:rgba(31,111,235,.18);color:#79c0ff;border:1px solid rgba(31,111,235,.45)}
.b-warn{background:rgba(218,54,51,.18);color:#ff7b72;border:1px solid rgba(218,54,51,.45)}
.pre{background:#161b22;border:1px solid #263041;border-radius:10px;padding:.65rem .75rem;
white-space:pre-wrap;word-break:break-word;font-size:.82rem;color:#c9d1d9;max-height:220px;overflow:auto}
.footer{color:#8b949e;font-size:.75rem;padding:1rem;text-align:center}
ul{margin:.4rem 0;padding-left:1.1rem}
li{margin:.2rem 0}
@media(max-width:640px){.wrap{padding:.75rem}.card{border-radius:12px}}
"#####;
    format!(
        r#####"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{}</title>
<meta http-equiv="refresh" content="3">
<style>{}</style>
</head>
<body>
<header>
<div class="brand">brserver <span>· UI</span></div>
<div><a class="btn ghost" href="/">Refresh</a></div>
</header>
<div class="wrap">
{}
</div>
<div class="footer">Rust std only · no external libraries · brserver local UI</div>
</body>
</html>"#####,
        html_escape(title),
        css,
        body
    )
}

pub fn html_button(label: &str, href: &str, variant: &str) -> String {
    format!(
        "<a class=\"btn {}\" href=\"{}\">{}</a>",
        variant,
        html_escape(href),
        html_escape(label)
    )
}

pub fn html_stat(label: &str, value: String) -> String {
    format!(
        "<div class=\"stat\"><span class=\"kv\">{}</span><b>{}</b></div>",
        html_escape(label),
        html_escape(&value)
    )
}

pub fn html_stat_raw(label: &str, value_html: &str) -> String {
    format!(
        "<div class=\"stat\"><span class=\"kv\">{}</span><b>{}</b></div>",
        html_escape(label),
        value_html
    )
}

pub fn html_badge(label: &str, kind: &str) -> String {
    format!("<span class=\"badge {}\">{}</span>", kind, html_escape(label))
}

pub fn status_badge_html(status: &str) -> String {
    let kind = match status {
        "RUNNING" => "b-run",
        "EXITED" => "b-warn",
        "STOPPED" => "b-idle",
        "ERROR" => "b-warn",
        _ => "b-idle",
    };
    html_badge(status, kind)
}

pub fn html_card(title: &str, inner: &str) -> String {
    format!("<section class=\"card\"><h2>{}</h2>{}</section>", html_escape(title), inner)
}

pub fn html_pre(text: &str) -> String {
    format!("<div class=\"pre\">{}</div>", html_escape(text))
}

#[allow(dead_code)]
pub fn html_table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = String::from("<table><thead><tr>");
    for h in headers {
        out.push_str(&format!("<th>{}</th>", html_escape(h)));
    }
    out.push_str("</tr></thead><tbody>");
    for r in rows {
        out.push_str("<tr>");
        for c in r {
            out.push_str(&format!("<td>{}</td>", html_escape(c)));
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
    out
}

// ===================== tui =====================
#[derive(Default)]
struct TuiState {
    dir: String,
    core: String,
    proc: Option<Child>,
    status: String,
    pid: String,
    rss: String,
    exit_code: String,
    message: String,
    web: Option<Child>,
    web_url: String,
    net_lan: String,
    net_public: String,
    log_scroll: usize,
    players: Vec<String>,
    players_at: u64,
    started_at: u64,
    follow: bool,
    help: bool,
    world_menu: bool,
    world_sel: usize,
    web_message: String,
    server_port: String,
    logs: Arc<Mutex<Vec<String>>>,
    pending_hardcore: Option<String>,
    stdin: Option<std::process::ChildStdin>,
    auto_restart: bool,
    restart_count: u32,
    user_stopped: bool,
}

fn lock(state: &Arc<Mutex<TuiState>>) -> MutexGuard<'_, TuiState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

// Input satu baris yang jalan baik di mode raw maupun tidak: baca per byte
// sampai Enter, dengan dukungan Backspace. (read_line tak berguna di raw mode.)
// Buang sisa input di stdin (misal tombol Enter yang digunakan untuk
// memilih menu, yang masih tertinggal di buffer sebelum prompt teks).
// Hanya buang hingga baris pertama (atau EOF), lalu hentikan: jawaban
// prompt (nama world, dsb.) yang masih di buffer harus tetap tersedia.
// Buang sisa input yang menempel di stdin (non-blocking: VMIN=0).
// Dipanggil sebelum prompt agar tidak ada karakter lepas yang terbaca sebagai jawaban.
fn drain_stdin() {
    use std::os::unix::io::AsRawFd as _;
    let fd = std::io::stdin().as_raw_fd();
    // Non-blocking untuk durasi drain (VMIN=0, VTIME=0).
    rawterm::set_vtime();
    let mut bb = [0u8; 1];
    loop {
        match winsz::read_byte(fd, &mut bb) {
            0 | -1 => break,
            _ => {
                if bb[0] == b'\n' || bb[0] == b'\r' {
                    break;
                }
            }
        }
    }
    // Kembalikan ke blocking 1 byte (VMIN=1) untuk pemakaian selanjutnya.
    rawterm::set_raw();
}

// Baca input pengguna dalam raw mode (byte-per-byte), sehingga berfungsi
// baik terminal dalam mode cooked maupun raw. Tidak pernah blokir menunggu
// newline sebelum prompt tampil — drain_stdin sudah non-blocking di atas.
fn prompt(label: &str) -> Option<String> {
    use std::os::unix::io::AsRawFd as _;
    let saved = rawterm::get();
    rawterm::set_raw(); // VMIN=1: read_byte blokir 1 byte sampai ada input
    drain_stdin();      // non-blocking: buang sisa input lama
    print!("{}", label);
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let result = loop {
        let mut b = [0u8; 1];
        let fd = std::io::stdin().as_raw_fd();
        match winsz::read_byte(fd, &mut b) {
            0 | -1 => break None,
            _ => match b[0] {
                b'\r' | b'\n' => {
                    println!();
                    break Some(line);
                }
                0x03 => break None, // Ctrl-C
                0x7f | 0x08 => {
                    if line.pop().is_some() {
                        print!("\u{8} \u{8}");
                        let _ = std::io::stdout().flush();
                    }
                }
                c if (0x20..0x7f).contains(&c) => {
                    line.push(c as char);
                    print!("{}", c as char);
                    let _ = std::io::stdout().flush();
                }
                _ => {}
            },
        }
    };
    // Kembalikan mode terminal asli (cooked) sebelum kembali ke loop TUI.
    if let Some(s) = saved {
        rawterm::restore(&s);
    }
    result
}

fn push_log(logs: &Arc<Mutex<Vec<String>>>, line: String) {
    let mut v = logs.lock().unwrap_or_else(|e| e.into_inner());
    v.push(line);
    if v.len() > 500 {
        let overflow = v.len() - 500;
        v.drain(0..overflow);
    }
}

fn spawn_log_reader<R: std::io::Read + Send + 'static>(
    logs: Arc<Mutex<Vec<String>>>,
    stream: R,
) {
    std::thread::spawn(move || {
        let reader = std::io::BufReader::new(stream);
        for line in reader.lines() {
            match line {
                Ok(v) => push_log(&logs, v),
                Err(_) => break,
            }
        }
    });
}

fn read_vmrss(pid: &str) -> Option<String> {
    let path = PathBuf::from("/proc").join(pid).join("status");
    let s = std::fs::read_to_string(path).ok()?;
    for line in s.lines() {
        if line.starts_with("VmRSS:") {
            return Some(line.trim().to_string());
        }
    }
    None
}

fn monitor_server(state: &Arc<Mutex<TuiState>>) {
    let logs = {
        let st = lock(state);
        std::sync::Arc::clone(&st.logs)
    };

    loop {
        let poll: Result<Option<i32>, String> = {
            let mut st = lock(state);
            if st.proc.is_none() {
                return;
            }
            match st.proc.as_mut() {
                Some(child) => match child.try_wait() {
                    Ok(Some(status)) => {
                        st.status = "EXITED".to_string();
                        st.exit_code = status.code().unwrap_or(-1).to_string();
                        st.pid = String::new();
                        st.proc = None;
                        st.stdin = None;
                        Ok(Some(status.code().unwrap_or(-1)))
                    }
                    Ok(None) => Ok(None),
                    Err(e) => {
                        let msg = e.to_string();
                        st.status = "ERROR".to_string();
                        st.message = format!("wait failed: {}", msg);
                        st.proc = None;
                        st.stdin = None;
                        Err(msg)
                    }
                },
                None => Ok(None),
            }
        };

        let code = match poll {
            Ok(Some(c)) => {
                let snap = {
                    let mut st = lock(state);
                    (
                        st.auto_restart,
                        st.user_stopped,
                        st.restart_count,
                        st.dir.clone(),
                        st.core.clone(),
                        st.pending_hardcore.take(),
                    )
                };
                let (auto, user_stopped, count, dir, core, pending) = snap;

                if let Some(world) = pending {
                    let world_dir = std::path::PathBuf::from(&dir).join("worlds").join(&world);
                    let msg = match harden_level_dat(&world_dir) {
                        Ok(true) => format!("hardcore set: {}", world_dir.display()),
                        Ok(false) => format!("already hardcore: {}", world_dir.display()),
                        Err(e) => format!("harden failed: {}", e),
                    };
                    let mut st = lock(state);
                    st.message = msg;
                }

                if auto && !user_stopped {
                    push_log(
                        &logs,
                        format!("[brs] core exited (code {}), restarting (attempt {})", c, count + 1),
                    );
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    let resolved = resolve_core(&core);
                    match Command::new(&resolved)
                        .current_dir(&dir)
                        .stdin(std::process::Stdio::piped())
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::piped())
                        .spawn()
                    {
                        Ok(mut child) => {
                            let pid = child.id();
                            let stdin = child.stdin.take();
                            if let Some(out) = child.stdout.take() {
                                spawn_log_reader(std::sync::Arc::clone(&logs), out);
                            }
                            if let Some(err) = child.stderr.take() {
                                spawn_log_reader(std::sync::Arc::clone(&logs), err);
                            }
                            let mut st = lock(state);
                            st.proc = Some(child);
                            st.stdin = stdin;
                            st.status = "RUNNING".to_string();
                            st.pid = pid.to_string();
                            st.rss = String::new();
                            st.exit_code = String::new();
                            st.restart_count = count + 1;
                            st.user_stopped = false;
                            st.message = format!("restarted core (pid {})", pid);
                            push_log(&logs, format!("[brs] restarted core (pid {})", pid));
                            continue;
                        }
                        Err(e) => {
                            let msg = format!("restart failed: {}", e);
                            let mut st = lock(state);
                            st.status = "ERROR".to_string();
                            st.message = msg.clone();
                            push_log(&logs, format!("[brs] {}", msg));
                            return;
                        }
                    }
                }
                c
            }
            Ok(None) => {
                std::thread::sleep(std::time::Duration::from_secs(1));
                continue;
            }
            Err(_) => return,
        };

        let pid = {
            let st = lock(state);
            st.pid.clone()
        };
        if !pid.is_empty() {
            if let Some(rss) = read_vmrss(&pid) {
                let mut st = lock(state);
                st.rss = rss;
            }
        }
        let _ = code;
    }
}

fn tui_start_server(state: &Arc<Mutex<TuiState>>) {
    {
        let mut st = lock(state);
        if st.proc.is_some() {
            st.message = "server already running".to_string();
            return;
        }
    }

    let (dir, core) = {
        let st = lock(state);
        (st.dir.clone(), st.core.clone())
    };

    let core = resolve_core(&core);
    let logs = {
        let st = lock(state);
        Arc::clone(&st.logs)
    };
    {
        let mut v = logs.lock().unwrap_or_else(|e| e.into_inner());
        v.clear();
    }

    let mut cmd = build_core_command(&core, &dir);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    match cmd.spawn() {
        Ok(mut child) => {
            let pid = child.id();
            let stdin = child.stdin.take();
            if let Some(out) = child.stdout.take() {
                spawn_log_reader(Arc::clone(&logs), out);
            }
            if let Some(err) = child.stderr.take() {
                spawn_log_reader(Arc::clone(&logs), err);
            }
            {
                let mut st = lock(state);
                st.started_at = now_secs();
                st.players = vec![];
                st.proc = Some(child);
                st.stdin = stdin;
                st.status = "RUNNING".to_string();
                st.pid = pid.to_string();
                st.rss = read_vmrss(&pid.to_string()).unwrap_or_default();
                st.exit_code = String::new();
                st.restart_count = 0;
                st.user_stopped = false;
                st.message = format!("started {} (pid {})", core, pid);
                st.server_port = read_server_port(&PathBuf::from(&st.dir));
            }
            push_log(&logs, format!("[brs] started {} (pid {})", core, pid));
            let arc = Arc::clone(state);
            thread::spawn(move || monitor_server(&arc));
        }
        Err(e) => {
            let mut st = lock(state);
            st.status = "ERROR".to_string();
            st.message = format!("failed to start {}: {}", core, e);
            push_log(&logs, format!("[brs] failed to start {}: {}", core, e));
        }
    }
}

fn tui_stop_server(state: &Arc<Mutex<TuiState>>) {
    let mut st = lock(state);
    st.user_stopped = true;
    st.stdin = None;
    if let Some(mut child) = st.proc.take() {
        let _ = child.kill();
        let _ = child.wait();
        st.status = "STOPPED".to_string();
        st.pid = String::new();
        st.message = "server stopped".to_string();
    } else {
        st.message = "server is not running".to_string();
    }
}

fn tui_send_console(command: &str, state: &Arc<Mutex<TuiState>>) {
    let _logs = {
        let st = lock(state);
        Arc::clone(&st.logs)
    };
    let mut st = lock(state);
    if st.proc.is_none() {
        st.message = "server is not running".to_string();
        return;
    }
    // console TCP lokal milik core (port TCP server + 1)
    let port = {
        let sp = st.server_port.clone();
        let n: u16 = sp.parse().unwrap_or(19132);
        n.saturating_add(1)
    };
    let addr = format!("127.0.0.1:{}", port);
    match std::net::TcpStream::connect_timeout(
        &match addr.parse() {
            Ok(a) => a,
            Err(e) => {
                st.message = format!("console alamat salah: {}", e);
                return;
            }
        },
        Duration::from_millis(800),
    ) {
        Ok(mut sock) => {
            sock.set_read_timeout(Some(Duration::from_millis(1500))).ok();
            if sock.write_all(format!("{}\n", command).as_bytes()).is_err() {
                st.message = "console: gagal mengirim".to_string();
                return;
            }
            let _ = sock.flush();
            let mut reply = String::new();
            let mut buf = [0u8; 2048];
            loop {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => reply.push_str(&String::from_utf8_lossy(&buf[..n])),
                    Err(_) => break,
                }
            }
            let lines: Vec<&str> = reply.lines().filter(|l| !l.is_empty()).collect();
            st.message = format!("console: {}", lines.join(" | "));
        }
        Err(_) => {
            st.message = format!("console TCP {} belum siap (server jalan?)", addr);
        }
    }
}

fn tui_restart_server(state: &Arc<Mutex<TuiState>>) {
    {
        let mut st = lock(state);
        st.user_stopped = true;
    }
    tui_stop_server(state);
    tui_start_server(state);
}


// Tanya satu perintah ke console TCP core dan kembalikan balasannya.
// (dipakai panel pemain online di TUI)
fn console_query(cmd: &str, port: u16, timeout: Duration) -> Option<String> {
    let addr = format!("127.0.0.1:{}", port);
    let mut sock = std::net::TcpStream::connect_timeout(&addr.parse().ok()?, timeout).ok()?;
    sock.set_read_timeout(Some(timeout)).ok();
    sock.write_all(format!("{}\n", cmd).as_bytes()).ok()?;
    let _ = sock.flush();
    let mut out = String::new();
    let mut buf = [0u8; 2048];
    loop {
        match sock.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.push_str(&String::from_utf8_lossy(&buf[..n])),
            Err(_) => break,
        }
    }
    Some(out)
}

// thread pembaruan data TUI: daftar pemain dari core (tiap 2 detik)
fn tui_poll_players(state: Arc<Mutex<TuiState>>) {
    loop {
        let (port, running) = {
            let st = lock(&state);
            let n: u16 = st.server_port.parse().unwrap_or(19132);
            (n.saturating_add(1), st.proc.is_some())
        };
        if running {
            if let Some(reply) = console_query("list", port, Duration::from_millis(1200)) {
                let mut names: Vec<String> = vec![];
                for line in reply.lines().filter(|l| l.contains("pemain online")) {
                    if let Some(rest) = line.splitn(2, ':').nth(1) {
                        for n in rest.split(',') {
                            let t = n.trim();
                            if !t.is_empty() {
                                names.push(t.to_string());
                            }
                        }
                    }
                }
                let mut st = lock(&state);
                st.players = names;
                st.players_at = now_secs();
            } else {
                let mut st = lock(&state);
                st.players = vec![];
            }
        } else {
            let mut st = lock(&state);
            st.players = vec![];
        }
        thread::sleep(Duration::from_millis(2000));
    }
}

// durasi berjalan (mm:ss atau h:mm:ss)
fn uptime_str(from: u64) -> String {
    if from == 0 {
        return dim("-").to_string();
    }
    let t = now_secs().saturating_sub(from);
    let (h, m, sec) = (t / 3600, (t % 3600) / 60, t % 60);
    if h > 0 {
        format!("{}j {}m {}d", h, m, sec)
    } else {
        format!("{}m {}d", m, sec)
    }
}

fn st_web_running(state: &Arc<Mutex<TuiState>>) -> bool {
    let mut st = lock(state);
    if let Some(child) = st.web.as_mut() {
        match child.try_wait() {
            Ok(Some(_)) => {
                st.web = None;
                false
            }
            Ok(None) => true,
            Err(_) => {
                st.web = None;
                false
            }
        }
    } else {
        false
    }
}

fn tui_start_web(state: &Arc<Mutex<TuiState>>) {
    let (dir, core) = {
        let st = lock(state);
        (st.dir.clone(), st.core.clone())
    };

    if st_web_running(state) {
        let mut st = lock(state);
        st.web_message = "web UI already running".to_string();
        return;
    }
    let _web_ip = lan_address();

    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            let mut st = lock(state);
            st.web_message = format!("cannot locate brs binary: {}", e);
            return;
        }
    };

    let result = Command::new(exe)
        .arg("ui")
        .arg("--dir")
        .arg(&dir)
        .arg("--core")
        .arg(&core)
        .arg("--host")
        .arg("0.0.0.0")
        .arg("--port")
        .arg("19131")
        .spawn();

    match result {
        Ok(child) => {
            let mut st = lock(state);
            st.web = Some(child);
            st.web_url = format!("http://{}:19131", lan_address());
            st.web_message = "web UI running".to_string();
        }
        Err(e) => {
            let mut st = lock(state);
            st.web_message = format!("failed to start web UI: {}", e);
        }
    }
}

fn tui_stop_web(state: &Arc<Mutex<TuiState>>) {
    let mut st = lock(state);
    if let Some(mut child) = st.web.take() {
        let _ = child.kill();
        let _ = child.wait();
        st.web_message = "web UI stopped".to_string();
    } else {
        st.web_message = "web UI is not running".to_string();
    }
}

fn tui_new_world(state: &Arc<Mutex<TuiState>>) {
    let dir = {
        let st = lock(state);
        st.dir.clone()
    };

    let name = match prompt("World name: ") {
        Some(v) => v,
        None => return,
    };
    if name.is_empty() {
        let mut st = lock(state);
        st.message = "world name is empty".to_string();
        return;
    }
    let seed = prompt("Seed (optional): ").unwrap_or_default();
    let mode = prompt("Gamemode [survival]: ").unwrap_or_default();
    let mode = if mode.is_empty() {
        "survival".to_string()
    } else {
        mode
    };
    let diff = prompt("Difficulty [hard]: ").unwrap_or_default();
    let diff = if diff.is_empty() {
        "hard".to_string()
    } else {
        diff
    };

    let hardcore = prompt("Make hardcore? [y/N]: ")
        .map(|v| {
            let v = v.to_lowercase();
            v == "y" || v == "yes" || v == "1" || v == "true" || v == "on"
        })
        .unwrap_or(false);

    let mode = if hardcore {
        "survival".to_string()
    } else {
        mode
    };
    let diff = if hardcore {
        "hard".to_string()
    } else {
        diff
    };

    let mut args = vec![
        "--dir".to_string(),
        dir.clone(),
        "--name".to_string(),
        name.clone(),
        "--gamemode".to_string(),
        mode,
        "--difficulty".to_string(),
        diff,
        "--force".to_string(),
    ];
    if !seed.is_empty() {
        args.push("--seed".to_string());
        args.push(seed);
    }
    match cmd_init(&args) {
        Ok(_) => {}
        Err(e) => {
            let mut st = lock(state);
            st.message = format!("gagal membuat world: {}", e);
            return;
        }
    }

    if hardcore {
        let world_dir = std::path::PathBuf::from(&dir)
            .join("worlds")
            .join(&name);
        if world_dir.join("level.dat").exists() {
            // Hardcore immediately since world exists.
            match harden_level_dat(&world_dir) {
                Ok(true) => {
                    let mut st = lock(state);
                    st.message = format!("hardcore set: {}", world_dir.display());
                }
                Ok(false) => {
                    let mut st = lock(state);
                    st.message = format!("already hardcore: {}", world_dir.display());
                }
                Err(e) => {
                    let mut st = lock(state);
                    st.message = format!("harden failed: {}", e);
                }
            }
        } else {
            // World not yet created: start core once to generate it.
            let mut st = lock(state);
            st.pending_hardcore = Some(name.clone());
            st.message = format!(
                "hardcore world prepared; starting core once to generate, then auto-harden: {}",
                name
            );
            drop(st);
            tui_start_server(state);
        }
    }
}

const MENU: [(&str, &str); 13] = [
    ("1", "start/stop server"),
    ("2", "start/stop web UI"),
    ("3", "create/prepare world"),
    ("4", "harden worlds"),
    ("5", "list worlds"),
    ("6", "change server dir"),
    ("7", "export .mcworld"),
    ("8", "backup world"),
    ("9", "players list"),
    ("0", "health check + IP (LAN/publik)"),
    ("a", "send console command"),
    ("b", "set/update DDNS"),
    ("q", "quit"),
];

// Mode terminal langsung lewat termios (tanpa memanggil stty), supaya
// keyboard/tombol tunggal terbaca tanpa Enter di Termux maupun terminal lain.
// ---------- ukuran terminal (ioctl TIOCGWINSZ, bukan stty size) ----------
#[cfg(not(windows))]
mod winsz {
    use std::os::raw::c_void;

    #[repr(C)]
    pub struct WinSize {
        pub row: u16,
        pub col: u16,
        pub xpixel: u16,
        pub ypixel: u16,
    }
    unsafe extern "C" {
        fn ioctl(fd: i32, req: u64, ...) -> i32;
        fn read(fd: i32, buf: *mut c_void, n: usize) -> isize;
    }
    pub const TIOCGWINSZ: u64 = 0x5413;

    // baca satu byte langsung dari fd; -1 = error, 0 = timeout (VTIME)
    // baca satu byte -> mengembalikan jumlah byte (1/0/-1) dan isi byte via `out`
    pub fn read_byte(fd: i32, out: &mut [u8; 1]) -> isize {
        let mut b = [0u8; 1];
        let r = unsafe { read(fd, b.as_mut_ptr() as *mut c_void, 1) };
        if r == 1 {
            out[0] = b[0];
        }
        r
    }

    pub fn get(fd: i32) -> Option<(usize, usize)> {
        let mut ws = WinSize {
            row: 0,
            col: 0,
            xpixel: 0,
            ypixel: 0,
        };
        let rc = unsafe { ioctl(fd, TIOCGWINSZ, &mut ws as *mut WinSize) };
        if rc == 0 && ws.row > 0 && ws.col > 0 {
            Some((ws.row as usize, ws.col as usize))
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn term_size() -> (usize, usize) {
    use std::os::unix::io::AsRawFd;
    if let Some(v) = winsz::get(std::io::stdout().as_raw_fd()) {
        return v;
    }
    if let Some(c) = env::var("COLUMNS").ok().and_then(|v| v.parse::<usize>().ok()) {
        let r = env::var("LINES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(24);
        if c > 0 {
            return (r, c);
        }
    }
    let out = Command::new("stty").arg("size").output();
    if let Ok(o) = out {
        let t = String::from_utf8_lossy(&o.stdout);
        let mut it = t.split_whitespace();
        let rows: usize = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        let cols: usize = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        if rows > 0 && cols > 0 {
            return (rows, cols);
        }
    }
    (24, 80)
}

#[cfg(windows)]
fn term_size() -> (usize, usize) {
    (24, 80)
}

fn mouse_on() {
    print!("\u{1b}[?1002h\u{1b}[?1006h");
    let _ = std::io::stdout().flush();
}
fn mouse_off() {
    print!("\u{1b}[?1002l\u{1b}[?1006l");
    let _ = std::io::stdout().flush();
}
fn screen_alt_on() {
    print!("\u{1b}[?1049h\u{1b}[?25l");
    let _ = std::io::stdout().flush();
}
fn screen_alt_off() {
    print!("\u{1b}[?25h\u{1b}[?1049l");
    let _ = std::io::stdout().flush();
}

#[cfg(not(windows))]
mod rawterm {
    extern "C" {
        fn tcgetattr(fd: i32, t: *mut [u8; 128]) -> i32;
        fn tcsetattr(fd: i32, act: i32, t: *const [u8; 128]) -> i32;
    }

    const TCSANOW: i32 = 0;
    // Android/bionic: tcflag_t = unsigned int (4 byte), jadi susunannya
    // c_iflag(4) c_oflag(4) c_cflag(4) c_lflag(4) c_line(1) c_cc[32] speed(4+4).
    const LFLAG_OFF: usize = 12;
    const CC_OFF: usize = 17;
    const ECHO: u32 = 0x0008;
    const ICANON: u32 = 0x0002;
    const ISIG: u32 = 0x0001;
    const IEXTEN: u32 = 0x8000;
    const VMIN: usize = 6;
    const VTIME: usize = 17;

    fn u32_at(b: &[u8; 128], off: usize) -> u32 {
        u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
    }
    fn put_u32_at(b: &mut [u8; 128], off: usize, v: u32) {
        b[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    pub fn fd() -> Option<i32> {
        use std::os::unix::io::AsRawFd;
        Some(std::io::stdin().as_raw_fd())
    }

    pub fn get() -> Option<[u8; 128]> {
        let fd = fd()?;
        let mut buf = [0u8; 128];
        if unsafe { tcgetattr(fd, &mut buf) } == 0 {
            Some(buf)
        } else {
            None
        }
    }

    pub fn set_raw() {
        if let Some(fd) = fd() {
            let mut buf = [0u8; 128];
            if unsafe { tcgetattr(fd, &mut buf) } != 0 {
                return;
            }
            let lf = u32_at(&buf, LFLAG_OFF);
            put_u32_at(&mut buf, LFLAG_OFF, lf & !(ECHO | ICANON | ISIG | IEXTEN));
            buf[CC_OFF + VMIN] = 1; // baca 1 byte langsung
            buf[CC_OFF + VTIME] = 0; // tanpa timeout
            unsafe {
                tcsetattr(fd, TCSANOW, &buf);
            }
        }
    }

    // Mode poll: VMIN=0/VTIME=0 -> read langsung balas (0 = belum ada data).
    // Penyatuan refresh dilakukan dengan tidur di loop (lihat cmd_tui).
    pub fn set_vtime() {
        if let Some(fd) = fd() {
            let mut buf = [0u8; 128];
            if unsafe { tcgetattr(fd, &mut buf) } != 0 {
                return;
            }
            buf[CC_OFF + VMIN] = 0;
            buf[CC_OFF + VTIME] = 0;
            unsafe {
                tcsetattr(fd, TCSANOW, &buf);
            }
        }
    }

    pub fn restore(saved: &[u8; 128]) {
        if let Some(fd) = fd() {
            unsafe {
                tcsetattr(fd, TCSANOW, saved);
            }
        }
    }
}

#[cfg(not(windows))]
fn setup_raw() -> Option<[u8; 128]> {
    let saved = rawterm::get();
    if saved.is_some() {
        rawterm::set_raw();
    }
    saved
}

#[cfg(not(windows))]
fn set_raw() {
    rawterm::set_raw();
}

#[cfg(not(windows))]
fn restore_raw(state: &Option<[u8; 128]>) {
    if let Some(v) = state {
        rawterm::restore(v);
    }
}

#[cfg(windows)]
fn setup_raw() -> Option<String> {
    None
}

#[cfg(windows)]
fn set_raw() {}

#[cfg(windows)]
fn restore_raw(_state: &Option<String>) {}

fn read_key(raw: &Option<[u8; 128]>) -> Option<String> {
    if raw.is_some() {
        use std::os::unix::io::AsRawFd;
        let fd = std::io::stdin().as_raw_fd();
        let mut bb = [0u8; 1];
        let r = winsz::read_byte(fd, &mut bb);
        if r <= 0 {
            return Some("tick".to_string()); // tidak ada data: segarkan layar
        }
        let c = bb[0];
        match c {
            b'\r' | b'\n' => return Some("enter".to_string()),
            b'\t' => return Some("tab".to_string()),
            b' ' => return Some("space".to_string()),
            0x7f | 0x08 => return Some("backspace".to_string()),
            0x03 => return Some("ctrl-c".to_string()),
            b'q' | b'Q' => return Some("q".to_string()),
            b'w' | b'W' => return Some("w".to_string()),
            b's' | b'S' => return Some("s".to_string()),
            b'r' | b'R' => return Some("r".to_string()),
            b'h' | b'H' => return Some("h".to_string()),
            b'?' => return Some("?".to_string()),
            b'k' | b'K' => return Some("up".to_string()),
            b'j' | b'J' => return Some("down".to_string()),
            b'0'..=b'9' => return Some(format!("d{}", c as char)),
            b'a'..=b'z' | b'A'..=b'Z' => {
                return Some((c as char).to_string().to_lowercase())
            }
            0x1b => {
                // ESC [ ... ; VTIME singkat agar ESC tunggal tidak blokir selamanya
                use std::os::unix::io::AsRawFd;
                let fd = std::io::stdin().as_raw_fd();
                // Non-blocking sementara: deteksi apakah ada byte berikutnya
                rawterm::set_vtime();
                let mut b1 = [0u8; 1];
                if winsz::read_byte(fd, &mut b1) <= 0 {
                    rawterm::set_raw();
                    return Some("esc".to_string()); // ESC ditekan sendiri
                }
                // Ada data berikutnya: kembali ke blocking untuk sisa sequence
                rawterm::set_raw();
                if b1[0] != b'[' && b1[0] != b'O' {
                    return Some("esc".to_string());
                }
                let mut b2 = [0u8; 1];
                if winsz::read_byte(fd, &mut b2) <= 0 {
                    return Some("tick".to_string());
                }
                if b2[0] == b'<' {
                    // mouse SGR: [<tombol;x;y(M klik / m lepas; 64/65 = roda scroll)
                    let mut num = String::new();
                    let mut xbuf = String::new();
                    let mut ybuf = String::new();
                    let mut stage = 0u8;
                    loop {
                        let mut b3 = [0u8; 1];
                        if winsz::read_byte(fd, &mut b3) <= 0 {
                            return Some("tick".to_string());
                        }
                        match b3[0] {
                            b'M' | b'm' => break,
                            b';' => stage += 1,
                            d if d.is_ascii_digit() => match stage {
                                0 => num.push(d as char),
                                1 => xbuf.push(d as char),
                                _ => ybuf.push(d as char),
                            },
                            _ => break,
                        }
                    }
                    let y = ybuf;
                    let btn: u32 = num.parse().unwrap_or(0);
                    let yv: usize = y.parse().unwrap_or(1);
                    if btn == 64 {
                        return Some("wheelup".to_string());
                    }
                    if btn == 65 {
                        return Some("wheeldown".to_string());
                    }
                    if btn == 0 || (btn & 0x40 != 0 && btn & 0x03 == 0) {
                        return Some(format!("click:{}", yv));
                    }
                    return Some(String::new());
                }
                // urutan biasa: [A/B, OA/OB, H/F, 1~/5~
                let mut seq: Vec<u8> = vec![b1[0], b2[0]];
                if (b2[0] >= b'0' && b2[0] <= b'9') || b2[0] == b'~' {
                    let mut b3 = [0u8; 1];
                    if winsz::read_byte(fd, &mut b3) > 0 {
                        seq.push(b3[0]);
                    }
                }
                let t = String::from_utf8_lossy(&seq).to_string();
                return Some(match t.as_str() {
                    "[A" | "OA" => "up".to_string(),
                    "[B" | "OB" => "down".to_string(),
                    "[C" | "OC" => "right".to_string(),
                    "[D" | "OD" => "left".to_string(),
                    "[H" | "OH" | "[1~" => "home".to_string(),
                    "[F" | "OF" | "[4~" => "end".to_string(),
                    "[5~" => "pgup".to_string(),
                    "[6~" => "pgdn".to_string(),
                    _ => "esc".to_string(),
                });
            }
            _ => return Some(String::new()),
        }
    }


    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(0) => None,
        Ok(_) => Some(line.trim().to_lowercase()),
        Err(_) => None,
    }
}

// Kotak tepi tipis (buatan sendiri) dengan warna,
fn box2(title: &str, lines: &[String], width: usize) -> String {
    let inner = width.saturating_sub(2);
    let title_line = format!(" {} ", title);
    let fill = inner.saturating_sub(visual_len(&title_line));
    let mut out = String::new();
    out.push_str(&format!(
        "{}{}{}{}",
        cyan("┌"),
        title_line,
        "─".repeat(fill),
        cyan("┐")
    ));
    out.push('\n');
    for line in lines {
        let safe = truncate_visual(line, inner.saturating_sub(2));
        let pad = inner.saturating_sub(visual_len(&safe).saturating_add(2));
        out.push_str(&format!(
            "{} {}{} {}",
            cyan("│"),
            safe,
            " ".repeat(pad),
            cyan("│")
        ));
        out.push('\n');
    }
    out.push_str(&format!("{}{}{}", cyan("└"), "─".repeat(inner), cyan("┘")));
    out
}

// kotak dengan tinggi log yang bisa dibatasi
fn box2_h(title: &str, lines: &[String], width: usize, max_rows: usize) -> String {
    if max_rows < 2 {
        return String::new();
    }
    let keep = max_rows.saturating_sub(2).min(lines.len());
    let used: Vec<String> = lines.iter().take(keep).cloned().collect();
    let mut out = box2(title, &used, width);
    if keep < lines.len() {
        let hidden = lines.len() - keep;
        let mut extra = format!("{} {} lainnya", dim("…"), hidden);
        // tambahkan penanda di baris terakhir dalam kotak
        let rows: Vec<&str> = out.lines().collect();
        if rows.len() >= 2 {
            let inner = width.saturating_sub(4);
            extra = truncate_visual(&extra, inner);
            let pad = width.saturating_sub(visual_len(&extra).saturating_add(2));
            out = format!(
                "{}\n{} {}{} {}",
                rows[0],
                cyan("│"),
                extra,
                " ".repeat(pad),
                cyan("│")
            );
        }
        if hidden > 1 {
            out.push('\n');
            let inner = width.saturating_sub(4);
            let _pad = width.saturating_sub(2 + inner);
            out.push_str(&format!(
                "{} {}{} {}",
                cyan("│"),
                " ".repeat(inner),
                pad_visual("", 0),
                cyan("│")
            ));
        }
    }
    out
}

fn render(state: &Arc<Mutex<TuiState>>, selected: usize) {
    let (
        dir,
        core,
        status,
        pid,
        _rss,
        message,
        web_running,
        web_url,
        net_lan,
        net_public,
        port,
        logs,
        log_scroll,
        _players,
        started_at,
        _follow,
        help_open,
    ) = {
        let st = lock(state);
        let logs = st.logs.lock().unwrap_or_else(|e| e.into_inner()).clone();
        (
            st.dir.clone(),
            st.core.clone(),
            st.status.clone(),
            st.pid.clone(),
            st.rss.clone(),
            st.message.clone(),
            st.web.is_some(),
            st.web_url.clone(),
            st.net_lan.clone(),
            st.net_public.clone(),
            st.server_port.clone(),
            logs,
            st.log_scroll,
            st.players.clone(),
            st.started_at,
            st.follow,
            st.help,
        )
    };

    let players: Vec<String> = {
        let st = lock(state);
        st.players.clone()
    };
    let (rows, cols) = term_size();
    let rows = rows.max(12);
    let cols = cols.max(40);
    let wide = cols >= 100;
    let w_left = if wide { 44 } else { cols.saturating_sub(2) };
    let w_right = cols.saturating_sub(w_left + 4);
    let worlds = world_dirs(&PathBuf::from(&dir)).unwrap_or_default();

    // ---------- kepala & bilah tombol (lebar penuh) ----------
    let online = if status.contains("RUNNING") {
        cyan(&format!("{} online", players.len()))
    } else {
        dim("0 online")
    };
    let title = format!(
        " {}  {} {} {} {}",
        magenta("brserver"),
        dim("v0.2 · 2225/2259 · MC 1.26.60-71.1"),
        online,
        dim("uptime"),
        uptime_str(started_at)
    );
    let head = format!(
        "\u{1b}[44;37m{:<width$}\u{1b}[0m",
        truncate_visual(&title, cols.saturating_sub(2)),
        width = cols
    );
    let keys = format!(
        " {} {} {} {} {} {}",
        dim("1-9"),
        dim("0/10"),
        dim("a/11"),
        dim("b/12"),
        dim("↑↓ jk"),
        dim("q keluar · klik/scroll juga jalan")
    );
    let keys_bar = format!(
        "\u{1b}[44;37m{:<width$}\u{1b}[0m",
        truncate_visual(&keys, cols.saturating_sub(2)),
        width = cols
    );

    // ---------- blok isi ----------
    let mut menu_lines: Vec<String> = vec![];
    for (i, (key, label)) in MENU.iter().enumerate() {
        let row = format!(" {}  {} ", key, label);
        if i == selected {
            menu_lines.push(format!(
                "\u{1b}[7m{}\u{1b}[0m",
                pad_visual(&row, w_left.saturating_sub(6))
            ));
        } else {
            menu_lines.push(row);
        }
    }
    let pid_disp = if pid.is_empty() {
        dim("-")
    } else {
        blue(&pid)
    };
    let web_disp = if web_running {
        format!("{} {}", green("aktif"), green(&web_url))
    } else {
        dim("tekan 2 / w untuk mulai")
    };
    let status_lines = vec![
        kv("Status", if status.contains("RUNNING") { green(&status) } else { red_if(&status) }),
        kv("PID", pid_disp),
        kv("Core", cyan(&core)),
        kv("TCP", blue(&port)),
        kv("UDP", blue("19140")),
        kv("Dir", dim(&short_dir(&dir))),
        kv("Web UI", web_disp),
    ];
    let world_names: Vec<String> = if worlds.is_empty() {
        vec![dim("belum ada world — tekan 3 untuk membuat")]
    } else {
        worlds
            .iter()
            .map(|w| {
                let folder = w
                    .file_name()
                    .map(|v| v.to_string_lossy().to_string())
                    .unwrap_or_else(|| w.display().to_string());
                let stt = world_state(w);
                let badge = if stt == "hardcore" {
                    green("[hardcore]")
                } else if stt == "empty" {
                    dim("[empty]")
                } else {
                    dim("[normal]")
                };
                format!("{} {}", badge, dim(&folder))
            })
            .collect()
    };

    let mut log_view: Vec<String> = logs.clone();
    log_view.reverse();
    let max_start = log_view.len().saturating_sub(6);
    let start = log_scroll.min(max_start);
    let mut log_lines: Vec<String> = log_view
        .iter()
        .skip(start)
        .take(8)
        .map(|l| dim(l))
        .collect();
    if log_lines.is_empty() {
        log_lines.push(dim("belum ada log — tekan 1 untuk menjalankan server"));
    }
    if start > 0 {
        log_lines.push(format!("{} {} baris di atas", dim("↑"), start));
    }
    let msg_lines = vec![truncate_visual(&message, cols.saturating_sub(8))];

    // tinggi tiap kotak (isi + 2 tepi)
    let h_menu = MENU.len() + 2;
    let h_status = status_lines.len() + 2;
    let h_world = world_names.len().min(6) + 2;
    let h_log = log_lines.len() + 2;
    let h_msg = 1 + 2;
    let budget = rows.saturating_sub(2); // kepala + bilah tombol

    let mut screen = String::new();
    screen.push_str("\u{1b}[2J\u{1b}[H");
    screen.push_str(&head);
    screen.push('\n');

    if wide {
        // -------- dua kolom dengan batas tinggi --------
        let player_lines: Vec<String> = if players.is_empty() {
            vec![dim("tidak ada pemain")]
        } else {
            players
                .iter()
                .map(|p| format!("{} {}", green("•"), p))
                .collect()
        };
        let right = vec![
            net_box_for(w_right, &net_lan, &net_public),
            box2("PEMAIN", &player_lines, w_right),
            box2("WORLDS", &world_names, w_right),
            ddns_box_for(&dir, w_right),
        ];
        let right_txt = right.join("\n");
        let right_rows: Vec<&str> = right_txt.split('\n').collect();
        let left_txt = format!(
            "{}\n{}\n",
            box2("MENU", &menu_lines, w_left),
            box2("SERVER", &status_lines, w_left)
        );
        let left_rows: Vec<&str> = left_txt.split('\n').collect();
        let two_col = left_rows.len().max(right_rows.len());
        let mut rest = budget.saturating_sub(two_col);
        let show_log = rest >= 4;
        if show_log {
            rest -= h_log;
        }
        let show_msg = rest >= 3;
        let mut i = 0usize;
        while i < two_col {
            let l = left_rows.get(i).copied().unwrap_or("");
            let r = right_rows.get(i).copied().unwrap_or("");
            screen.push_str(&format!("{} {}\n", pad_visual(l, w_left), r));
            i += 1;
        }
        if show_log {
            screen.push_str(&box2("LOG", &log_lines, w_left));
            screen.push('\n');
        }
        if show_msg {
            screen.push_str(&box2("PESAN", &msg_lines, w_left));
            screen.push('\n');
        }
    } else {
        // -------- satu kolom, prioritas bertingkat --------
        let mut used = 0usize;
        screen.push_str(&box2("MENU", &menu_lines, w_left));
        screen.push('\n');
        used += h_menu;
        if used + h_status <= budget {
            screen.push_str(&box2("SERVER", &status_lines, w_left));
            screen.push('\n');
            used += h_status;
        }
        if used + h_world <= budget {
            screen.push_str(&box2("WORLDS", &world_names, w_left));
            screen.push('\n');
            used += h_world;
        }
        let h_players = players.len().max(1) + 2;
        if used + h_players <= budget {
            let pl: Vec<String> = if players.is_empty() {
                vec![dim("tidak ada pemain")]
            } else {
                players.iter().map(|p| format!("{} {}", green("•"), p)).collect()
            };
            screen.push_str(&box2("PEMAIN", &pl, w_left));
            screen.push('\n');
            used += h_players;
        }
        if used + h_msg <= budget {
            screen.push_str(&box2("PESAN", &msg_lines, w_left));
            screen.push('\n');
            used += h_msg;
        }
        let left = budget.saturating_sub(used);
        if left >= 3 {
            let max_rows = (left - 2).min(log_lines.len());
            let keep: Vec<String> = log_lines.iter().take(max_rows).cloned().collect();
            screen.push_str(&box2("LOG", &keep, w_left));
            screen.push('\n');
        }
    }

    screen.push_str(&keys_bar);
    if help_open {
        screen.push_str(&help_overlay(cols, w_left));
    } else if {
        let st = lock(state);
        st.world_menu
    } {
        screen.push_str(&render_world_overlay(&dir, {
            let st = lock(state);
            st.world_sel
        }, cols, w_left));
    }
    println!("{}", screen);
    let _ = std::io::stdout().flush();
}

// kotak jaringan & DDNS (dipakai kolom kanan)
fn net_box_for(width: usize, lan: &str, public: &str) -> String {
    let pub_disp = if public.is_empty() {
        dim("menguji…")
    } else {
        yellow(public)
    };
    box2(
        "NETWORK",
        &[
            kv("LAN", lan.to_string()),
            kv("Public", pub_disp.clone()),
            dim("Publik hanya bila bukan CGNAT + port dibuka."),
        ],
        width,
    )
}

// Overlay bantuan: ditumpang di tengah layar, ditutup dengan ? atau Esc
// Overlay daftar world yang bisa "dibuka" (dipilih lalu di tindak)
fn render_world_overlay(dir: &str, selected: usize, cols: usize, width: usize) -> String {
    let worlds = world_dirs(&PathBuf::from(dir)).unwrap_or_default();
    let w = cols.min(width + 30).max(60);
    let mut lines: Vec<String> = vec![];
    if worlds.is_empty() {
        lines.push(dim("Belum ada world. Tekan 3 untuk membuat."));
    } else {
        for (i, path) in worlds.iter().enumerate() {
            let folder = path
                .file_name()
                .map(|v| v.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            let mark = if i == selected { "▶" } else { " " };
            lines.push(format!(
                "{} {} {}  {}",
                green(mark),
                dim(&format!("{}.", i + 1)),
                cyan(&folder),
                dim(&world_state(path))
            ));
            lines.push(format!("    {}", dim(&world_info_line(path))));
        }
    }
    lines.push(String::new());
    lines.push(dim("↑↓ pilih · 1 harden · 2 export · 3 backup · s aktifkan · q/esc tutup"));
    let top = format!(
        "\u{1b}[7m{}\u{1b}[0m",
        pad_visual(&format!(" {} ", bold("DAFTAR WORLD")), w)
    );
    let mut out = String::new();
    out.push('\n');
    let indent = " ".repeat((cols.saturating_sub(w)) / 2);
    out.push_str(&format!("{}{}", indent, top));
    out.push('\n');
    for l in lines {
        out.push_str(&format!(
            "{}{}\n",
            indent,
            pad_visual(&truncate_visual(&l, w.saturating_sub(2)), w)
        ));
    }
    out.push('\n');
    out.push_str(&format!(
        "{}{}",
        indent,
        dim(&format!("Versi didukung: {}", supported_versions()))
    ));
    out
}

fn help_overlay(cols: usize, width: usize) -> String {
    let w = cols.min(width + 20).max(50);
    let lines = vec![
        format!("{}  {}", bold("1-9"), dim("pilih menu 1-9")),
        format!("{}  {}", bold("0  "), dim("menu 10 (health + IP)")),
        format!("{}  {}", bold("a/b"), dim("menu 11 / 12 (console / DDNS)")),
        format!("{}  {}", bold("↑↓ jk Tab"), dim("pindah pilihan · Home/End")),
        format!("{}  {}", bold("Enter"), dim("jalankan pilihan")),
        format!("{}  {}", bold("f  "), dim("ikuti log otomatis (nyala sekarang)")),
        format!("{}  {}", bold("PgUp/Dn"), dim("gulung log (juga roda mouse)")),
        format!("{}  {}", bold("w/s/r"), dim("web UI / server / restart")),
        format!("{}  {}", bold("klik"), dim("tap baris menu untuk menjalankan")),
        format!("{}  {}", bold("q  "), dim("keluar")),
        format!("{}  {}", bold("?  "), dim("tutup bantuan ini")),
    ];
    let mut inner: Vec<String> = vec![];
    for l in lines {
        inner.push(format!("{} ", truncate_visual(&l, w.saturating_sub(6))));
    }
    let top = format!(
        "\u{1b}[7m{}\u{1b}[0m",
        pad_visual(&format!(" {} ", bold("BANTUAN")), w)
    );
    let mut out = String::new();
    out.push('\n');
    let indent = " ".repeat((cols.saturating_sub(w)) / 2);
    out.push_str(&format!("{}{}", indent, top));
    out.push('\n');
    for l in inner {
        out.push_str(&format!(
            "\u{1b}[7m{} {}\u{1b}[0m",
            pad_visual(&l, w.saturating_sub(2)),
            ""
        ));
        out.push('\n');
    }
    out.push_str(&format!("{}{}", indent, "\u{1b}[7m".to_string()));
    out.push_str(&pad_visual(" tekan ? / Esc ", w));
    out.push_str("\u{1b}[0m\n");
    out
}

fn bold(s: &str) -> String {
    format!("\u{1b}[1m{}\u{1b}[0m", s)
}

fn ddns_box_for(dir: &str, width: usize) -> String {
    let c = ddns_load(dir);
    box2(
        "DDNS",
        &[
            kv("Layanan", cyan(&c.kind)),
            kv("Aktif", if c.enabled { green("ya") } else { dim("tidak") }),
            kv("Nama", cyan(&ddns_name(&c))),
            kv("Status", dim(&ddns_status(dir))),
        ],
        width,
    )
}

// nama DDNS yang ditampilkan di TUI
fn ddns_name(c: &DdnsCfg) -> String {
    match c.kind.as_str() {
        "duckdns" => format!("{}.duckdns.org", c.domain),
        "noip" => c.host.clone(),
        _ => "(url khusus)".to_string(),
    }
}

fn short_dir(d: &str) -> String {
    if d.len() > 30 {
        format!("…{}", &d[d.len().saturating_sub(29)..])
    } else {
        d.to_string()
    }
}

fn red_if(s: &str) -> String {
    if s.contains("ERROR") {
        format!("\u{1b}[31m{}\u{1b}[0m", s)
    } else {
        dim(s)
    }
}

// Menu DDNS di TUI: pilih layanan, isi data, simpan, lalu boleh uji sekarang.
fn tui_ddns(dir: &str) {
    println!("--- DDNS (nama tetap, IP berubah) ---");
    println!("status: {}", ddns_status(dir));
    let mut c = ddns_load(dir);
    let kind = prompt("layanan [duckdns/noip/custom] (kosong=tidak ubah): ")
        .unwrap_or_default();
    if !kind.is_empty() {
        c.kind = kind.trim().to_string();
    }
    if c.kind == "duckdns" {
        if let Some(v) = prompt(&format!("domain (tanpa .duckdns.org) [{}]: ", c.domain)) {
            if !v.is_empty() {
                c.domain = v.trim().to_string();
            }
        }
        if let Some(v) = prompt("token DuckDNS: ") {
            if !v.is_empty() {
                c.token = v.trim().to_string();
            }
        }
    } else if c.kind == "noip" {
        if let Some(v) = prompt(&format!("hostname [{}]: ", c.host)) {
            if !v.is_empty() {
                c.host = v.trim().to_string();
            }
        }
        if let Some(v) = prompt(&format!("user/email [{}]: ", c.user)) {
            if !v.is_empty() {
                c.user = v.trim().to_string();
            }
        }
        if let Some(v) = prompt("password: ") {
            if !v.is_empty() {
                c.pass = v.trim().to_string();
            }
        }
    } else if let Some(v) = prompt(&format!("URL (pakai {{IP}}) [{}]: ", c.url)) {
        if !v.is_empty() {
            c.url = v.trim().to_string();
        }
    }
    if let Some(v) = prompt(&format!("interval detik (min 60) [{}]: ", c.interval)) {
        if let Ok(n) = v.trim().parse::<u64>() {
            c.interval = n.max(60);
        }
    }
    let on = prompt("aktifkan? [y/n] (kosong=tidak ubah): ")
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    if on == "y" || on == "ya" || on == "1" {
        c.enabled = true;
    } else if on == "n" || on == "tidak" || on == "0" {
        c.enabled = false;
    }
    match ddns_save(dir, &c) {
        Ok(()) => println!("tersimpan: {}", ddns_path(dir).display()),
        Err(e) => println!("gagal simpan: {}", e),
    }
    if c.enabled {
        let t = prompt("uji update sekarang? [y/n]: ")
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        if t == "y" || t == "ya" {
            println!("{}", ddns_update_once(dir));
            println!("status: {}", ddns_status(dir));
        }
    }
    println!("(tekan enter untuk kembali)");
    let _ = prompt("");
}

// Tombol saat overlay daftar world aktif. Kembali true = tutup overlay.
fn tui_world_key(key: &str, state: &Arc<Mutex<TuiState>>) -> bool {
    let (dir, sel, nworld) = {
        let st = lock(state);
        let d = st.dir.clone();
        let n = world_dirs(&PathBuf::from(&d)).unwrap_or_default().len();
        (d, st.world_sel, n)
    };
    match key {
        "q" | "esc" => return true,
        "up" | "k" => {
            let mut st = lock(state);
            st.world_sel = if sel == 0 { nworld.saturating_sub(1) } else { sel - 1 };
        }
        "down" | "j" => {
            let mut st = lock(state);
            st.world_sel = if nworld == 0 { 0 } else { (sel + 1) % nworld };
        }
        _ => {
            let worlds = world_dirs(&PathBuf::from(&dir)).unwrap_or_default();
            if let Some(w) = worlds.get(sel) {
                let folder = w
                    .file_name()
                    .map(|v| v.to_string_lossy().to_string())
                    .unwrap_or_default();
                let args = vec!["--dir".to_string(), dir.clone(), "--world".to_string(), folder.clone()];
                let msg = match key {
                    "1" | "enter" => {
                        let _ = cmd_harden(&args);
                        format!("{} di-hardcore", folder)
                    }
                    "2" => {
                        let _ = cmd_export(&args);
                        format!("{} diekspor", folder)
                    }
                    "3" => {
                        let _ = cmd_backup(&args);
                        format!("{} dibackup", folder)
                    }
                    "s" => match set_active_world(&dir, &folder) {
                        Ok(()) => format!("world aktif: {}", folder),
                        Err(e) => format!("gagal set world aktif: {}", e),
                    },
                    _ => String::new(),
                };
                if !msg.is_empty() {
                    let mut st = lock(state);
                    st.message = msg;
                }
            }
        }
    }
    false
}

// Konfigurasi server melalui TUI: edit server.properties
fn tui_server_config(state: &Arc<Mutex<TuiState>>) {
    let dir = {
        let st = lock(state);
        st.dir.clone()
    };
    let props_path = PathBuf::from(&dir).join("server.properties");
    let props = fs::read_to_string(&props_path).unwrap_or_default();

    let mut gamemode = prop_line(&props, "gamemode", "survival");
    let mut motd = prop_line(&props, "motd", "Server BRS");
    let mut max_players = prop_line(&props, "max-players", "10");
    let mut view_distance = prop_line(&props, "view-distance", "10");
    let mut level_name = prop_line(&props, "level-name", "world");
    let mut server_port = prop_line(&props, "server-port", "19132");

    loop {
        print!("\u{1b}[2J\u{1b}[H");
        println!("=== Server Config ({}) ===", dir);
        println!("1. gamemode      = {}", gamemode);
        println!("2. motd          = {}", motd);
        println!("3. max-players   = {}", max_players);
        println!("4. view-distance = {}", view_distance);
        println!("5. level-name    = {}", level_name);
        println!("6. server-port   = {}", server_port);
        println!("7. save & exit");
        println!("8. cancel");
        print!("Pilih [1-8]: ");
        let _ = std::io::stdout().flush();

        let choice = read_single_char();
        match choice.as_str() {
            "1" => {
                print!("gamemode (survival/creative/adventure/spectator): ");
                let _ = std::io::stdout().flush();
                gamemode = prompt_raw().unwrap_or_else(|_| gamemode.clone());
            }
            "2" => {
                print!("motd: ");
                let _ = std::io::stdout().flush();
                motd = prompt_raw().unwrap_or_else(|_| motd.clone());
            }
            "3" => {
                print!("max-players: ");
                let _ = std::io::stdout().flush();
                max_players = prompt_raw().unwrap_or_else(|_| max_players.clone());
            }
            "4" => {
                print!("view-distance: ");
                let _ = std::io::stdout().flush();
                view_distance = prompt_raw().unwrap_or_else(|_| view_distance.clone());
            }
            "5" => {
                print!("level-name: ");
                let _ = std::io::stdout().flush();
                level_name = prompt_raw().unwrap_or_else(|_| level_name.clone());
            }
            "6" => {
                print!("server-port: ");
                let _ = std::io::stdout().flush();
                server_port = prompt_raw().unwrap_or_else(|_| server_port.clone());
            }
            "7" => {
                let mut new_props = String::new();
                new_props.push_str(&format!("server-port={}\n", server_port));
                new_props.push_str(&format!("gamemode={}\n", gamemode));
                new_props.push_str(&format!("max-players={}\n", max_players));
                new_props.push_str(&format!("view-distance={}\n", view_distance));
                new_props.push_str(&format!("level-name={}\n", level_name));
                new_props.push_str(&format!("motd={}\n", motd));
                new_props.push_str("force-gamemode=false\n");
                new_props.push_str("online-mode=false\n");
                match write_file(&props_path, new_props.as_bytes()) {
                    Ok(()) => {
                        let mut st = lock(state);
                        st.message = "server.properties saved".to_string();
                    }
                    Err(e) => {
                        let mut st = lock(state);
                        st.message = format!("save failed: {}", e);
                    }
                }
                return;
            }
            "8" => return,
            _ => {}
        }
    }
}

// Baca satu karakter tanpa Enter (mode raw sudah aktif di TUI)
fn read_single_char() -> String {
    use std::os::unix::io::AsRawFd;
    let fd = std::io::stdin().as_raw_fd();
    let mut b = [0u8; 1];
    match winsz::read_byte(fd, &mut b) {
        r if r > 0 => (b[0] as char).to_string(),
        _ => String::new(),
    }
}

// Baca baris mentah (untuk input teks di mode raw)
fn prompt_raw() -> Result<String, String> {
    use std::os::unix::io::AsRawFd;
    let fd = std::io::stdin().as_raw_fd();
    let mut line = String::new();
    loop {
        let mut b = [0u8; 1];
        match winsz::read_byte(fd, &mut b) {
            r if r > 0 => {
                match b[0] {
                    b'\r' | b'\n' => {
                        println!();
                        return Ok(line);
                    }
                    0x7f | 0x08 => {
                        if line.pop().is_some() {
                            print!("\u{8} \u{8}");
                            let _ = std::io::stdout().flush();
                        }
                    }
                    c if (0x20..0x7f).contains(&c) => {
                        line.push(c as char);
                        print!("{}", c as char);
                        let _ = std::io::stdout().flush();
                    }
                    0x03 => return Err("cancelled".to_string()),
                    _ => {}
                }
            }
            _ => return Err("read error".to_string()),
        }
    }
}

fn activate_selected(state: &Arc<Mutex<TuiState>>, selected: usize) -> bool {
    match selected {
        0 => {
            let running = {
                let st = lock(state);
                st.proc.is_some()
            };
            if running {
                tui_stop_server(state);
            } else {
                tui_start_server(state);
            }
        }
        1 => {
            if st_web_running(state) {
                tui_stop_web(state);
            } else {
                tui_start_web(state);
            }
        }
        2 => tui_new_world(state),
        3 => {
            let dir = {
                let st = lock(state);
                st.dir.clone()
            };
            let world = prompt("World folder (blank=all): ")
                .unwrap_or_default();
            let mut args = vec!["--dir".to_string(), dir];
            if !world.is_empty() {
                args.push("--world".to_string());
                args.push(world);
            }
            let _ = cmd_harden(&args);
        }
        4 => {
            let mut st = lock(state);
            st.world_menu = true;
            st.world_sel = 0;
        }
        5 => {
            if let Some(v) = prompt("New server dir: ") {
                if !v.is_empty() {
                    let p = PathBuf::from(&v);
                    let core = auto_core(&p).unwrap_or_else(|| "brs".to_string());
                    let mut st = lock(state);
                    st.dir = v;
                    st.core = core;
                    st.message = "server dir changed".to_string();
                }
            }
        }
        6 => {
            let dir = {
                let st = lock(state);
                st.dir.clone()
            };
            let result = cmd_export(&["--dir".to_string(), dir]);
            let mut st = lock(state);
            st.message = match result {
                Ok(_) => "exported .mcworld to server dir".to_string(),
                Err(e) => format!("export failed: {}", e),
            };
        }
        7 => {
            let dir = {
                let st = lock(state);
                st.dir.clone()
            };
            let result = cmd_backup(&["--dir".to_string(), dir]);
            let mut st = lock(state);
            st.message = match result {
                Ok(_) => "backup written to backups/".to_string(),
                Err(e) => format!("backup failed: {}", e),
            };
        }
        8 => {
            let dir = {
                let st = lock(state);
                st.dir.clone()
            };
            let _ = cmd_players(&["--dir".to_string(), dir, "list".to_string()]);
            let mut st = lock(state);
            st.message = "players list printed to console".to_string();
        }
        9 => {
            let dir = {
                let st = lock(state);
                st.dir.clone()
            };
            let _ = cmd_doctor(&["--dir".to_string(), dir.clone()]);
            let _ = cmd_ip(&["--dir".to_string(), dir]);
            let mut st = lock(state);
            st.message = "health + IP printed to console".to_string();
        }
        10 => {
            let cmd = prompt("Console command: ").unwrap_or_default();
            if cmd.is_empty() {
                let mut st = lock(state);
                st.message = "empty command ignored".to_string();
                return false;
            }
            tui_send_console(&cmd, state);
        }
        11 => {
            let dir = {
                let st = lock(state);
                st.dir.clone()
            };
            tui_ddns(&dir);
        }
        12 => return true,
        _ => {}
    }
    false
}

pub fn cmd_tui(args: &[String]) -> Result<bool, String> {
    let initial = dir_arg(args, None);

    let dir_path = PathBuf::from(&initial);
    let core = auto_core(&dir_path).unwrap_or_else(|| "brs".to_string());

    let server_port = read_server_port(&PathBuf::from(&initial));

    let state = Arc::new(Mutex::new(TuiState {
        dir: initial,
        core,
        proc: None,
        status: "IDLE".to_string(),
        pid: String::new(),
        rss: String::new(),
        exit_code: String::new(),
        message: "TUI ready".to_string(),
        web: None,
        web_url: String::new(),
        net_lan: String::new(),
        net_public: String::new(),
        log_scroll: 0,
        players: vec![],
        players_at: 0,
        started_at: 0,
        follow: true,
        help: false,
        world_menu: false,
        world_sel: 0,
        web_message: String::new(),
        server_port,
        logs: Arc::new(Mutex::new(Vec::new())),
        pending_hardcore: None,
        stdin: None,
        auto_restart: true,
        restart_count: 0,
        user_stopped: false,
    }));

    // isi info jaringan: LAN langsung, publik (STUN) di thread terpisah
    {
        let mut st = lock(&state);
        st.net_lan = format!("{}  (UDP {})", lan_address(), 19140);
        st.net_public = "menguji…".to_string();
    }
    {
        let state_net = Arc::clone(&state);
        thread::spawn(move || {
            let pub_ip = match stun_reflexive(std::time::Duration::from_millis(1500)) {
                Some((ip, port)) => format!("{}:{}", ip, port),
                None => "tidak terdeteksi".to_string(),
            };
            let mut st = lock(&state_net);
            st.net_public = pub_ip;
        });
    }

    {
        let st = Arc::clone(&state);
        thread::spawn(move || tui_poll_players(st));
    }

    let raw = setup_raw();
    rawterm::set_vtime(); // mode poll; refresh diatur loop utama
    mouse_on();
    screen_alt_on();
    let mut selected = 0usize;
    let mut numbuf = String::new(); // buffer angka (menu 1..12)

    let pick = |state: &Arc<Mutex<TuiState>>, num: &str, raw: &Option<[u8; 128]>| -> bool {
        let n: usize = match num.parse() {
            Ok(v) => v,
            Err(_) => return false,
        };
        if n == 0 || n > MENU.len() {
            return false;
        }
        let idx = n - 1;
        let needs_line = idx == 2 || idx == 3 || idx == 5 || idx == 10 || idx == 11;
        if needs_line {
            restore_raw(raw);
        }
        let quit = activate_selected(state, idx);
        if needs_line {
            set_raw();
            rawterm::set_vtime();
        }
        quit
    };

    // posisi baris menu layar (untuk klik/tap)
    let menu_row_y = |idx: usize| -> usize { 3 + idx };

    loop {
        render(&state, selected);

        let key = match read_key(&raw) {
            Some(k) => k,
            None => break,
        };
        // Mode daftar world: tombol ditangani sendiri
        let in_world_menu = {
            let st = lock(&state);
            st.world_menu
        };
        if in_world_menu && key != "tick" {
            let quit_world = tui_world_key(&key, &state);
            if quit_world {
                let mut st = lock(&state);
                st.world_menu = false;
            }
            continue;
        }
        match key.as_str() {
            "tick" => {
                // tidak ada input: tidur singkat supaya CPU & baterai aman
                thread::sleep(Duration::from_millis(300));
            }
            "esc" => {
                let mut st = lock(&state);
                st.help = false;
            }
            "up" | "k" => {
                numbuf.clear();
                selected = if selected == 0 {
                    MENU.len() - 1
                } else {
                    selected - 1
                };
            }
            "down" | "j" => {
                numbuf.clear();
                selected = (selected + 1) % MENU.len();
            }
            "tab" => {
                numbuf.clear();
                selected = (selected + 1) % MENU.len();
            }
            "home" => {
                selected = 0;
            }
            "end" => {
                selected = MENU.len() - 1;
            }
            "pgup" | "wheelup" => {
                let mut st = lock(&state);
                st.log_scroll = st.log_scroll.saturating_add(2);
            }
            "pgdn" | "wheeldown" => {
                let mut st = lock(&state);
                st.log_scroll = st.log_scroll.saturating_sub(2);
            }
            "enter" | "space" => {
                if !numbuf.is_empty() {
                    let n = std::mem::take(&mut numbuf);
                    if pick(&state, &n, &raw) {
                        break;
                    }
                } else {
                    let needs_line = selected == 2 || selected == 3 || selected == 5
                        || selected == 10
                        || selected == 11;
                    if needs_line {
                        restore_raw(&raw);
                    }
                    let quit = activate_selected(&state, selected);
                    if needs_line {
                        set_raw();
                        rawterm::set_vtime();
                    }
                    if quit {
                        break;
                    }
                }
                {
                    let mut st = lock(&state);
                    st.log_scroll = 0;
                }
            }
            "q" | "ctrl-c" => break,
            "w" => {
                numbuf.clear();
                if pick(&state, "2", &raw) {
                    break;
                }
            }
            "s" => {
                numbuf.clear();
                if pick(&state, "1", &raw) {
                    break;
                }
            }
            "r" => {
                numbuf.clear();
                tui_restart_server(&state);
            }
            "b" => {
                numbuf.clear();
                if pick(&state, "12", &raw) {
                    break;
                }
            }
                "c" => {
                    numbuf.clear();
                    tui_server_config(&state);
                }
            "a" => {
                numbuf.clear();
                if pick(&state, "11", &raw) {
                    break;
                }
            }
            "o" => {
                numbuf.clear();
                let mut st = lock(&state);
                st.world_menu = true;
                st.world_sel = 0;
            }
            "?" => {
                numbuf.clear();
                let mut st = lock(&state);
                st.help = !st.help;
                drop(st);
                render(&state, selected);
            }
            "f" => {
                numbuf.clear();
                let mut st = lock(&state);
                st.follow = !st.follow;
                st.log_scroll = 0;
                st.message = if st.follow {
                    "ikuti log: aktif".to_string()
                } else {
                    "ikuti log: nonaktif".to_string()
                };
            }
            "h" => {
                numbuf.clear();
                if pick(&state, "10", &raw) {
                    break;
                }
            }
            k if k.starts_with("click:") => {
                // tap layar sentuh / klik mouse pada baris menu
                let y: usize = k[6..].parse().unwrap_or(0);
                let target = y.saturating_sub(menu_row_y(0));
                if target < MENU.len() {
                    selected = target;
                    render(&state, selected);
                    let needs_line = selected == 2 || selected == 3 || selected == 5
                        || selected == 10
                        || selected == 11;
                    if needs_line {
                        restore_raw(&raw);
                    }
                    let quit = activate_selected(&state, selected);
                    if needs_line {
                        set_raw();
                        rawterm::set_vtime();
                    }
                    let _ = std::io::stdout().flush();
                    if quit {
                        break;
                    }
                }
            }
            d if d.starts_with('d') && d.len() == 2 => {
                let cd = d.as_bytes()[1] - b'0';
                let mut target = String::new();
                if (1..=9).contains(&cd) {
                    target = cd.to_string();
                } else if cd == 0 {
                    target = "10".to_string();
                }
                if !target.is_empty() {
                    if pick(&state, &target, &raw) {
                        break;
                    }
                    let mut st = lock(&state);
                    st.log_scroll = 0;
                }
            }
            _ => {}
        }
    }

    mouse_off();
    screen_alt_off();
    restore_raw(&raw);
    tui_stop_web(&state);
    tui_stop_server(&state);
    Ok(true)
}

// ===================== ui (web) =====================
#[derive(Default)]
struct UiState {
    ddns_msg: String,
    world_view: String,
    sc_gamemode: String,
    sc_motd: String,
    sc_max_players: String,
    sc_view_distance: String,
    sc_level_name: String,
    sc_server_port: String,
    proc: Option<Child>,
    status: String,
    pid: String,
    rss: String,
    exit_code: String,
    message: String,
    dir: String,
    core: String,
    server_port: String,
    logs: Arc<Mutex<Vec<String>>>,
    pending_hardcore: Option<String>,
    stdin: Option<ChildStdin>,
    auto_restart: bool,
    restart_count: u32,
    user_stopped: bool,
    web_token: String,
}

fn ui_lock(state: &Arc<Mutex<UiState>>) -> MutexGuard<'_, UiState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

fn ui_push_log(logs: &Arc<Mutex<Vec<String>>>, line: String) {
    let mut v = logs.lock().unwrap_or_else(|e| e.into_inner());
    v.push(line);
    if v.len() > 500 {
        let overflow = v.len() - 500;
        v.drain(0..overflow);
    }
}

fn ui_spawn_log_reader<R: std::io::Read + Send + 'static>(
    logs: Arc<Mutex<Vec<String>>>,
    stream: R,
) {
    std::thread::spawn(move || {
        let reader = std::io::BufReader::new(stream);
        for line in reader.lines() {
            match line {
                Ok(v) => ui_push_log(&logs, v),
                Err(_) => break,
            }
        }
    });
}

fn ui_read_vmrss(pid: &str) -> Option<String> {
    let path = PathBuf::from("/proc").join(pid).join("status");
    let s = fs::read_to_string(path).ok()?;
    for line in s.lines() {
        if line.starts_with("VmRSS:") {
            return Some(line.trim().to_string());
        }
    }
    None
}

fn ui_monitor_server(state: &Arc<Mutex<UiState>>) {
    let logs = {
        let st = ui_lock(state);
        std::sync::Arc::clone(&st.logs)
    };

    loop {
        // 1. Poll the child without holding the state lock across slow work.
        let poll: Result<Option<i32>, String> = {
            let mut st = ui_lock(state);
            if st.proc.is_none() {
                return;
            }
            match st.proc.as_mut() {
                Some(child) => match child.try_wait() {
                    Ok(Some(status)) => {
                        st.status = "EXITED".to_string();
                        st.exit_code = status.code().unwrap_or(-1).to_string();
                        st.pid = String::new();
                        st.proc = None;
                        st.stdin = None;
                        Ok(Some(status.code().unwrap_or(-1)))
                    }
                    Ok(None) => Ok(None),
                    Err(e) => {
                        let msg = e.to_string();
                        st.status = "ERROR".to_string();
                        st.message = format!("wait failed: {}", msg);
                        st.proc = None;
                        st.stdin = None;
                        Err(msg)
                    }
                },
                None => Ok(None),
            }
        };

        let exit_code = match poll {
            Ok(Some(code)) => {
                // 2. Snapshot everything needed, then release the lock.
                let snap = {
                    let mut st = ui_lock(state);
                    (
                        st.auto_restart,
                        st.user_stopped,
                        st.restart_count,
                        st.dir.clone(),
                        st.core.clone(),
                        st.pending_hardcore.take(),
                    )
                };
                let (auto, user_stopped, count, dir, core, pending) = snap;

                // 3. Auto-harden a just-created hardcore world.
                if let Some(world) = pending {
                    let world_dir = std::path::PathBuf::from(&dir).join("worlds").join(&world);
                    let msg = match harden_level_dat(&world_dir) {
                        Ok(true) => format!("hardcore set: {}", world_dir.display()),
                        Ok(false) => format!("already hardcore: {}", world_dir.display()),
                        Err(e) => format!("harden failed: {}", e),
                    };
                    let mut st = ui_lock(state);
                    st.message = msg;
                }

                // 4. Auto-restart unless the user asked to stop.
                if auto && !user_stopped {
                    ui_push_log(
                        &logs,
                        format!("[brs] core exited (code {}), restarting (attempt {})", code, count + 1),
                    );
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    let resolved = resolve_core(&core);
                    match Command::new(&resolved)
                        .current_dir(&dir)
                        .stdin(std::process::Stdio::piped())
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::piped())
                        .spawn()
                    {
                        Ok(mut child) => {
                            let pid = child.id();
                            let stdin = child.stdin.take();
                            if let Some(out) = child.stdout.take() {
                                ui_spawn_log_reader(std::sync::Arc::clone(&logs), out);
                            }
                            if let Some(err) = child.stderr.take() {
                                ui_spawn_log_reader(std::sync::Arc::clone(&logs), err);
                            }
                            let mut st = ui_lock(state);
                            st.proc = Some(child);
                            st.stdin = stdin;
                            st.status = "RUNNING".to_string();
                            st.pid = pid.to_string();
                            st.rss = String::new();
                            st.exit_code = String::new();
                            st.restart_count = count + 1;
                            st.user_stopped = false;
                            st.message = format!("restarted core (pid {})", pid);
                            ui_push_log(&logs, format!("[brs] restarted core (pid {})", pid));
                            continue;
                        }
                        Err(e) => {
                            let msg = format!("restart failed: {}", e);
                            let mut st = ui_lock(state);
                            st.status = "ERROR".to_string();
                            st.message = msg.clone();
                            ui_push_log(&logs, format!("[brs] {}", msg));
                            return;
                        }
                    }
                }

                // No auto-restart: the user stopped it, or restart is disabled.
                code
            }
            Ok(None) => {
                std::thread::sleep(std::time::Duration::from_secs(1));
                continue;
            }
            Err(_) => return,
        };

        // 5. Refresh memory usage after the restart/stop decision.
        let pid = {
            let st = ui_lock(state);
            st.pid.clone()
        };
        if !pid.is_empty() {
            if let Some(rss) = ui_read_vmrss(&pid) {
                let mut st = ui_lock(state);
                st.rss = rss;
            }
        }
        let _ = exit_code;
    }
}

fn ui_run_server(state: &Arc<Mutex<UiState>>) -> Result<(), String> {
    {
        let mut st = ui_lock(state);
        if st.proc.is_some() {
            st.message = "server already running".to_string();
            return Ok(());
        }
        let dir = st.dir.clone();
        let core = st.core.clone();
        let core = resolve_core(&core);
        let logs = Arc::clone(&st.logs);
        {
            let mut v = logs.lock().unwrap_or_else(|e| e.into_inner());
            v.clear();
        }
        let mut cmd = build_core_command(&core, &dir);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        match cmd.spawn() {
            Ok(mut child) => {
                let pid = child.id();
                let stdin = child.stdin.take();
                if let Some(out) = child.stdout.take() {
                    ui_spawn_log_reader(Arc::clone(&logs), out);
                }
                if let Some(err) = child.stderr.take() {
                    ui_spawn_log_reader(Arc::clone(&logs), err);
                }
                st.proc = Some(child);
                st.stdin = stdin;
                st.status = "RUNNING".to_string();
                st.pid = pid.to_string();
                st.rss = ui_read_vmrss(&pid.to_string()).unwrap_or_default();
                st.exit_code = String::new();
                st.restart_count = 0;
                st.user_stopped = false;
                st.message = format!("started {} (pid {})", core, pid);
                ui_push_log(&logs, format!("[brs] started {} (pid {})", core, pid));
            }
            Err(e) => {
                st.status = "ERROR".to_string();
                st.message = format!("failed to start {}: {}", core, e);
                ui_push_log(&logs, format!("[brs] failed to start {}: {}", core, e));
            }
        }
    }
    let arc = Arc::clone(state);
    thread::spawn(move || ui_monitor_server(&arc));
    Ok(())
}

fn ui_stop_server(state: &Arc<Mutex<UiState>>) -> Result<(), String> {
    let mut st = ui_lock(state);
    if let Some(mut child) = st.proc.take() {
        let _ = child.kill();
        let _ = child.wait();
        st.status = "STOPPED".to_string();
        st.pid = String::new();
        st.message = "server stopped".to_string();
    } else {
        st.message = "server is not running".to_string();
    }
    Ok(())
}

// Versi Minecraft yang benar-benar didukung core kita (bukan sekadar angka
// di server.properties). Dipakai di TUI & Web UI.
pub fn supported_versions() -> &'static str {
    "Minecraft 1.26.60 – 1.26.71.1 (protocol 2225 / 2259)"
}

// Ringkasan isi level.dat untuk ditampilkan di panel world
pub fn world_info_line(w: &PathBuf) -> String {
    let lvl = w.join("level.dat");
    let text = match parse_level_dat(&lvl) {
        Ok((_, mut root)) => {
            let seed = find_field(&mut root, "RandomSeed").map(|f| f.long).unwrap_or(0);
            let hardcore = find_field(&mut root, "IsHardcore")
                .map(|f| f.kind == 1 && f.byte == 1)
                .unwrap_or(false);
            let gm = find_field(&mut root, "GameType").map(|f| f.int).unwrap_or(0);
            let mode = match gm {
                0 => "Survival",
                1 => "Creative",
                2 => "Adventure",
                6 => "Spectator",
                _ => "Default",
            };
            format!(
                "seed {} · {} · seed game {}",
                seed,
                if hardcore { "hardcore" } else { "normal" },
                mode
            )
        }
        Err(_) => "level.dat tidak bisa dibaca".to_string(),
    };
    if !lvl.is_file() {
        "level.dat belum ada".to_string()
    } else {
        text
    }
}

// Ganti level-name di server.properties (world aktif)
pub fn set_active_world(dir: &str, name: &str) -> Result<(), String> {
    let path = PathBuf::from(dir).join("server.properties");
    let old = fs::read_to_string(&path).unwrap_or_default();
    let mut done = false;
    let mut out = String::new();
    for line in old.lines() {
        if line.trim_start().starts_with("level-name=") {
            out.push_str(&format!("level-name={}\n", name));
            done = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !done {
        out.push_str(&format!("level-name={}\n", name));
    }
    write_file(&path, out.as_bytes())?;
    
    // Sinkronkan WORLD in-memory agar core yang berjalan juga terpengaruh
    if let Ok(mut w) = WORLD.get_or_init(|| std::sync::Mutex::new(WorldInfo {
        level_name: name.to_string(),
        seed: 0,
        gamemode: 0,
        motd: "Server brs".to_string(),
        version: "1.26.60".to_string(),
    })).lock() {
        w.level_name = name.to_string();
    }
    
    Ok(())
}

fn world_state(w: &PathBuf) -> String {
    let lvl = w.join("level.dat");
    if !lvl.is_file() {
        return "empty".to_string();
    }
    match parse_level_dat(&lvl) {
        Ok((_, mut root)) => match find_field(&mut root, "IsHardcore") {
            Some(f) => {
                if f.kind == 1 && f.byte == 1 {
                    "hardcore".to_string()
                } else {
                    "normal".to_string()
                }
            }
            None => "normal".to_string(),
        },
        Err(_) => "unread".to_string(),
    }
}

fn ui_send_console(command: &str, state: &Arc<Mutex<UiState>>) -> Result<(), String> {
    let mut st = ui_lock(state);
    if st.proc.is_none() {
        st.message = "server is not running".to_string();
        return Ok(());
    }
    if let Some(stdin) = st.stdin.as_mut() {
        match stdin.write_all(format!("{}\n", command).as_bytes()) {
            Ok(_) => {
                let _ = stdin.flush();
                st.message = format!("console command sent: {}", command);
            }
            Err(e) => {
                st.message = format!("console write failed: {}", e);
            }
        }
    } else {
        st.message = "stdin not connected to core".to_string();
    }
    Ok(())
}

fn ui_restart_server(state: &Arc<Mutex<UiState>>) -> Result<(), String> {
    let already = {
        let st = ui_lock(state);
        st.proc.is_some()
    };
    if !already {
        return ui_run_server(state);
    }
    {
        let mut st = ui_lock(state);
        st.user_stopped = true; // suppress auto-restart for this intentional stop
    }
    ui_stop_server(state)?;
    ui_run_server(state)
}

// Simpan pengaturan DDNS dari form Web UI.
fn ui_ddns_save(path: &str, state: &Arc<Mutex<UiState>>) -> Result<(String, String), String> {
    let dir = {
        let st = ui_lock(state);
        st.dir.clone()
    };
    let mut c = ddns_load(&dir);
    let g = |k: &str| query_value(path, k).unwrap_or_default();
    let kind = g("kind");
    if !kind.is_empty() {
        c.kind = kind;
    }
    c.domain = g("domain");
    c.token = g("token");
    c.host = g("host");
    c.user = g("user");
    c.pass = g("pass");
    c.url = g("url");
    if let Ok(n) = g("interval").parse::<u64>() {
        c.interval = n.max(60);
    }
    let en = g("enabled");
    c.enabled = en == "1" || en == "on" || en == "true";
    match ddns_save(&dir, &c) {
        Ok(()) => {
            let mut st = ui_lock(state);
            st.ddns_msg = format!(
                "DDNS disimpan ({}). {}",
                if c.enabled { "aktif" } else { "nonaktif" },
                ddns_status(&dir)
            );
        }
        Err(e) => {
            let mut st = ui_lock(state);
            st.ddns_msg = format!("gagal simpan DDNS: {}", e);
        }
    }
    Ok(("200 OK".to_string(), render_page(state)))
}

fn ui_harden_worlds(path: &str, state: &Arc<Mutex<UiState>>) -> Result<(), String> {
    let dir = {
        let st = ui_lock(state);
        st.dir.clone()
    };
    let root = PathBuf::from(&dir);

    if let Some(world) = query_value(path, "world") {
        validate_world_name(&world)?;
        let w = root.join("worlds").join(&world);
        if harden_level_dat(&w)? {
            let mut st = ui_lock(state);
            st.message = format!("hardcore set: {}", w.display());
        } else {
            let mut st = ui_lock(state);
            st.message = format!("already hardcore: {}", w.display());
        }
        return Ok(());
    }

    let worlds = world_dirs(&root)?;
    if worlds.is_empty() {
        let mut st = ui_lock(state);
        st.message = format!("no worlds found under {}", root.join("worlds").display());
        return Ok(());
    }

    let mut lines = Vec::new();
    for w in worlds {
        if harden_level_dat(&w)? {
            lines.push(format!("hardcore set: {}", w.display()));
        } else {
            lines.push(format!("already hardcore: {}", w.display()));
        }
    }

    let mut st = ui_lock(state);
    st.message = lines.join("\n");
    Ok(())
}
fn ui_prepare(state: &Arc<Mutex<UiState>>) -> Result<(), String> {
    let dir = {
        let st = ui_lock(state);
        st.dir.clone()
    };
    let args = vec![
        "--dir".to_string(),
        dir.clone(),
        "--force".to_string(),
    ];
    cmd_init(&args)?;
    let mut st = ui_lock(state);
    st.message = format!("server.properties prepared in {}", dir);
    Ok(())
}

fn manifest_name(pack_dir: &PathBuf) -> String {
    let p = pack_dir.join("manifest.json");
    if let Ok(s) = fs::read_to_string(&p) {
        if let Some(h) = s.find("\"header\"") {
            if let Some(n) = s[h..].find("\"name\"") {
                let rest = &s[h + n..];
                if let Some(colon) = rest.find(':') {
                    let after = &rest[colon + 1..];
                    if let Some(q1) = after.find('"') {
                        let start = q1 + 1;
                        if let Some(q2) = after[start..].find('"') {
                            return after[start..start + q2].to_string();
                        }
                    }
                }
            }
        }
    }
    pack_dir
        .file_name()
        .map(|v| v.to_string_lossy().to_string())
        .unwrap_or_else(|| pack_dir.display().to_string())
}

fn list_packs(root: &PathBuf, sub: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(root.join(sub)) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && p.join("manifest.json").is_file() {
                let name = p
                    .file_name()
                    .map(|v| v.to_string_lossy().to_string())
                    .unwrap_or_default();
                out.push((name, manifest_name(&p)));
            }
        }
    }
    out.sort();
    out
}

fn pack_rows(root: &PathBuf, sub: &str, action: &str, label: &str) -> String {
    let rows = list_packs(root, sub);
    if rows.is_empty() {
        return format!("<li>(empty {})</li>", html_escape(sub));
    }
    rows.iter()
        .map(|(folder, display)| {
            format!(
                "<tr><td><code>{}</code></td><td>{}</td><td><a class=\"btn\" href=\"{}?pack={}\">{}</a></td></tr>",
                html_escape(folder),
                html_escape(display),
                action,
                url_encode(folder),
                label
            )
        })
        .collect::<Vec<_>>()
        .join("")
}

fn move_pack_dir(state: &Arc<Mutex<UiState>>, src_sub: &str, dst_sub: &str, pack: &str) -> Result<(), String> {
    if pack.is_empty()
        || pack.contains('/')
        || pack.contains('\\')
        || pack == ".."
        || pack == "."
    {
        return Err("invalid pack name".to_string());
    }

    let root = {
        let st = ui_lock(state);
        PathBuf::from(st.dir.clone())
    };

    let src = root.join(src_sub).join(pack);
    if !src.is_dir() {
        return Err(format!("pack not found in {}: {}", src_sub, pack));
    }

    fs::create_dir_all(root.join(dst_sub))
        .map_err(|e| format!("{}: {}", root.join(dst_sub).display(), e))?;
    let dst = root.join(dst_sub).join(pack);
    if dst.exists() {
        return Err(format!("target already exists: {}", dst.display()));
    }

    fs::rename(&src, &dst)
        .map_err(|e| format!("rename failed {} -> {}: {}", src.display(), dst.display(), e))?;

    let mut st = ui_lock(state);
    st.message = format!("moved {} from {} to {}", pack, src_sub, dst_sub);
    Ok(())
}

fn ui_new_world(path: &str, state: &Arc<Mutex<UiState>>) -> Result<(), String> {
    let dir = {
        let st = ui_lock(state);
        st.dir.clone()
    };
    let name = query_value(path, "name").unwrap_or_else(|| "Bedrock level".to_string());
    let seed = query_value(path, "seed").unwrap_or_default();
    let mode = query_value(path, "gamemode").unwrap_or_else(|| "survival".to_string());
    let diff = query_value(path, "difficulty").unwrap_or_else(|| "hard".to_string());
    let hardcore = query_value(path, "hardcore")
        .map(|v| v == "1" || v == "true" || v == "yes" || v == "on")
        .unwrap_or(false);

    if name.is_empty() {
        return Err("world name is empty".to_string());
    }

    // For hardcore: force survival + hard difficulty.
    let mode = if hardcore { "survival".to_string() } else { mode };
    let diff = if hardcore { "hard".to_string() } else { diff };

    let mut args = vec![
        "--dir".to_string(),
        dir.clone(),
        "--name".to_string(),
        name.clone(),
        "--gamemode".to_string(),
        mode,
        "--difficulty".to_string(),
        diff,
        "--force".to_string(),
    ];
    if !seed.is_empty() {
        args.push("--seed".to_string());
        args.push(seed);
    }
    cmd_init(&args)?;

    if hardcore {
        // If the world already has level.dat, harden it now.
        let world_dir = std::path::PathBuf::from(&dir)
            .join("worlds")
            .join(&name);
        if world_dir.join("level.dat").exists() {
            match harden_level_dat(&world_dir) {
                Ok(true) => {
                    let mut st = ui_lock(state);
                    st.message = format!("hardcore set: {}", world_dir.display());
                }
                Ok(false) => {
                    let mut st = ui_lock(state);
                    st.message = format!("already hardcore: {}", world_dir.display());
                }
                Err(e) => {
                    return Err(e);
                }
            }
        } else {
            // World not yet generated: set pending_hardcore and start core once.
            let mut st = ui_lock(state);
            st.pending_hardcore = Some(name.clone());
            st.message = format!(
                "hardcore world prepared; starting core once to generate, then auto-harden: {}",
                name
            );
            drop(st);
            ui_run_server(state)?;
        }
    } else {
        let mut st = ui_lock(state);
        st.message = format!("world prepared: {}", name);
    }
    Ok(())
}

fn render_page(state: &Arc<Mutex<UiState>>) -> String {
    let (dir, status, pid, rss, exit_code, message, core, port, logs, ddns_msg, world_view) = {
        let st = ui_lock(state);
        let logs = st.logs.lock().unwrap_or_else(|e| e.into_inner()).clone();
        (
            st.dir.clone(),
            st.status.clone(),
            st.pid.clone(),
            st.rss.clone(),
            st.exit_code.clone(),
            st.message.clone(),
            st.core.clone(),
            st.server_port.clone(),
            logs,
            st.ddns_msg.clone(),
            st.world_view.clone(),
        )
    };

    // Read server.properties for config display
    let sc_props = fs::read_to_string(PathBuf::from(&dir).join("server.properties")).unwrap_or_default();
    let sc_gamemode = prop_line(&sc_props, "gamemode", "survival");
    let sc_motd = prop_line(&sc_props, "motd", "Server BRS");
    let sc_max_players = prop_line(&sc_props, "max-players", "10");
    let sc_view_distance = prop_line(&sc_props, "view-distance", "10");
    let sc_level_name = prop_line(&sc_props, "level-name", "world");
    let sc_server_port = prop_line(&sc_props, "server-port", "19132");

    let worlds = world_dirs(&PathBuf::from(&dir)).unwrap_or_default();
    let world_rows = worlds
        .iter()
        .map(|w| {
            let folder = w
                .file_name()
                .map(|v| v.to_string_lossy().to_string())
                .unwrap_or_else(|| w.display().to_string());
            let state = world_state(w);
            let badge = match state.as_str() {
                "hardcore" => html_badge("hardcore", "b-ok"),
                "unread" => html_badge("unread", "b-warn"),
                "empty" => html_badge("empty", "b-idle"),
                _ => html_badge("normal", "b-idle"),
            };
            format!(
                "<tr><td><a href=\"/action/world?world={}\"><code>{}</code></a></td><td>{}</td><td>{}</td><td><a class=\"btn ok\" href=\"/action/world?world={}\">Buka</a></td></tr>",
                url_encode(&folder),
                html_escape(&folder),
                badge,
                html_escape(&w.display().to_string()),
                url_encode(&folder)
            )
        })
        .collect::<Vec<_>>()
        .join("");

    let version_card = html_card(
        "Versi Minecraft didukung",
        &format!(
            "<p><b>{}</b></p><p class=\"hint\">Core {}: 1.26.60 (2225), 1.26.70 (2259). Klien versi lain perlu core/update lain.</p>",
            html_escape(supported_versions()),
            html_escape(&core)
        ),
    );

    let world_detail_card = if world_view.is_empty() {
        String::new()
    } else {
        let path = PathBuf::from(&dir).join("worlds").join(&world_view);
        if !path.exists() {
            String::new()
        } else {
            let _e = html_escape(&world_view);
            let u = url_encode(&world_view);
            let info = html_escape(&world_info_line(&path));
            let st = html_escape(&world_state(&path));
            html_card(
                &format!("World: {}", world_view),
                &format!(
                    "<p>{}</p><p><b>Status:</b> {} &nbsp; <b>Path:</b> <code>{}</code></p>\
                     <div class=\"actions\">\
                     <a class=\"btn ok\" href=\"/action/harden?world={}\">Harden</a>\
                     <a class=\"btn\" href=\"/action/export?world={}\">Export .mcworld</a>\
                     <a class=\"btn\" href=\"/action/backupworld?world={}\">Backup</a>\
                     <a class=\"btn ok\" href=\"/action/setactive?world={}\">Jadikan world aktif</a>\
                     <a class=\"btn ghost\" href=\"/\">Kembali</a></div>",
                    info,
                    st,
                    html_escape(&path.display().to_string()),
                    u,
                    u,
                    u,
                    u
                ),
            )
        }
    };

    let join_ip = lan_address();
    let join_local = format!("127.0.0.1:{}", port);
    let join_lan = format!("{}:{}", join_ip, port);

    let server_stats = format!(
        "{}{}{}{}{}{}{}{}",
        html_stat_raw("Status", &status_badge_html(&status)),
        html_stat("PID", if pid.is_empty() { "-".to_string() } else { pid.clone() }),
        html_stat("RSS", if rss.is_empty() { "-".to_string() } else { rss.trim_start_matches("VmRSS:").trim().to_string() }),
        html_stat("Exit code", if exit_code.is_empty() { "-".to_string() } else { exit_code.clone() }),
        html_stat("Server dir", dir.clone()),
        html_stat("Core", core.clone()),
        html_stat("Join (this device)", join_local.clone()),
        html_stat("Join (LAN)", join_lan.clone()),
    );

    let actions = format!(
        "{}{}{}{}{}{}{}{}{}{}{}{}{}",
        html_button("Masuk (login)", "/login", "blue"),
        html_button("Run server", "/action/run", ""),
        html_button("Restart server", "/action/restart", ""),
        html_button("Stop server", "/action/stop", "warn"),
        html_button("Send console", "/action/console", "ghost"),
        html_button("Harden worlds", "/action/harden", "ok"),
        html_button("Prepare config", "/action/prepare", ""),
        html_button("Create hardcore world", "/action/hardcore-world?name=Hardcore%20Auto&seed=&hardcore=1", "ok"),
        html_button("Backup world", "/action/backup", "ghost"),
        html_button("Export .mcworld", "/action/export", "ghost"),
        html_button("Health check", "/action/doctor", "ghost"),
        html_button("New world", "#world-form", "blue"),
        html_button("Refresh", "/", "ghost")
    );

    let message_card = html_card("Activity", &html_pre(&message));

    let world_card = html_card(
        "Worlds",
        &format!(
            "<table><thead><tr><th>Folder</th><th>State</th><th>Path</th><th>Action</th></tr></thead><tbody>{}</tbody></table>",
            world_rows
        ),
    );

    let create_form = format!(
        "<form action=\"/action/newworld\" method=\"get\" id=\"world-form\">\
<input name=\"name\" placeholder=\"World name\" value=\"Bedrock level\" required>\
<input name=\"seed\" placeholder=\"seed\">\
<select name=\"gamemode\"><option value=\"survival\">survival</option><option value=\"creative\">creative</option><option value=\"adventure\">adventure</option></select>\
<select name=\"difficulty\"><option value=\"peaceful\">peaceful</option><option value=\"easy\">easy</option><option value=\"normal\">normal</option><option value=\"hard\" selected>hard</option></select>\
<label style=\"margin-right:.5rem\"><input type=\"checkbox\" name=\"hardcore\" value=\"1\"> Make hardcore</label>\
<button class=\"btn ok\" type=\"submit\">Create/Prepare</button></form>",
    );

    let create_card = html_card("Create / Prepare World", &create_form);

    let console_form = format!(
        "<form action=\"/action/console\" method=\"get\">\n        <input name=\"cmd\" placeholder=\"e.g. stop / list / say hello\" required>
        <button class=\"btn\" type=\"submit\">Send to core stdin</button></form>"
    );
    let console_card = html_card("Console", &console_form);

    let pack_root = PathBuf::from(&dir);
    let actions_card = html_card("Actions", &actions);
    let server_card = html_card("Server", &server_stats);
    let log_text = if logs.is_empty() {
        "no server logs yet".to_string()
    } else {
        logs.join("\n")
    };
    let log_card = html_card("Server Logs", &html_pre(&log_text));

    let ddns = ddns_load(&dir);
    let ddns_card = html_card(
        "DDNS (nama tetap, IP berubah)",
        &format!(
            r#"<form method="get" action="/action/ddns" class="grid">
  <label>Layanan
    <select name="kind">
      <option value="duckdns" {d1}>DuckDNS</option>
      <option value="noip" {d2}>No-IP</option>
      <option value="custom" {d3}>URL sendiri</option>
    </select></label>
  <label>Domain DuckDNS <input name="domain" value="{dom}" placeholder="namamu"></label>
  <label>Token DuckDNS <input name="token" value="{tok}" placeholder="token"></label>
  <label>Host No-IP <input name="host" value="{host}" placeholder="namamu.ddns.net"></label>
  <label>User No-IP <input name="user" value="{user}"></label>
  <label>Password No-IP <input name="pass" type="password" value="{pass}"></label>
  <label>URL khusus <input name="url" value="{url}" placeholder="http://user:pass@host/nic/update?hostname=x&myip=%7BIP%7D"></label>
  <label>Interval (detik) <input name="interval" value="{iv}"></label>
  <label class="chk"><input type="checkbox" name="enabled" value="1" {on}> Aktifkan DDNS</label>
  <div class="actions"><button class="ok" type="submit">Simpan DDNS</button>
  <a class="btn" href="/action/ddnstest">Uji sekarang</a></div>
</form>
<p><b>Status:</b> {st}</p><p><b>Pesan:</b> {msg}</p>
<p class="hint">Update otomatis oleh server (baca ulang tiap 2 detik). DuckDNS memakai curl (HTTPS) yang tersedia di Termux. Tanpa DDNS: <code>brs c --ip <IP-publik></code>.</p>"#,
            d1 = if ddns.kind == "duckdns" { "selected" } else { "" },
            d2 = if ddns.kind == "noip" { "selected" } else { "" },
            d3 = if ddns.kind == "custom" { "selected" } else { "" },
            dom = html_escape(&ddns.domain),
            tok = html_escape(&ddns.token),
            host = html_escape(&ddns.host),
            user = html_escape(&ddns.user),
            pass = html_escape(&ddns.pass),
            url = html_escape(&ddns.url),
            iv = ddns.interval,
            on = if ddns.enabled { "checked" } else { "" },
            st = html_escape(&ddns_status(&dir)),
            msg = html_escape(&ddns_msg),
        ),
    );

    let sc_card = html_card(
        "Server Config",
        &format!(
            "<form method=\"get\" action=\"/action/server_config_save\" class=\"grid\">            <label>Gamemode <input name=\"gamemode\" value=\"{}\"></label>            <label>MOTD <input name=\"motd\" value=\"{}\"></label>            <label>Max Players <input name=\"max_players\" value=\"{}\"></label>            <label>View Distance <input name=\"view_distance\" value=\"{}\"></label>            <label>Level Name <input name=\"level_name\" value=\"{}\"></label>            <label>Server Port <input name=\"server_port\" value=\"{}\"></label>            <div class=\"actions\"><button class=\"btn ok\" type=\"submit\">Simpan</button>            <a class=\"btn\" href=\"/\">Kembali</a></div>            </form>",
            html_escape(&sc_gamemode),
            html_escape(&sc_motd),
            html_escape(&sc_max_players),
            html_escape(&sc_view_distance),
            html_escape(&sc_level_name),
            html_escape(&sc_server_port)
        ),
    );

    let body = format!(
        "<div class=\"grid\">{}{}{}</div>{}{}{}{}{}{}{}{}{}{}",
        server_card, version_card, actions_card, create_card, world_card, world_detail_card, console_card, sc_card, message_card, log_card, ddns_card, pack_card_html(&pack_root), ""
    );

    html_page("brserver UI", &body)
}

fn pack_card_html(root: &PathBuf) -> String {
    fn section(root: &PathBuf, sub: &str, title: &str, action: &str, label: &str) -> String {
        let rows = pack_rows(root, sub, action, label);
        let body = if rows.contains("<li>") {
            format!("<p>No pack in <code>{}</code>.</p>", html_escape(sub))
        } else {
            format!(
                "<table><thead><tr><th>Folder</th><th>Pack</th><th>Action</th></tr></thead><tbody>{}</tbody></table>",
                rows
            )
        };
        html_card(title, &body)
    }

    let behavior = section(root, "behavior_packs", "Behavior Packs", "/action/sysbp", "Set global");
    let resource = section(root, "resource_packs", "Resource Packs", "/action/useres", "Set global");
    let system_b = section(root, "system_behavior_packs", "System Behavior Packs", "/action/unsysbp", "Back to packs");
    let system_r = section(root, "system_resource_packs", "System Resource Packs", "/action/unsysres", "Back to packs");

    format!("{}{}{}{}", behavior, resource, system_b, system_r)
}

fn route(method: &str, path: &str, state: &Arc<Mutex<UiState>>) -> Result<(String, String), String> {
    if method != "GET" {
        return Ok((
            "405 Method Not Allowed".to_string(),
            "method not allowed".to_string(),
        ));
    }
    let clean = path.split('?').next().unwrap_or("/");
    match clean {
        "/" | "/index.html" => {
            let body = render_page(state);
            Ok(("200 OK".to_string(), body))
        }
        "/action/run" => {
            ui_run_server(state)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        "/action/stop" => {
            ui_stop_server(state)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/restart" => {
            ui_restart_server(state)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/console" => {
            let cmd = query_value(path, "cmd").unwrap_or_default();
            if cmd.is_empty() {
                let msg = "empty console command".to_string();
                {
                    let mut st = ui_lock(state);
                    st.message = msg.clone();
                }
                return Ok(("200 OK".to_string(), render_page(state)));
            }
            ui_send_console(&cmd, state)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        "/action/ddns" => ui_ddns_save(path, state),
        "/action/ddnstest" => {
            let dir = {
                let st = ui_lock(state);
                st.dir.clone()
            };
            let msg = ddns_update_once(&dir);
            let mut st = ui_lock(state);
            st.ddns_msg = msg;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        "/action/world" => {
            let name = query_value(path, "world").unwrap_or_default();
            validate_world_name(&name)?;
            {
                let mut st = ui_lock(state);
                st.world_view = name;
                st.message = "world dibuka".to_string();
            }
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/setactive" => {
            let name = query_value(path, "world").unwrap_or_default();
            validate_world_name(&name)?;
            let dir = {
                let st = ui_lock(state);
                st.dir.clone()
            };
            let msg = match set_active_world(&dir, &name) {
                Ok(()) => format!("world aktif: {}", name),
                Err(e) => format!("gagal: {}", e),
            };
            {
                let mut st = ui_lock(state);
                st.message = msg;
            }
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/backupworld" => {
            let name = query_value(path, "world").unwrap_or_default();
            validate_world_name(&name)?;
            let dir = {
                let st = ui_lock(state);
                st.dir.clone()
            };
            let mut args = vec!["--dir".to_string(), dir];
            if !name.is_empty() {
                args.push("--world".to_string());
                args.push(name.clone());
            }
            let result = cmd_backup(&args);
            {
                let mut st = ui_lock(state);
                st.message = match result {
                    Ok(_) => format!("backup world {}", name),
                    Err(e) => format!("backup gagal: {}", e),
                };
            }
            Ok(("200 OK".to_string(), render_page(state)))
        }
        "/action/server_config_save" => {
            let dir = {
                let st = ui_lock(state);
                st.dir.clone()
            };
            let props_path = PathBuf::from(&dir).join("server.properties");
            let gamemode = query_value(path, "gamemode").unwrap_or_default();
            let motd = query_value(path, "motd").unwrap_or_default();
            let max_players = query_value(path, "max_players").unwrap_or_default();
            let view_distance = query_value(path, "view_distance").unwrap_or_default();
            let level_name = query_value(path, "level_name").unwrap_or_default();
            let server_port = query_value(path, "server_port").unwrap_or_default();

            // Baca properti yang ada dan update per-key (jangan timpa seluruh file)
            let mut props: Vec<String> = fs::read_to_string(&props_path)
                .unwrap_or_default()
                .lines()
                .map(|l| l.to_string())
                .collect();
            let updates: Vec<(&str, &str)> = [
                ("server-port", server_port.as_str()),
                ("gamemode", gamemode.as_str()),
                ("max-players", max_players.as_str()),
                ("view-distance", view_distance.as_str()),
                ("level-name", level_name.as_str()),
                ("motd", motd.as_str()),
                ("force-gamemode", "false"),
                ("online-mode", "false"),
            ].to_vec();
            for (key, val) in &updates {
                let found = props.iter_mut().any(|l| {
                    if let Some(_v) = l.strip_prefix(&format!("{}=", key)) {
                        *l = format!("{}={}", key, val);
                        true
                    } else {
                        false
                    }
                });
                if !found {
                    props.push(format!("{}={}", key, val));
                }
            }
            let new_props = props.join("\n") + "\n";
            match write_file(&props_path, new_props.as_bytes()) {
                Ok(()) => {
                    let mut st = ui_lock(state);
                    st.message = "Server config saved".to_string();
                }
                Err(e) => {
                    let mut st = ui_lock(state);
                    st.message = format!("Save failed: {}", e);
                }
            }
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/harden" => {
            ui_harden_worlds(path, state)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/backup" => {
            let dir = {
                let st = ui_lock(state);
                st.dir.clone()
            };
            let _ = cmd_backup(&["--dir".to_string(), dir]);
            {
                let mut st = ui_lock(state);
                st.message = "backup written to backups/".to_string();
            }
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/export" => {
            let dir = {
                let st = ui_lock(state);
                st.dir.clone()
            };
            let world = query_value(path, "world").unwrap_or_default();
            validate_world_name(&world)?;
            let mut args = vec!["--dir".to_string(), dir];
            if !world.is_empty() {
                args.push("--world".to_string());
                args.push(world);
            }
            let result = cmd_export(&args);
            {
                let mut st = ui_lock(state);
                st.message = match result {
                    Ok(_) => "exported .mcworld to server dir".to_string(),
                    Err(e) => format!("export failed: {}", e),
                };
            }
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/doctor" => {
            let dir = {
                let st = ui_lock(state);
                st.dir.clone()
            };
            let _ = cmd_doctor(&["--dir".to_string(), dir]);
            {
                let mut st = ui_lock(state);
                st.message = "health check printed to console".to_string();
            }
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/players" => {
            let dir = {
                let st = ui_lock(state);
                st.dir.clone()
            };
            let act = query_value(path, "act").unwrap_or_else(|| "list".to_string());
            let mut args = vec!["--dir".to_string(), dir, act];
            if let Some(name) = query_value(path, "name") {
                args.push("--name".to_string());
                args.push(name);
            }
            if let Some(xuid) = query_value(path, "xuid") {
                args.push("--xuid".to_string());
                args.push(xuid);
            }
            let _ = cmd_players(&args);
            {
                let mut st = ui_lock(state);
                st.message = "players updated (see console/list)".to_string();
            }
            Ok(("200 OK".to_string(), render_page(state)))
        }
        "/action/prepare" => {
            ui_prepare(state)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/newworld" => {
            ui_new_world(path, state)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/hardcore-world" => {
            // One-click hardcore world via GET: defaults to survival/hard + auto-harden.
            let name = query_value(path, "name").unwrap_or_else(|| "Bedrock level".to_string());
            let seed = query_value(path, "seed").unwrap_or_default();
            let inner = format!(
                "?name={}&seed={}&gamemode=survival&difficulty=hard&hardcore=1",
                url_encode(&name), url_encode(&seed)
            );
            ui_new_world(&inner, state)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/sysbp" => {
            let pack = query_value(path, "pack").unwrap_or_default();
            move_pack_dir(state, "behavior_packs", "system_behavior_packs", &pack)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/useres" => {
            let pack = query_value(path, "pack").unwrap_or_default();
            move_pack_dir(state, "resource_packs", "system_resource_packs", &pack)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/unsysbp" => {
            let pack = query_value(path, "pack").unwrap_or_default();
            move_pack_dir(state, "system_behavior_packs", "behavior_packs", &pack)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ if clean == "/action/unsysres" => {
            let pack = query_value(path, "pack").unwrap_or_default();
            move_pack_dir(state, "system_resource_packs", "resource_packs", &pack)?;
            Ok(("200 OK".to_string(), render_page(state)))
        }
        _ => Ok(("404 Not Found".to_string(), "not found".to_string())),
    }
}

fn handle_connection(mut stream: TcpStream, state: &Arc<Mutex<UiState>>, dir: &str) -> Result<(), String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|e| e.to_string())?;

    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        if buf.len() > 64 * 1024 {
            break;
        }
    }

    let req = String::from_utf8_lossy(&buf).to_string();
    let first = req.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();

    // Ambil token dari state untuk verifikasi auth
    let token = {
        let st = ui_lock(state);
        st.web_token.clone()
    };

    // ---------- /login : form login + set cookie web_token ----------
    let clean = path.split('?').next().unwrap_or("/");
    if clean == "/login" {
        if let Some(t) = query_value(&path, "token") {
            if !t.is_empty() && t == token {
                let resp = format!(
                    "HTTP/1.1 302 Found\r\nLocation: /\r\nSet-Cookie: web_token={}; Path=/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    t
                );
                stream.write_all(resp.as_bytes()).map_err(|e| e.to_string())?;
                stream.flush().map_err(|e| e.to_string())?;
                return Ok(());
            }
        }
        let body = format!(
            r#"<html><body style="font-family:monospace;padding:2rem">
            <h2>Masuk Web UI BRS</h2>
            <form method="get" action="/login">
            <label>Token: </label><input name="token" type="password" required style="width:24rem">
            <button type="submit">Masuk</button>
            </form>
            <p>Token ada di file <code>{}/web-token</code>.</p>
            </body></html>"#,
            dir
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.as_bytes().len(),
            body
        );
        stream.write_all(resp.as_bytes()).map_err(|e| e.to_string())?;
        stream.flush().map_err(|e| e.to_string())?;
        return Ok(());
    }

    // Pengecekan autentikasi untuk endpoint /action/* dan halaman baca (/, /worlds)
    // Agar browser tidak bisa mengakses halaman utama tanpa login.
    let needs_auth = path.starts_with("/action/")
        || (method == "GET" && (path == "/" || path == "/index.html"));
    if needs_auth && !token.is_empty() {
        let headers = req
            .lines()
            .skip(1)
            .filter_map(|l| {
                let mut kv = l.splitn(2, ':');
                Some((kv.next()?.trim().to_string(), kv.next()?.trim().to_string()))
            })
            .collect::<Vec<_>>();
        if !check_web_auth(&headers, &path, &token) {
            let body = html_escape("Unauthorized");
            let response = format!(
                "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nWWW-Authenticate: Bearer realm=\"brs\"\r\n\r\n<html><body style=\"font-family:monospace;padding:2rem\"><h2>401 Unauthorized</h2><p>Masukkan token Web UI di header <code>Authorization: Bearer <token></code>, lewat cookie <code>web_token</code>, atau lewat URL <code>?token=&lt;token&gt;</code>.</p><p>Atau buka <code>/login</code> untuk masuk via form.</p><p>Token ada di file <code>{}/web-token</code>.</p></body></html>",
                body.len(),
                dir
            );
            stream
                .write_all(response.as_bytes())
                .map_err(|e| e.to_string())?;
            stream.flush().map_err(|e| e.to_string())?;
            return Ok(());
        }
    }

    let (code, body) = match route(&method, &path, state) {
        Ok(v) => v,
        Err(e) => ("500 Internal Server Error".to_string(), e),
    };

    let response = format!(
        "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        code,
        body.as_bytes().len(),
        body
    );
    stream
        .write_all(response.as_bytes())
        .map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;
    Ok(())
}

// Baca token Web UI dari file <dir>/web-token, atau generate yang baru.
fn load_or_make_web_token(dir: &str) -> String {
    let path = PathBuf::from(dir).join("web-token");
    if let Ok(data) = fs::read_to_string(&path) {
        let t = data.trim().to_string();
        if !t.is_empty() {
            return t;
        }
    }
    // Generate token acak dari waktu + PID
    let seed = [
        now_secs(),
        std::process::id() as u64,
        now_secs() ^ 0x9e3779b97f4a7c15,
    ];
    let h = sha256(&seed_to_bytes(&seed));
    let token = h.iter().take(16).map(|b| format!("{:02x}", b)).collect::<String>();
    let _ = fs::write(&path, &token);
    token
}

// Periksa autentikasi Web UI: terima token lewat
//   1. header Authorization: Bearer <token>
//   2. cookie web_token=<token>
//   3. query parameter ?token=<token>
fn check_web_auth(headers: &[(String, String)], path: &str, expected: &str) -> bool {
    // 1. Authorization: Bearer <token>
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("authorization") {
            if let Some(rest) = v.strip_prefix("Bearer ") {
                if rest == expected {
                    return true;
                }
            }
        }
    }
    // 2. Cookie: web_token=<token> (bisa ada banyak cookie dipisah ;)
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("cookie") {
            for part in v.split(';') {
                let part = part.trim();
                if let Some(rest) = part.strip_prefix("web_token=") {
                    if rest == expected {
                        return true;
                    }
                }
            }
        }
    }
    // 3. Query parameter ?token=<token>
    if let Some(qs) = path.split('?').nth(1) {
        for param in qs.split('&') {
            if let Some(rest) = param.strip_prefix("token=") {
                if rest == expected {
                    return true;
                }
            }
        }
    }
    false
}

#[allow(unreachable_code)]
pub fn cmd_ui(args: &[String]) -> Result<bool, String> {
    let dir = dir_arg(args, None);
    let dir_clone = dir.clone();
    let core = match arg_value(args, "--core") {
        Some(v) => v,
        None => {
            auto_core(&PathBuf::from(&dir)).unwrap_or_else(|| "brs".to_string())
        }
    };
    let host = get_string(args, "--host", "0.0.0.0");
    let port = get_int_ui(args, "--port", 19131);

    let server_port = read_server_port(&PathBuf::from(&dir));

    let state = Arc::new(Mutex::new(UiState {
        ddns_msg: String::new(),
        world_view: String::new(),
        sc_gamemode: String::new(),
        sc_motd: String::new(),
        sc_max_players: String::new(),
        sc_view_distance: String::new(),
        sc_level_name: String::new(),
        sc_server_port: String::new(),
        proc: None,
        status: "IDLE".to_string(),
        pid: String::new(),
        rss: String::new(),
        exit_code: String::new(),
        message: "UI ready".to_string(),
        dir,
        core,
        server_port,
        logs: Arc::new(Mutex::new(Vec::new())),
        pending_hardcore: None,
        stdin: None,
        auto_restart: true,
        restart_count: 0,
        user_stopped: false,
        web_token: load_or_make_web_token(&dir_clone),
    }));

    let bind = format!("{}:{}", host, port);
    let listener =
        TcpListener::bind(&bind).map_err(|e| format!("cannot bind {}: {}", bind, e))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;

    println!("brs UI: http://{}", bind);
    println!("Web UI token: {}  (simpan di {}/web-token)", state.lock().unwrap_or_else(|e| e.into_inner()).web_token, dir_clone);
    println!("Press Ctrl+C to stop.");

    loop {
        if SHUTDOWN.load(std::sync::atomic::Ordering::SeqCst) {
            println!("[web] sinyal shutdown diterima, berhenti...");
            return Ok(false);
        }
        match listener.accept() {
            Ok((stream, _addr)) => {
                let st = Arc::clone(&state);
                let dir_ref = dir_clone.clone();
                thread::spawn(move || {
                    if let Err(e) = handle_connection(stream, &st, &dir_ref) {
                        eprintln!("UI connection error: {}", e);
                    }
                });
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => {
                eprintln!("UI accept error: {}", e);
                thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
    Ok(true)
}

fn get_int_ui(args: &[String], flag: &str, fallback: u16) -> u16 {
    match arg_value(args, flag) {
        Some(v) => v.parse::<u16>().unwrap_or(fallback),
        None => fallback,
    }
}
