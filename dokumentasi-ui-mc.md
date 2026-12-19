# DOKUMENTASI UI/UX — Minecraft Bedrock Android (Analisis Statis APK)

Dokumen ini **hanya berisi analisis UI/UX dan perilaku klien Minecraft Bedrock
(Ore UI, JSON UI, native bridge, resource pack, Export World, dan celah modifikasi)**.
Hasil pembuatan server ada di file terpisah: `dokumentasi-server.md`.

**Pembagian dokumen:**

| File | Isi |
|---|---|
| `dokumentasi-ui-mc.md` | Analisis UI/UX Minecraft Bedrock (BAGIAN I–V) — file ini |
| `dokumentasi-server.md` | Pembuatan server buatan sendiri `brs` (BAGIAN VI–XXXI) |

**Target:** `Minecraft_1.26.66.1.xapk` / `Minecraft_1.26.70.3.xapk` — `com.mojang.minecraftpe`.

**Daftar isi:**

1. Bagian I — Analisis UI Lengkap
2. Bagian II — Riset Ore UI & Export World (termasuk Bab 12–13)
3. Bagian III — Riset Final Export World Android
4. Bagian IV — Penelusuran celah lanjutan
5. Bagian V — Analisis versi baru 1.26.70.3

> Seluruh analisis bersifat statis. Tidak ada APK, library native, kode produksi, mod, atau resource pack yang dibuat/diubah.

---

# DOKUMENTASI — Minecraft Bedrock Android 26.66.1

File gabungan tunggal untuk seluruh hasil riset statis APK: sistem UI (Ore UI, JSON UI, native bridge, resource pack), mekanisme Export World/Export as Template, dan inventarisasi dependensi.

**Target:** `Minecraft_1.26.66.1.xapk` — `com.mojang.minecraftpe`, version_code `972606601`.

**Daftar isi:**

1. [Bagian I — Analisis UI Lengkap](#bagian-i--analisis-ui-lengkap)
2. [Bagian II — Riset Ore UI & Export World](#bagian-ii--riset-ore-ui--export-world-termasuk-bab-1213)
3. [Bagian III — Riset Final Export World Android](#bagian-iii--riset-final-export-world-android)
4. [Lampiran — Catatan progres riset](#lampiran--catatan-progres-riset)

> Seluruh analisis bersifat statis. Tidak ada APK, library native, kode produksi, mod, atau resource pack yang dibuat/diubah.

---

# BAGIAN I — Analisis UI Lengkap

## Analisis Menyeluruh Sistem UI — Minecraft Bedrock 26.66.1

**Target:** `Minecraft_1.26.66.1.xapk` (`com.mojang.minecraftpe`, version_code `972606601`).
**Dokumen pendukung:** Bagian II sampai Bagian V di file `dokumentasi-ui-mc.md` ini.
**Metode:** analisis statis APK (ZIP listing, dekompilasi DEX via jadx, string/symbol `libminecraftpe.so`, parsing JSON/JSON-UI/atlas, pembacaan bundle minified secara terarah). Tidak ada APK/library yang diubah, tidak ada mod/resource pack/kode implementasi yang dibuat, tidak ada instalasi/emulator/patch.

**Legenda status:** **TERBUKTI** (bukti langsung), **INDIKASI** (petunjuk kuat), **BELUM DIKETAHUI**, **TIDAK DITEMUKAN**.

---

### 1. Ringkasan

Minecraft Bedrock 26.66.1 menjalankan **tiga lapis UI** yang hidup berdampingan:

1. **Ore UI** — aplikasi React yang berjalan di mesin **Coherent CoHTML / Gameface 2.2.8.1** di dalam `libminecraftpe.so`. Bundle utama ada di `assets/assets/gui/dist/hbui/`. Ini adalah UI untuk menu, Play, Create/Edit World, Realms, Marketplace, Storage, Settings, dan sebagian gameplay.
2. **Legacy JSON UI** — definisi kontrol berbasis JSON yang dibungkus arsip `__brarchive`, dipakai oleh layar tertentu (settings lama, Realms purchase, marketplace SDL, dan inventory/chest data-driven). Dilambangkan dengan `ui::TechStack::JsonUI`.
3. **Android native View layer** — layout XML di `res/layout/` untuk dialog pembantu (accessibility, friend finder, Xbox auth, splash), plus `SurfaceView` dari `GameActivity` untuk kanvas game.

Komunikasi UI↔engine terjadi melalui **`window.engine`** (`on/off/trigger`), **`window.__commands__`**, dan event `facet:request` / `facet:updated:*` / `query:subscribe/*`. Semua akses native berada di dalam view CoHTML; resource pack tidak memiliki jalur eksekusi JavaScript ke view tersebut.

---

### 2. Lingkup analisis dan progres direktori

| Direktori / sumber | Status pemeriksaan | Hasil singkat |
|---|---|---|
| `install_pack.apk → assets/assets/gui/dist/hbui/` | SELESAI | 4 HTML, 4 JS, 6 CSS, 3 routes JSON, atlas, font, 1232 aset |
| `.../resource_packs/oreui/` | SELESAI | 27 file `.lang` + `texts.brarchive`, manifest, contents |
| `.../resource_packs/script_ui/` | SELESAI | `__brarchive/ddui/root.brarchive` (custom_form, message_box) |
| `.../resource_packs/vanilla_1.21.130/` | SELESAI | `__brarchive/ddui/root.brarchive` (6 layar container) |
| `.../resource_packs/vanilla/__brarchive/ui/` | SELESAI | 4 arsip → 23 namespace JSON UI |
| `.../resource_packs/*/textures/ui, sounds/ui` | SELESAI (inventarisasi) | Aset visual/suara per pack |
| `.../shaders/`, `.../renderer/`, `.../fonts/` | SELESAI (inventarisasi) | 110 shader, 237 renderer, 1 font (`Mojangles.ttf`) |
| `com.mojang.minecraftpe.apk → res/` | SELESAI | 105 layout, 100 drawable, 24 anim, 18 color, dll. |
| `classes*.dex` (jadx) | SELESAI | MainActivity, Webview helpers, FilePickerManager, PopupView |
| `config.arm64_v8a.apk → lib/arm64-v8a/` | SELESAI | `libminecraftpe.so` + 8 library; symbol/typeinfo CoHTML & OreUI |
| `resources.arsc`, `config.en/in.apk` | SELESAI | Terjemahan Android (bukan kunci `hbui.*`) |
| `assets/<16 karakter>` di base APK | SELESAI | Format `IAP`, bukan UI |

---

### 3. Inventarisasi file UI

#### 3.1 Bundle Ore UI — `assets/assets/gui/dist/hbui/`

| File | Format | Ukuran (B) | Fungsi | Hubungan |
|---|---|---|---|---|
| `index.html` | HTML | 593 | Entry point menu/World UI | Memuat `index-...js` + 3 CSS; `<div id="root">` |
| `index-196362d73210d5a80339.js` | JS (webpack minified) | 2.464.403 | Seluruh logika React menu, routing, facet, export | Dipetakan ke 121 route di `routes.json` |
| `index-8a62c541ed5f344be00f.css` | CSS | 268.332 | Gaya UI menu (2619 aturan) | Diload oleh `index.html` |
| `menus-theme-ed1e9065b019d5f4427f.css` | CSS | 63.636 | Token tema menu (warna, tipografi) | Diload semua HTML |
| `gameplay-theme-922e7c15cd35326d4a6a.css` | CSS | 141.445 | Token tema gameplay | Diload semua HTML |
| `gameplay.html` | HTML | 599 | Entry point gameplay umum | Memuat `gameplay-6de8...js` |
| `gameplay-6de8e340eddced55490b.js` | JS | 788.829 | Gameplay + DDUi renderer + resourcePackOverrides | 885 aturan CSS terkait |
| `gameplay-2778064b6874c712adbb.css` | CSS | 107.521 | Gaya gameplay | `gameplay.html` |
| `gameplay-atlas-995212ccd291585466c7.png` | PNG atlas | 49.794 | 277 sprite gameplay | Dipetakan di `atlas.json[1]` |
| `gameplay-react.html` | HTML | 611 | Entry point gameplay React | routes-react.json |
| `gameplay-react-ab7e2cf3edf5aad4f4aa.js` | JS | 766.798 | Varian React untuk inventory/block-actors | `gameplay-react-ea9b...css` |
| `gameplay-react-ea9b6dc9896fd3bad5e7.css` | CSS | 102.128 | Gaya varian React | 830 aturan |
| `gameplay-solid.html` | HTML | 611 | Entry point gameplay Solid | routes-solid.json |
| `gameplay-solid-fc794f67dd0be31e445d.js` | JS | 120.487 | Varian UI solid (console) | `gameplay-solid-2bd5...css` |
| `gameplay-solid-2bd564ffdc8e53c135ed.css` | CSS | 11.628 | Gaya varian solid | 59 aturan |
| `routes.json` | JSON | 10.649 | 125 route + scope + transition | Dibaca engine/native + JS router |
| `routes-react.json` | JSON | 354 | 3 route React | `/gameplay/block-actors/:id`, `/gameplay/inventory` |
| `routes-solid.json` | JSON | 290 | 2 route Solid | idem |
| `atlas.json` | JSON | 39.622 | 2 atlas: `menus-atlas` (126 sprite), `gameplay-atlas` (277 sprite) | Dipakai CoHTML untuk background-position |
| `menus-atlas-44cd13e903c5187cd145.png` | PNG atlas | 64.386 | Sprite menu | `atlas.json[0]` |
| `NOTICE.txt` | Teks | 38.796 | Lisensi pihak ketiga | Informasi, bukan runtime |
| `*.js.LICENSE.txt` | Teks | 53–1202 | Lisensi React/classnames/dll | Informasi |
| `MGE` | Kosong | 0 | Penanda aset (tidak berisi data) | — |
| `fonts/*` | OTF/TTF | 15.780–8.368.828 | 20 font (Minecraft Five/Seven/Ten, Noto SC/TC/JP/KR/Arab/Mongol/Syriac/Tamil) | Dirujuk CSS `@font-face` |
| `assets/*` | PNG/JPG/GIF/JPEG/WEBM/SVG | 1187/17/11/8/3/1 | 1232 ikon, panel, empty-state, thumbnail, video tutorial | Dirujuk sebagai `n.p+"assets/<nama>-<hash>.<ext>"` di JS dan sebagai koordinat di `atlas.json` |

**Catatan analisis aset biner:** 1232 file gambar/video tidak dibaca satu per satu karena merupakan data biner tanpa source; analisis dilakukan melalui (a) struktur nama (`<kategori>-<hash>.<ext>`), (b) pemetaan `atlas.json`, dan (c) referensi literal `n.p+"assets/..."` di bundle. Ini memenuhi kriteria "diberi alasan jika tidak dapat dianalisis".

#### 3.2 Resource Pack yang memengaruhi UI

| Pack / path | Format | Jumlah | Fungsi | Hubungan |
|---|---|---|---|---|
| `resource_packs/oreui/texts/*.lang` | `.lang` | 27 bahasa | Terjemahan kunci `hbui.*` (mis. `hbui.EditWorld.exportWorldFlow.*`) | Dipakai `zu()`/`UM()` di bundle |
| `oreui/__brarchive/texts.brarchive` | arsip | 1 | Versi terkompresi teks UI | Dimuat native (`resource_packs/oreui`) |
| `oreui/manifest.json`, `contents.json` | JSON | 2 | Identitas pack UI (uuid `fdcdb085-…`, type resources) | Dipakai `ResourcePackManager` |
| `script_ui/__brarchive/ddui/root.brarchive` | arsip JSON | 2 entri | `minecraft:custom_form`, `minecraft:message_box` (`root_point:"minecraft:screen"`) | Dipakai `vanilla.ddui.*` di gameplay bundle |
| `vanilla_1.21.130/__brarchive/ddui/root.brarchive` | arsip JSON | 6 entri | `barrel_screen`, `chest_screen`, `copper_chest_screen`, `default_chest_screen`, `ender_chest_screen`, `shulker_box_screen` | `routes-react.json` gameplay |
| `vanilla/__brarchive/ui/settings_sections.brarchive` | arsip JSON | 6 namespace | `controls_section`, `general_section`, `realms_world_section`, `settings_common`, `social_section`, `world_section` | Legacy JsonUI |
| `vanilla/__brarchive/ui/csb_sections.brarchive` | arsip JSON | 11 namespace | Marketplace/Realms purchase UI | Legacy JsonUI |
| `vanilla/__brarchive/ui/marketplace_sdl.brarchive` | arsip JSON | 5 namespace | `sdl_content_navigation`, `sdl_dropdowns`, `sdl_image_row`, `sdl_label`, `sdl_text_row` | Legacy JsonUI |
| `vanilla/__brarchive/ui/realmsPlus_sections.brarchive` | arsip JSON | 1 namespace | `realmsPlus_purchase_warning` | Legacy JsonUI |
| `vanilla/textures/ui/**` | PNG/HDR | ratusan | Tekstur tombol, panel, ikon, panorama | Direferensikan `"texture":"textures/ui/..."` di JSON UI |
| `vanilla/sounds/ui/**` | FSB | puluhan | Suara drawer, loom, stonecutter, dll. | Dipicu oleh kontrol UI |
| `vanilla/font/glyph_*` | data font | — | Glyph untuk JSON UI | Dipakai renderer font |
| `assets/assets/fonts/Mojangles.ttf` | TTF | 1 | Font global tambahan | Dipakai engine |

#### 3.3 Android View layer — `com.mojang.minecraftpe.apk`

| Path | Format | Jumlah | Fungsi |
|---|---|---|---|
| `res/layout/*.xml` | XML | 105 | 25 `abc_*` (AppCompat), 3 Braze, friend finder, profile, Xbox auth (`xbid_*`), `accessibility_disclosure_popup`, `splash_screen_view`, `custom_dialog` |
| `res/drawable*/*.xml` | XML | ~118 | Background/selector untuk dialog Android |
| `res/anim*/`, `res/animator/` | XML | 24 + 6 | Animasi dialog Android |
| `res/color*/`, `res/interpolator/` | XML | 27 + 7 | Warna & easing Android |
| `res/raw/` | mp3/binarypb | 3 | `xbox_live_notification.mp3`, billing config |
| `resources.arsc` + `config.en/in.apk` | arsip | — | String Android (bukan kunci `hbui.*`) |
| `classes*.dex` | DEX | 4 | `MainActivity`, `FilePickerManager`, `MinecraftWebview`, `PopupView`, `TextInputProxy*`, Braze WebView |

#### 3.4 Native

| File | Fungsi UI |
|---|---|
| `lib/arm64-v8a/libminecraftpe.so` (327 MB) | CoHTML 2.2.8.1 (ViewImpl, ViewLoader, SystemLoader), `OreUI::FacetRegistry`, `OreUI::Scene`, `OreUI::RouterConfigurationFactory`, `OreUI::EntryPoints::*`, `OreUI::ResourcePackOverridesFacet`, `OreUI::DeviceInformationFacet`, `OreUI::WorldStorageManagerFacet`, `World::WorldStorageHandler`, `World::WorldTemplateHandler`, `Bedrock::FilePickerManager` |
| `libfmod.so`, `libMediaDecoders_Android.so` | Audio/video untuk UI |
| `libc++_shared.so`, `libHttpClient.Android.so`, dll. | Runtime pendukung |

---

### 4. Entry point dan struktur aplikasi

**[TERBUKTI] Alur startup UI:**
```
MainActivity (GameActivity)
  -> System.loadLibrary("minecraftpe")
  -> engine native membuat OreUI::Scene + CoHTML View
  -> ViewImpl::LoadURL("/hbui/index.html")
  -> index.html: <script src="/hbui/index-....js">
  -> React render ke <div id="root">
  -> router membaca routes.json + event core:router:changed
```

**[TERBUKTI] `MainActivity`** hanya memakai `setContentView` untuk `PopupView` (accessibility disclosure), bukan untuk UI game — kanvas game berasal dari `GameActivity` native. Layout Android lain dipakai dialog pembantu.

**[TERBUKTI] `routes.json`** menentukan file HTML mana yang menangani route:
- `index.html` → scope `in-game`, `out-of-game`, 121 route.
- `gameplay.html` → `in-game`, 5 route (death, bedtime, data-driven, trade, debug drawer).
- `gameplay-react.html` / `gameplay-solid.html` → 3/2 route inventory.
- `editor-project.html` / `editor-menu.html` disebut dalam routes tetapi **tidak ada** di APK (BELUM DIKETAHUI sumbernya).

**[TERBUKTI] Native route matcher:** `OreUI::EntryPoints::EditWorld::addToMatcher(RouteMatcher&, SceneFactory&, NonOwnerPointer<ISceneStack>)` dan puluhan entry point lain. Tidak ada `EntryPoints::ExportWorld` — route export adalah route JS generik.

---

### 5. Analisis Ore UI

#### 5.1 Arsitektur aplikasi

- **Framework:** React + React DOM (bundle LICENSE mencantumkan React).
- **Renderer:** CoHTML `fast-div`, `fast-img`, `fast-input`, `fast-textarea`, `fast-a`, `fast-span` (peta `_I` di bundle ~520919) — elemen DOM kustom yang dioptimalkan Gameface.
- **Styling:** CSS minified + token tema (`menus-theme`, `gameplay-theme`), sprite via `atlas.json`.
- **Route:** `routes.json` + komponen `Vo`/`mo`, transisi `Ux`/`To` (`RouteSlideTransition`, `RouteInstantTransition`, `MainMenuRouteTransition`, `RouteNoTransition`).

#### 5.2 Hooks dan state management

| Hook / alias | Definisi (bundle) | Fungsi |
|---|---|---|
| `S({initialValue,startSubscription})` | ~133856 | Observable store kustom; `set`, `get`, `observe` |
| `oi(nama)` | ~250484 | Mengubah facet native menjadi hook React; `n.factory=a` |
| `Fo(hook)` | ~243054 | Subscribe state facet ke React (useSyncExternalStore-like) |
| `nt(initial)` | ~163499 | `useState` + dukungan observable (`S`) |
| `Q(value)` | ~145728 | `useMemo` stabilisasi nilai |
| `J(cb, deps, args)` | ~145783 | Callback dengan nilai observable di-inject saat pemanggilan |
| `ee` | ~146517 | `useEffect` yang menerima argumen observable (`Z(useEffect)`) |
| `lr(query, ...args)` | ~214980 | Hook query native; mengembalikan nilai atau sentinel `l` saat paused |
| `ur(facet, method)` | ~215824 | Hook command native (`window.__commands__` callable) |
| `zu(namespace)` / `UM(namespace)` | ~306200 | Terjemahan `hbui.<namespace>.<key>` |
| `IEe()` | ~1657271 | `decodeURIComponent(route.id)` |
| `hwe()` | ~1892336 | `worldData.general` dari facet `vanilla.worldEditor` |
| `iU(generator)` | ~724900 | Coroutine helper untuk task async facet |

**[TERBUKTI] State UI tidak disimpan di satu global store besar.** Tiap facet native adalah sumber state; komponen berlangganan via `Fo(oi("..."))`. Komponen lain memakai `nt` untuk state lokal (misalnya toggle di halaman export).

#### 5.3 Event system

| Event | Arah | Bukti |
|---|---|---|
| `facet:request`, `facet:discard` | JS → native | `vr.trigger(...)` @305339; string di `.so` |
| `facet:updated:<nama>`, `facet:error:<nama>` | native → JS | `vr.on(...)` @305339 |
| `query:subscribe/<facet>`, `query:subscribed/<id>`, `query:updated/<id>`, `query:unsubscribe` | JS ↔ native | @305600 |
| `core:router:push/go/replace/back`, `core:router:changed` | JS → native / native → JS | @513921 |
| `core:keyboard:changed`, `core:touchdevice:back`, `engine:gamepad:onPress` | native → JS | @248000–250400 |
| `core:exception`, `core:gui:resize-hack` | native ↔ JS | string di bundle |

#### 5.4 Komponen UI yang teridentifikasi

| Komponen | Peran (dari pemakaian) |
|---|---|
| `aQ` | Screen wrapper: `title`, `onBack`, `footer`, `gamepadAlias`, `screenAnalyticsId` |
| `Cg` | Tombol: `variant` (primary/secondary/destructive), `onClick`, `inputLegend`, `narrationSuffix` |
| `zW` | Toggle/switch dengan `title`, `description`, `value`, `onChange`, `disabled` |
| `$E` (`Xu` modal) | Modal: `Header`, `Content`, `Text`, `Buttons`, `Progress`, `Overlay` |
| `XJ` | Side-menu item |
| `AR` / `qp` | Grid responsif (Row/Column) + container scroll |
| `GW`, `Zf`, `hp`, `Ud`, `ng`, `ag`, `Qd`, `SX`, `Ld`, `Po` | Layout, grouping, spacing, heading, text, tint, provider |
| `re` | Render bersyarat: `p(when)===condition ? children : null` |
| `Vo`/`mo` | Route renderer dengan `match`, `action`, `disabledCached` |
| `ll`, `Eo`, `So`, `Co` | Data binding / observable collection |
| `yz`, `YZ` | Radio/list pilihan dengan `onItemSelect` |

#### 5.5 Cara sebuah halaman tampil (contoh Edit World)

1. `core:router:push("/edit-world/<id>/general")` → `core:router:changed`.
2. `ie()` mencocokkan route dengan `Vo`; `mo` memberi `match` dan `params`.
3. Komponen `Fwe` mount → `IEe()` baca id → `Fo(XD)` baca `vanilla.worldEditor` → `loadWorld(id)` + `loadPacksData(id)`.
4. `QCe/XCe` merender layout 3 kolom; `KCe` merender tab (general, experimental, cheats, advanced, multiplayer, resource-packs, behavior-packs, debug).
5. `oSe/fSe/pSe` merender tab General + File management.
6. `zu("CreateNewWorld.general")` menerjemahkan label dari `oreui/texts/*.lang`.
7. Semua perubahan tulis ke facet native via `J(...)`/`iU(...)`; state kembali lewat `facet:updated:*`.

#### 5.6 Modal, dialog, menu, form

- Modal konfirmasi: `cwe` (`CreateNewWorld.optBackModal`), `ywe` (`EditWorld.saveChangesModal`), `ybe` (achievements disabled), `zwe` (footer export).
- Modal proses: `Pwe` ("Saving" saat export), `mye` (saving world), `Jve` (download progress).
- Menu: `XJ.Item` di side menu; `FY` (options sheet); `qwe`/`oTe` (Realms opt-out).
- Form: `wz` (text input), `zW` (toggle), `YZ` (select), `GZ` (grid select).

---

### 6. Analisis Legacy JSON UI

#### 6.1 Statistik keseluruhan (23 namespace dari 4 arsip)

| Metrik | Jumlah |
|---|---|
| Namespace/definisi JSON | 23 |
| Kunci kontrol per namespace | 540 total |
| `binding_name` / `binding_name_override` | 794 |
| Variabel `$...` | 4.583 |
| Kondisi (`ignored`/`visible`/`enabled`) | 340 |
| Referensi `texture` | 115 |
| Referensi lokalisasi (kunci `xxx.yyy`) | ~2.400 |
| Template (`@namespace.control`) | 1.596 |
| Animasi | 21 |

#### 6.2 Cara kerja

1. Engine membongkar `__brarchive` → kumpulan file JSON (`{"namespace":"...", "<control>": {...}}`).
2. Setiap kontrol adalah node dengan `type` (`panel`, `stack_panel`, `image`, `label`, `button`, `scroll_view`, `custom`), `size`, `anchor_from/to`, `controls[]`.
3. **Pewarisan template** memakai notasi `child@parent.control` — turunan mewarisi properti induk lalu meng-override. Contoh: `action_button@settings_common.action_button`.
4. **Variabel** `$nama` dan `variables:{}` dipakai sebagai parameter lokal; `property_bag` (`#nama`) meneruskan nilai ke kontrol anak.
5. **Binding** `binding_type` + `source_control_name` + `source_property_name` menghubungkan kontrol ke data engine (misalnya toggle → panel visibility).
6. **Kondisi** berupa ekspresi string: `ignored:"(not $is_pregame)"`, `"$pocket_edition or $export_disabled ..."`. Evaluasi dilakukan engine, bukan JSON.
7. **Lokalisasi** memakai kunci polos (`menu.play`, `gui.exportWorldLong`, `options.general`) yang diterjemahkan engine dari `.lang` vanilla/oreui.
8. **Tekstur** berupa path (`textures/ui/arrowRight`) yang di-resolve ke entity/texture atlas pack.

#### 6.3 Contoh penting

`world_section.json`:
```json
"export_world_button@settings_common.action_button": {
  "ignored": "(($pocket_edition or $export_disabled or not $file_picking_supported) and not $education_edition)",
  "$button_text": "gui.exportWorldLong",
  "$pressed_button_name": "export_world_button"
}
"edit_world_manipulation_buttons": {"controls":[
  {"export@world_section.export_world_button":{}},
  {"delete@world_section.delete_world_button":{}}]}
```
Artinya: tombol disembunyikan di Pocket Edition / tanpa file-picking / saat `$export_disabled`; klik mengirim button name `export_world_button` ke screen model native (`MinecraftScreenModel`).

`general_section.json` memuat `general_button@settings_common.section_toggle_base` dengan `$glyph_texture:"textures/ui/world_glyph"`, `$button_text:"options.general"`, dan binding toggle -> `general_tab_section`.

---

### 7. Analisis setiap file (rangkuman per file/grup)

| File / grup | Fungsi utama | Struktur & komponen | Variabel/konfigurasi | Fungsi/event penting | Dependensi | Dipanggil oleh | Pengaruh tampilan | Interaksi sistem |
|---|---|---|---|---|---|---|---|---|
| `index.html` | Entry menu | script + 3 link CSS | — | DOM `root` | bundler | `ViewImpl::LoadURL` | Menentukan halaman awal | Native CoHTML |
| `index-...js` | Logika React menu | webpack IIFE | `routes`, facet names | `oi`, `J`, `ee`, `zu`, `Wwe`, `Fwe`, `pSe`, `VCe` | 211 facet, CSS, atlas | HTML | Seluruh menu | `window.engine`, `__commands__` |
| `routes.json` | Daftar route | `{routes:[{fileName,scope,supportedRoutes}]}` | `transition`, `modes`, `prerequisites` | route matching | HTML files | native + router | Halaman mana yang tampil | `RouterConfigurationFactory` |
| `gameplay-*.js` | Gameplay + DDUi | React + query binding | `vanilla.ddui.*` | `Zr("vanilla.CoreDataDrivenUIDefinitionQuery", ...)`, override tema | ddui archives, atlas | gameplay.html | Inventory, chest, HUD | facet native |
| CSS themes | Token visual | class hash | warna, font | — | font, atlas | HTML | Tema/menu | CoHTML style engine |
| `atlas.json` | Pemetaan sprite | 2 entri `{name,width,height,size,coordinates}` | koordinat x/y/w/h | — | PNG atlas | JS/CSS | Background gambar | CoHTML renderer |
| `assets/*` (1232) | Ikon/panel/empty state | biner + hash | — | — | atlas/JS | JS `n.p+"assets/..."` | Visual tiap komponen | CoHTML image loader |
| `fonts/*` (20) | Tipografi | OTF/TTF | `@font-face` | — | CSS | CSS | Teks UI | CoHTML font manager |
| `oreui/texts/*.lang` | Terjemahan | `key=value` | `hbui.*` | `zu()` lookup | bundle | `zu`, `UM` | Label tombol/modal | native localization |
| `ddui/root.brarchive` | Definisi layar gameplay | `{"format_version":"1.21.130","minecraft:ui-root":{...}}` | `identifier`, `root_point` | query `CoreDataDrivenUIDefinitionQuery` | gameplay bundle | native resource loader | Layar chest/form | `vanilla.ddui.*` facets |
| `settings_sections.brarchive` | JsonUI lama | 6 namespace | `$button_text`, `ignored`, bindings | `export_world_button` | `.lang`, textures | native UI controller | Settings/Edit World lama | screen model native |
| `csb/marketplace/realmsPlus` | JsonUI pembelian | 17 namespace | price/entitlement binding | — | offerRepository | native | Marketplace/Realms purchase | facet offer |
| `res/layout/*.xml` | Dialog Android | XML | — | `setContentView` pada PopupView | MainActivity | Java | Accessibility/auth dialog | Android framework |
| `FilePickerManager.java` | SAF picker | Intent + JNI | request code, prompt, initialUri | `pickDirectory`, `onActivityResult`, `nativeDirectoryPickResult` | MainActivity | native JNI | Dialog pilih folder | SAF + C++ |
| `libminecraftpe.so` | Engine UI | CoHTML + OreUI | facet registry | `LoadURL`, `facet:request`, `exportWorld` | semua | Java Activity | Render & logika native | Semua |

**Keterbatasan per file:** bundle JS minified tanpa source map — analisis dilakukan per simbol/offset; 1232 aset biner tidak dibaca individual; source C++ tidak tersedia (hanya typeinfo/symbol).

---

### 8. Hubungan antarfile

```mermaid
flowchart TD
  A[MainActivity / GameActivity] -->|System.loadLibrary| B[libminecraftpe.so]
  B --> C[OreUI::Scene + CoHTML View]
  C -->|ViewImpl::LoadURL| D[/hbui/index.html]
  D --> E[index-...js]
  E --> F[routes.json]
  F --> G[Vo/mo Router]
  G --> H[Fwe EditWorld / QCe Layout]
  H --> I[oSe/pSe General + VCe Debug]
  I -->|Ke -> core:router:push| J[/export-world/:id/:type]
  J --> K[Wwe Export Flow]
  K -->|oi vanilla.worldOperations| L[window.engine / __commands__]
  L --> M[WorldStorageManagerFacet]
  M --> N[WorldStorageHandler -> FileArchiver]
  N --> O[Bedrock::FilePickerManager]
  O --> P[JNI nativeDirectoryPickResult]
  P --> Q[MainActivity.onActivityResult SAF]
  Q --> R[ExportWorldResult -> facet state]
  R --> S[Wwe / Rwe / Pwe snackbar & modal]

  E --> T[zu / UM]
  T --> U[resource_packs/oreui/texts/*.lang]

  E --> V[atlas.json + assets/* + fonts/*]
  V --> C

  B --> W[ResourcePackManager]
  W --> X[resourcePackOverrides / ddui / texts]
  X --> E

  B --> Y[Legacy JsonUI brarchives]
  Y --> Z[MinecraftScreenModel / TemplateExportScreenController]
  Z --> N
```

**Pengiriman data antarhalaman:** lewat parameter route (`id`, `type`, `tab`) dan state facet native — bukan props React lintas halaman. **State UI:** lokal (`nt`) + facet (`Fo(oi(...))`). **Event:** `window.engine.trigger/on`.

---

### 9. Native Bridge

| API | Lokasi | Parameter | Return | Fungsi | Bukti pemanggilan |
|---|---|---|---|---|---|
| `window.engine.on/off` | bundle ~216407 | `event, cb` | unsubscribe | Langganan event native | `yr(e,t)` |
| `window.engine.trigger` | bundle ~237221 | `event, ...args` | void | Kirim event/command | `io=(e,...t)=>vr.trigger(e,...t)` |
| `facet:request` | ~305339 | `name, name, {}` | via `facet:updated:*` | Aktifkan facet | `Mu()` |
| `window.__commands__[facet][method]` | ~305853 | method args | callable | Panggil command native | `Bu()`; string `__commands__` di `.so` |
| `oi("vanilla.worldOperations")` | ~629400 | nama facet | hook | Dapatkan state+method facet | `Fo(n_)` di `Wwe` |
| `ur(facet, method)` | ~215824 | nama | callable | Ambil command callable | dipakai komponen |
| `lr(query, ...args)` | ~214980 | query + arg | nilai/sentinel | Jalankan query native | DDUi |
| `exportWorld(worldId, flags)` | ~1916268 | string, int | via result | Export world | `Wwe` |
| `exportWorldAsTemplate(worldId, flags)` | ~1916268 | string, int | via result | Export template | `Wwe` |
| `clearExportWorldResult()` | ~1916126 | — | void | Reset hasil | `Wwe` |
| `selectTechStackForScreen(screen, TechStack)` | native | string, enum | void | Pilih JsonUI/OreUI | `Me` di EditWorld |
| `nativeDirectoryPickResult(uri, error)` | JNI | string, string | void | Hasil SAF ke native | `FilePickerManager.onActivityResult` |

**Serialisasi:** data lintas bridge berupa tipe JS sederhana (string, number, boolean, array, object polos) yang dipetakan CoHTML ke `std::string`/vektor/struct C++ oleh binding (`cohtml::TypedProperty`, `EventHandler`).

---

### 10. Resource Pack Overrides

| Kemampuan | Status | Bukti / batasan |
|---|---|---|
| Terjemahan `hbui.*` | TERBUKTI | `oreui/texts/*.lang`; `zu()` di bundle |
| Tekstur & properti kontrol gameplay | TERBUKTI TERBATAS | `OreUI::ResourcePackOverridesFacet`, `definitions[]{identifier,control,propertyData[]{name,value},textureData[]{identifier,path}}`; diterapkan di `gameplay-*.js` ~618400 |
| Font | INDIKASI | `Mojangles.ttf`, font bundle; tidak ada bukti override font via pack |
| Suara UI | TERBUKTI TERBATAS | `vanilla/sounds/ui/**` dipakai kontrol JsonUI |
| DDUi (`minecraft:ui-root`) | TERBUKTI TERBATAS | `script_ui`/`vanilla_1.21.130` brarchives; facet `vanilla.ddui.*`; hanya gameplay |
| JSON UI lama (`world_section.json` dll.) | TERBUKTI TERBATAS | Hanya bila tech stack = `JsonUI` |
| HTML/JS/CSS tambahan | TIDAK DITEMUKAN | Tidak ada `.js/.html/.css` di `resource_packs/**`; tidak ada loader |
| Route baru | TIDAK DITEMUKAN | Route di `routes.json` + native `RouteMatcher` |
| Tombol baru di Edit World | TIDAK DIDUKUNG | Komponen React ada di bundle statis |
| Prioritas pack | BELUM DIKETAHUI | Tidak ada urutan override eksplisit yang terbukti di APK |

---

### 11. Analisis halaman dan fitur

| Fitur | Alur (bukti) | Status |
|---|---|---|
| Main Menu | `/main-menu` → `index.html`, `MainMenuRouteTransition` | TERBUKTI |
| Play / World List | `/play/:tab/:id?/:type?` → `PlayScreen` + `vanilla.menus.localWorldListQuery` | TERBUKTI |
| Create World | `/create-new-world/:tab/:worldTemplateId?` → `CreateNewWorld` entry point + facet `vanilla.createNewWorld` | TERBUKTI |
| Edit World | `/edit-world/:id/:tab/:...` → `Fwe` → `loadWorld` → `QCe/KCe` tab | TERBUKTI |
| World Settings | Tab General/Experimental/Cheats/Advanced/Multiplayer/Packs + `fSe`, `eCe`, `ACe`, `GCe` | TERBUKTI |
| Resource/Behavior Packs | Tab `resource-packs`/`behavior-packs` → `ACe`/`GCe` + `vanilla.resourcePacks` | TERBUKTI |
| Storage | `/storage/manage/:type?/:worldId?`, `/storage/list/:type` | TERBUKTI |
| Export World | `pSe` tombol → `qe` → `Ke()` → `/export-world/<id>/regular` → `Wwe` → facet → native → SAF | TERBUKTI (UI), INDIKASI (internal native) |
| Export as Template | `VCe`/`Qe` → `Ke(true)` → route template → toggle `Export as template` → `exportWorldAsTemplate` | TERBUKTI |
| Gate Android | `cW(platform)`: hanya WIN32/UWP_GDK_PC; Android `GOOGLE` disembunyikan | TERBUKTI |
| Legacy JsonUI export | `export_world_button`, `MinecraftScreenModel::generateFilePickerSettingsForExport` | TERBUKTI simbol, INDIKASI pemakaian |

---

### 12. Analisis aset visual

| Aset | Digunakan oleh | Hubungan |
|---|---|---|
| `menus-atlas-*.png` (64 KB, 126 sprite) | CSS menu & JS | `atlas.json[0]` memetakan `assets/baseTextField_*`, `bubble_action_default`, dll. ke x/y/w/h |
| `gameplay-atlas-*.png` (50 KB, 277 sprite) | CSS gameplay | `atlas.json[1]`: `text_field_anvil_*`, `recipe_book_*`, `item_slot_*` |
| `minecraft-logo`, `minecraft-realms-logo`, `minecraft-beta/preview-logo` | Main Menu | `n.p+"assets/minecraft-logo-...png"` |
| `world-preview-default`, `thumbnail-default`, `no-worlds-yet-art`, `empty-state-art` | Play/Create/Edit World | placeholder world |
| `pressable_*`, `listItem_*`, `detailed-card-*`, `tabBar_*`, `realms_pressable_*` | Tombol/kartu | state default/hover/focused/pressed |
| `hardcore-heart*`, `experience bar`, `heart_sprite` | HUD gameplay | indikator status |
| `container_*`, `item_slot_*`, `output_slot_*`, `recipe_*`, `fuel_slot_*`, `scrollview_border_*` | Inventory/chest | DDUi `chest_screen` dll. |
| `export@0.5x.icon` | Fitur export | ikon tombol export |
| `screenshot_*`, `data-image-*`, `preset-*`, `*-doll/*-thumb` | Promo, tutorial, character select | aset konten |
| `video_classic/crosshair/touch.webm` | Tutorial kontrol | video onboarding |
| `fonts/Minecraft-*`, `NotoSans*` | Seluruh teks | `@font-face` di CSS |
| `res/drawable`, `res/anim` | Dialog Android | Android framework |

---

### 13. Diagram arsitektur

```mermaid
graph TB
  subgraph APK["Minecraft 26.66.1 XAPK"]
    subgraph Native["libminecraftpe.so"]
      COHTML[CoHTML ViewImpl / ViewLoader]
      SCENE[OreUI::Scene / FacetRegistry]
      ROUTER[OreUI::RouterConfigurationFactory]
      FACETS[Facets: worldOperations, worldEditor, screenTechStack, resourcePackOverrides, ddui...]
      STORAGE[WorldStorageHandler / WorldTemplateHandler / FileArchiver]
      FPI[Bedrock::FilePickerManager]
      RPM[ResourcePackManager]
    end
    subgraph Bundle["gui/dist/hbui"]
      HTML[index.html + gameplay*.html]
      JS[index-*.js + gameplay-*.js]
      JSON[routes*.json + atlas.json]
      CSS[themes + component CSS]
      ASSETS[1232 images + 20 fonts]
    end
    subgraph Packs["resource_packs"]
      OREUI[oreui texts]
      DDUI[script_ui / vanilla_1.21.130 ddui]
      JSONUI[vanilla __brarchive ui]
      TEX[textures/ui + sounds/ui]
    end
    JAVA[MainActivity / FilePickerManager / Webview helpers]
  end

  COHTML --> HTML --> JS
  JSON --> JS
  CSS --> COHTML
  ASSETS --> COHTML
  JS <-->|window.engine / __commands__| FACETS
  ROUTER --> SCENE --> COHTML
  FACETS --> STORAGE --> FPI --> JAVA
  RPM --> OREUI --> JS
  RPM --> DDUI --> JS
  RPM --> JSONUI --> STORAGE
  TEX --> JSONUI
```

---

### 14. Dependensi

1. **Runtime UI:** CoHTML 2.2.8.1, React bundle, 4 HTML, CSS/atlas/font.
2. **Data:** 211 facet native, query `vanilla.*`, command groups.
3. **Navigasi:** `routes.json`, `core:router:*`, `OreUI::EntryPoints::*`.
4. **Lokalisasi:** `oreui/texts/*.lang`, `resources.arsc` untuk Android.
5. **Aset:** 1232 gambar/video, 2 atlas, 20 font.
6. **Legacy:** 23 namespace JSON UI + `MinecraftScreenModel`.
7. **Android:** `MainActivity`, SAF `OPEN_DOCUMENT_TREE`, JNI `nativeDirectoryPickResult`, izin `READ/WRITE_EXTERNAL_STORAGE` (WRITE maxSdk 32).
8. **Export:** `WorldStorageManagerFacet`, `WorldStorageHandler`, `WorldTemplateHandler`, `FileArchiver`, `FilePickerSettings`.

---

### 15. Batasan Resource Pack

- **TERBUKTI didukung:** teks `hbui.*`, tekstur/properti tema gameplay (`resourcePackOverrides`), DDUi gameplay, JSON UI lama (dengan tech stack JsonUI), suara/texture vanilla.
- **INDIKASI:** font override, pengaruh tema di Edit World.
- **TIDAK DITEMUKAN:** loader JS/HTML/CSS dari pack, pendaftaran route baru, penambahan tombol/komponen React, akses `__commands__` dari script pack.
- **TIDAK DIDUKUNG:** mengganti bundle `index-...js`, memanggil `exportWorld` dari resource pack.

---

### 16. Hal yang belum diketahui

1. Sumber file `editor-project.html` / `editor-menu.html` yang disebut `routes.json` tetapi tidak ada di APK.
2. Source C++ `_setupExportWorld`/`_exportWorld` (hanya symbol; `.so` tanpa `.symtab`).
3. Nilai numerik enum `ExportWorldResult`, `ExportWorldStatus`, `FileArchiver::ExportType`, `BuildPlatform`.
4. Arti bit `1` `ExportWorldFlags`.
5. Urutan pasti render DDUi vs React saat layar berganti.
6. Prioritas override antar resource pack.
7. Apakah native mengirim event `core:router:*` untuk deep-link (string tidak ditemukan di `.so`).
8. Perilaku runtime halaman export jika dibuka langsung tanpa state Edit World.

---

### 17. Kesimpulan teknis

1. Sistem UI 26.66.1 bukan satu sistem tunggal: **Ore UI (React/CoHTML)** adalah lapisan utama; **JSON UI/DDUi** masih hidup untuk layar terbatas; **Android View** hanya pembantu.
2. Semua perilaku penting (tombol, route, state, navigasi) berada di bundle JS dan facet native. Resource pack hanya menyuplai **data** (teks, tekstur, properti tema, definisi DDUi).
3. Ekspor World/Template sudah punya jalur native lengkap di Android, tetapi tombolnya digate oleh `cW(platform)` dan tidak bisa ditambahkan dari resource pack biasa.
4. Untuk pengembangan resource pack, target realistis adalah: terjemahan `hbui.*`, texture/theme override, dan DDUi gameplay. Untuk mengubah tombol atau menambah halaman, diperlukan akses ke bundle/view CoHTML atau lapisan native — di luar resource pack standar.
5. Sebelum implementasi, lakukan uji runtime terarah untuk butir 7–8 di Bagian 16.

> Dokumen ini hanya analisis statis. Tidak ada mod, resource pack, JavaScript implementasi, patch, atau perubahan APK yang dibuat.

---

# BAGIAN II — Riset Ore UI & Export World (termasuk Bab 12–13)

## Laporan Riset Mendalam — Minecraft Bedrock Android 26.66 (FILE GABUNGAN)

**Target:** `Minecraft_1.26.66.1.xapk` (version_name `1.26.66.1`, version_code `972606601`, target SDK 36, min SDK 32, package `com.mojang.minecraftpe`).
**Fokus:** Ore UI dan mekanisme Export World, serta hubungan keduanya dan kelayakan Resource Pack.

> **Catatan konsolidasi:** File ini menggabungkan dua dokumen sebelumnya:
> (1) `MINECRAFT_26.66_ORE_UI_EXPORT_RESEARCH.md` (Bagian 1–12: struktur Ore UI, Export World, analisis lanjutan),
> (2) `EXPORT_WORLD_MISSING_DEPENDENCIES_26.66.1.md` (Bagian 13: peta dependensi, loader, override, bridge, template, picker, inventaris, alternatif).
> Keduanya kini menjadi satu file. Koreksi `condition:!1` sudah diterapkan di Bagian 6.1, 10.5, dan 12.6.

> **Konvensi bukti**
> - **[FAKTA]** = terbukti langsung dari file di APK 26.66 (path, isi file, symbol native, atau DEX).
> - **[DUGAAN]** = interpretasi penulis yang konsisten dengan bukti tetapi bukan bukti langsung.
> - **[BELUM DIKETAHUI]** = tidak dapat dipastikan dari material statis yang tersedia.
>
> Analisis bersifat statis. Tidak ada APK/library yang diubah, di-patch, atau dijalankan. Nama file/symbol tidak dianggap otomatis sebagai bukti pemakaian; setiap klaim disertai penelusuran pemanggilan yang relevan.

---

### 1. Struktur Ore UI

#### 1.1 Audit APK (Fase 1)

**[FAKTA]** XAPK berisi 6 split:

| File | Ukuran | Peran |
|---|---|---|
| `com.mojang.minecraftpe.apk` | 24 MB | `classes.dex`–`classes4.dex`, `res/`, 28 `assets/` kecil, `resources.arsc` |
| `config.arm64_v8a.apk` | 104 MB | `lib/arm64-v8a/*.so` (9 library) |
| `config.en.apk`, `config.in.apk` | 57 KB, 41 KB | `resources.arsc` lokalisasi |
| `config.xhdpi.apk` | 101 KB | `res/` kepadatan tinggi |
| `install_pack.apk` | 899 MB | `assets/assets/**` — game data, ~13.132 file |

**[FAKTA]** Struktur `install_pack.apk → assets/assets/`:

```
gui/dist/hbui/                     <- bundle Ore UI (HTML/JS/CSS/font/atlas)
resource_packs/oreui/              <- resource pack teks UI
resource_packs/vanilla/            <- resource pack vanilla (termasuk __brarchive/ui/*.brarchive)
resource_packs/vanilla_1.26.66/    <- resource pack versi
resource_packs/script_ui/, persona/, platform_google/, ...
behavior_packs/, definitions/, renderer/, shaders/, store/, subdirs/, ...
```

**[FAKTA]** Tidak ada file `.js` UI di `assets/` base APK; yang ada adalah `braze-html-in-app-message-bridge.js` (Braze, bukan Ore UI). Seluruh UI game ada di `install_pack.apk/assets/assets/gui/dist/hbui/`.

#### 1.2 Apa itu Ore UI di versi ini

**[FAKTA]** Ore UI = aplikasi web React yang berjalan di dalam mesin **Coherent CoHTML / Gameface 2.2.8.1**, yang tertiaryermasuk di `libminecraftpe.so` (string: `Cohtml/2.2.8.1`, `COHTML library initialized!`, `class OreUI::View`, `OreUI::ViewsCoordinator`, `OreUI::FacetRegistry`, `OreUI::IFacetRegistry`).

**[FAKTA]** Mesin native mengikat objek C++ ke JavaScript melalui:
- `window.engine` dengan API `.on(event, cb)`, `.off(event, cb)`, `.trigger(event, ...args)`.
- Event bridge: `facet:request`, `facet:discard`, `facet:updated:<nama>`, `facet:error:<nama>`, `query:subscribe/<facet>`, `query:subscribed/<id>`, `query:updated/<id>`, `query:unsubscribe`.
- `window.__commands__[facet][method]` berisi callable native yang dibungkus (`Bu()` di bundle).

**[FAKTA]** Di bundle, `oi("vanilla.<nama>")` adalah hook React yang meminta facet ke native dan mengembalikan state + method. Terdapat **211 facet** yang direferensikan bundle `index-...js`, di antaranya:
`vanilla.worldOperations`, `vanilla.worldEditor`, `vanilla.worldPackages`, `vanilla.worldStartup`, `vanilla.worldTemplateList`, `vanilla.worldTransfer`, `vanilla.notifications`, `vanilla.options`, `vanilla.deviceInformation`, `vanilla.screenTechStack`, `vanilla.resourcePackOverrides`, `vanilla.resourcePacks`, dll.

**[FAKTA]** Nama facet tersebut juga ditemukan sebagai string di `libminecraftpe.so` (mis. `vanilla.worldOperations`, `vanilla.worldEditor`, `vanilla.screenTechStack`), sehingga hubungan JS↔native bukan sekadar naming.

**[FAKTA]** Sistem rendering: CoHTML menggambar view UI ke frame engine (`OreUI::Scene::render(ScreenContext&, FrameRenderObject const&)` — symbol demangled dari `libminecraftpe.so`). Aset visual: `menus-atlas-*.png`, `gameplay-atlas-*.png`, `atlas.json`, `menus-theme-*.css`, `gameplay-theme-*.css`, font `Minecraft-*`/`Noto*`.

**[FAKTA]** Sistem navigasi: `routes.json` menyediakan deklarasi route; router React (hook `_()`, `j()`) memetakan URL ke komponen. Contoh transition: `MainMenuRouteTransition`, `RouteSlideTransition`, `RouteInstantTransition`, `RouteNoTransition`. Mode: `overlay`, `multi-controller-input`, `gameplay-grid-gamepad`, `editor`, `overlay`, `grab-mouse`.

**[FAKTA]** Sistem terjemahan: hook `zu(namespace)` / `UM(namespace)` membangun kunci `hbui.<namespace>.<key>` dan menerjemahkan lewat context `Ki` (translate function dari native/teks pack). Kunci Export berada di resource pack `oreui/texts/en_US.lang`.

**[FAKTA]** Sistem tech stack: facet `vanilla.screenTechStack` dengan enum:
```
Scope:  PlayScreen="/play", EditWorldScreen="/edit-world"
Tech:   JsonUI=0, OreUI=1
```
Ada jalur "OptOut" yang memanggil `selectTechStackForScreen(iD.EditWorldScreen, cD.JsonUI)` → Edit World dapat dialihkan ke JsonUI lama. **[DUGAAN]** ini mekanisme kompatibilitas untuk resource pack lama, tetapi tidak ada bukti bahwa resource pack yang dapat memicu peralihan ini.

#### 1.3 Entry point dan bundle (Fase 2)

**[FAKTA]** Empat HTML entry point:

| HTML | Bundle JS | CSS | Scope (routes.json) |
|---|---|---|---|
| `index.html` | `index-196362d73210d5a80339.js` (2.464.403 B) | `index-8a62...css`, `menus-theme-...css`, `gameplay-theme-...css` | `in-game`, `out-of-game` |
| `gameplay.html` | `gameplay-6de8...js` (788.829 B) | `gameplay-2778...css` | `in-game` |
| `gameplay-react.html` | `gameplay-react-ab7e...js` (766.798 B) | `gameplay-react-ea9b...css` | `in-game` |
| `gameplay-solid.html` | `gameplay-solid-fc79...js` (120.487 B) | `gameplay-solid-2bd5...css` | `in-game`, `out-of-game` |

**[FAKTA]** `routes.json` mendefinisikan 125 route. Entry `index.html` memiliki route utama World/Edit:
- `/play/:tab/:id?/:type?`
- `/edit-world/:id/:tab/:worldTemplateId?`
- `/edit-world-thumbnail/:id`
- **`/export-world/:id/:type`** ← route Export World
- `/create-new-world/:tab/:worldTemplateId?`
- `/oreui-settings/:tab?/:sideEffect?/:id?`, `/storage/...`, dll.

**[FAKTA]** `routes.json` juga menyebut `/hbui/editor-project.html` (route `/editor`) dan `/hbui/editor-menu.html` (route `/editor-menu/...`), tetapi **file HTML tersebut tidak hadir** di `install_pack.apk` 26.66. **[BELUM DIKETAHUI]** apakah keduanya di-load dari sumber lain (streaming/server) atau sisa konfigurasi. Ini tidak memengaruhi alur Export World standar yang ada di `index-...js`.

**[FAKTA]** `resource_packs/oreui/` berisi:
```
manifest.json  (uuid fdcdb085-..., type "resources", min_engine_version 1.13.0)
contents.json  (hanya manifest, pack_icon, texts/*.lang)
texts/{bg_BG,cs_CZ,da_DK,de_DE,el_GR,en_GB,en_US,es_ES,es_MX,fi_FI,fr_CA,fr_FR,
       hu_HU,id_ID,it_IT,ja_JP,ko_KR,nb_NO,nl_NL,pl_PL,pt_BR,pt_PT,ru_RU,sk_SK,
       sv_SE,tr_TR,uk_UA,zh_CN,zh_TW}.lang
__brarchive/texts.brarchive
```
**[FAKTA]** Tidak ada `.js`, `.html`, `.json` UI, atau file logika lain di pack ini. Jadi oreui resource pack **hanya menyediakan terjemahan**, bukan implementasi UI.

#### 1.4 Komponen UI yang ditemukan (terkait World Settings / Edit World / Export)

Semua nama di bawah adalah identifier minified di `index-196362d73210d5a80339.js` (offset approximatif).

| Komponen / hook | Offset | Peran (bukti) |
|---|---|---|
| `XD = oi("vanilla.worldEditor")` | 628.9k | facet data editor dunia |
| `n_ = oi("vanilla.worldOperations")` | 629.4k | facet operasi dunia: `exportWorld`, `exportWorldAsTemplate`, `clearExportWorldResult`, state `exportWorldStatus`/`exportWorldResult` |
| `ci = oi("core.deviceInformation")` | 250.5k | platform device → dipakai gate tombol |
| `zD = ii(e=>e.isTrialAccount,[WD])` | 625.6k | akun trial → `disabled` tombol |
| `xe=oi("vanilla.notifications")` (alias `ZM`) | 614.0k | `queueSnackbar` notifikasi hasil |
| `Fwe` | ~2458k | komponen route `/edit-world/:id/:tab/:worldTemplateId?` |
| `QCe / XCe / KCe` | 1878k | layout Edit/Create New World + tab |
| `oSe / fSe` | 1809k | tab **General** World Settings |
| `iSe / pSe` | 1812k–1819k | panel **File management** + tombol `general-export-world-button` |
| `$Ce / VCe` | 1871k | tab **Debug** → "File management" + `debug-export-template-button` |
| `Wwe` | 1915.9k | **komponen route `/export-world/:id/:type`** (Export World flow) |
| `zwe` | 1918.6k | footer tombol Cancel / Export |
| `Pwe` | 1894.8k | modal "Saving" saat export berjalan |
| `Rwe` | 1897.0k | overlay global status (termasuk export) di Play/Edit World |
| `ywe` | 1892.3k | modal "Save changes / Discard changes" |
| `hwe()` | 1892.3k | hook baca `worldData.general` dari `vanilla.worldEditor` |
| `IEe()` | 1657.3k | hook baca `worldId` dari param route (`decodeURIComponent(e.id)`) |

#### 1.5 Struktur World Settings dan Edit World (Fase 2)

**[FAKTA]** `KCe` (DefaultTabs) merender tab: `general`, `experimental`, `cheats`, `advanced`, `multiplayer`, `resource-packs`, `behavior-packs`, dan `debug` (debug hanya bila `Fo(lM)` truthy).

**[FAKTA]** Tab General (`oSe/fSe`) menghitung:
```
c = context !== CREATE
E = Fo(ci)                       // deviceInformation
b = Fo(WD)                       // userAccount
P = k(e => cW(e.platform), [],[Fo(ci)])   // showExportButton
u = isTrialAccount               // dari zD
```
`pSe` merender tombol:
```
<Cg variant="secondary"
    onClick={onExportWorld}
    disabled={isTrialAccount}
    data-testid="general-export-world-button"
    label="hbui.CreateNewWorld.general.fileManagementExportWorldLabel" />
```
hanya jika `showExportButton === true`.

**[FAKTA]** Tab Debug (`VCe`) merender 2 tombol:
- "Clear player data" → `onClearPlayerData`
- "Export" → `onExportTemplate` dengan `data-testid="debug-export-template-button"`, label `hbui.EditWorld.exportWorldFlow.exportLabel`.
Juga digate oleh platform `cW` (`f = platform && context!==CREATE`).

**[FAKTA]** Di level EditWorld (`Fwe`), callback yang dikirim ke layout:
```
onExportWorld  = qe = (worldHasBeenModified ? modal B.show() : Ke())
onExportTemplate = Qe = (worldHasBeenModified ? modal z.show() : Ke(true))
Ke(templateFlag) => router.push(`/export-world/${worldId}/${templateFlag ? "template" : "regular"}`)
Xe / Ye => saveLocalWorld(worldId) → snackbar "saved" → Ke(templateFlag)
Je / Ze => loadWorld(worldId) → Ke(templateFlag)     // discarded changes
```
Artinya **perubahan dunia disimpan/dibuang dulu** sebelum masuk ke flow Export.

---

### 2. Lokasi file Ore UI (ringkasan)

| Kategori | Path di XAPK / APK |
|---|---|
| Bundle utama | `install_pack.apk → assets/assets/gui/dist/hbui/index.html`, `index-196362d73210d5a80339.js`, `index-8a62c541ed5f344be00f.css` |
| Bundle gameplay | `.../hbui/gameplay.html`, `gameplay-6de8e340eddced55490b.js`, `gameplay-react*.js`, `gameplay-solid*.js` |
| Route map | `.../hbui/routes.json`, `routes-react.json`, `routes-solid.json` |
| Tema/atlas | `.../hbui/menus-theme-ed1e9065b019d5f4427f.css`, `gameplay-theme-...css`, `menus-atlas-...png`, `atlas.json`, `fonts/*` |
| Terjemahan | `install_pack.apk → assets/assets/resource_packs/oreui/texts/*.lang`, `__brarchive/texts.brarchive` |
| Facet native | `config.arm64_v8a.apk → lib/arm64-v8a/libminecraftpe.so` |
| Bridge Java (file picker) | `classes.dex → com/mojang/minecraftpe/FilePickerManager.java`, `MainActivity.java` |
| JsonUI lama | `assets/assets/resource_packs/vanilla/__brarchive/ui/settings_sections.brarchive` → `world_section.json` |

---

### 3. Entry point dan bundle utama

**[FAKTA]** `index.html` memuat satu script:
```html
<script defer src="/hbui/index-196362d73210d5a80339.js"></script>
```
 CSS: `index-8a62...css`, `menus-theme-...css`, `gameplay-theme-...css`; body hanya `<div id="root">`.

**[FAKTA]** Bundle adalah webpack minified (IIFE `(()=>{var e={...}})`) berisi React +React DOM + router + sistem facet. Tidak ada source map di APK.

**[FAKTA]** `routes.json` adalah konfigurasi deklaratif yang dipakai engine/native untuk menentukan HTML mana yang menangani route dan transisi apa yang dipakai; bukan file yang diubah oleh resource pack.

---

### 4. Daftar komponen UI yang ditemukan

Selengkapnya ada pada §1.4. Tambahan komponen pendukung alur Export:

| Komponen | Offset | Fungsi |
|---|---|---|
| `B`, `z` (modals) | ~1913k | "Save changes before export world / template" |
| `Pwe` | 1894.8k | Modal `EditWorld.exportingWorldModal`: title "Saving", content "Please do not exit the game. Exiting might corrupt the world." |
| `Rwe` | 1897k | Saat `exportWorldStatus===Setup||Exporting` → `Pwe`; saat `SelectingFileDestination` → `$E.Overlay` (blokir input) |
| `Cg` | framework | Tombol UI dengan `inputLegend`, `narrationSuffix`, `variant`, `onClick` |
| `zW` | framework | Toggle/switch (Clear player data, Force hardcore, Export as template) |
| `aQ` | framework | Screen wrapper: `title`, `onBack`, `footer`, `gamepadAlias:"export-world-flow"`, `screenAnalyticsId:"ExportWorld"` |
| `Ud`, `AR`, `qp`, `SX`, `Qd`, `ng` | framework | Spacing, grid, scroll container, notice tint, text, heading |

---

### 5. Struktur World Settings dan Edit World

**[FAKTA]** Lihat §1.5. Ringkasnya: Edit World = layout 3 kolom (`XCe`), tab kiri `KCe`, panel General `oSe/fSe`, panel File management `pSe` di dalamnya. Tombol Export ada di dua tempat: General (file management) dan Debug tab.

**[FAKTA]** Kunci terjemahan terkait (dari `oreui/texts/en_US.lang`):
```
hbui.CreateNewWorld.general.fileManagementExportWorldLabel=Export world
hbui.CreateNewWorld.general.exportSettingsHeader=Export settings
hbui.EditWorld.exportWorldFlow.*                (header, buttons, toggle descriptions)
hbui.EditWorld.exportingWorldModal.title=Saving
hbui.EditWorld.exportingWorldModal.content=Please do not exit the game...
hbui.EditWorld.notificationToasts.exportedWorld=World exported successfully
hbui.EditWorld.notificationToasts.exportedTemplate=Template exported successfully
hbui.ExportWorld.error.incorrectWorldID.title=You can not export a world that does not exist
hbui.ExportWorld.error.unknownError.title=Something went wrong. Please try again later.
```

---

### 6. Lokasi implementasi Export World (Fase 3)

#### 6.1 Di UI (bundle JS)

**[FAKTA]** Enums (offset ~628.2k–629.4k):
```
qD (ExportWorldFlags):  None=0, ClearPlayerData=2, ForceHardcoreMode=4, All=-1
QD (ExportWorldResult): Ok=0, IncorrectWorldId=1, NoFile=2, ZipError=3,
                        PremiumContent=4, EditionMismatch=5, EditorMismatch=6,
                        ZipDepthError=7, UnknownError=8, Cancelled=9
ZD (ExportWorldStatus): Idle=0, Setup=1, SelectingFileDestination=2, Exporting=3
LD (ExportType):        Template="template", Regular="regular"
```

**[FAKTA]** Komponen `Wwe` (route `/export-world/:id/:type`) — logika inti:
```
worldId   = decodeURIComponent(route.id)
isRegular = route.type === LD.Regular
flags     = qD.None
if (clearPlayerData && !(isRegular && isHardcore)) flags |= qD.ClearPlayerData
if (forceHardcore)                                  flags |= qD.ForceHardcoreMode
if (exportAsTemplate) facet.exportWorldAsTemplate(worldId, flags)
else                  facet.exportWorld(worldId, flags)
```
(di bundle: `let l=qD.None; n&&(l|=qD.ClearPlayerData), a&&(l|=qD.ForceHardcoreMode), r?e.exportWorldAsTemplate(t,l):e.exportWorld(t,l)`)

**[FAKTA]** Reaksi terhadap hasil (`ee(...)`):
```
result = facet.exportWorldResult
if (result === QD.Ok) { queueSnackbar(isRegular ? exportedWorld : exportedTemplate); goBack() }
else if (result === QD.Cancelled) { facet.clearExportWorldResult() }
else { tampilkan error: IncorrectWorldId → "incorrectWorldID.title", selainnya → "unknownError.title" }
```

**[FAKTA]** Tombol/footer `zwe`:
```
Cancel  → clearExportWorldResult(); goBack()
Export  → callback di atas
label: isRegular ? "exportButtonLabel" : "exportTemplateButtonLabel"
```

**[FAKTA]** Kondisi tampilnya toggle di `Wwe`:
- "Clear player data" selalu tampil, tetapi deskripsi berubah bila hardcore: `clearPlayerDataDescription.alreadyInHardcoreMode`; nilai dihapus dari flags bila `isRegular && isHardcore` (`k((e,t)=>!t&&e, [], [u,h])`).
- "Force hardcore" dan "Export as template" dibungkus `re,{when:o,condition:!1}`. **Koreksi (verifikasi lanjutan):** `re=({when:e,children:t,condition:n=!0})=>p(e)===n?t:null` (offset ~148139) → `condition:!1` berarti render saat `when` **false**. Karena `o = (type===LD.Regular)`, kedua toggle tampil di route **template**, bukan dimatikan.

**[FAKTA]** Parameter yang dibutuhkan: `worldId` (string), `flags` (bitmask), dan secara implisit status/result dari facet `vanilla.worldOperations`.

#### 6.2 Di native (libminecraftpe.so)

**[FAKTA]** Symbol/type (demangled) yang terbukti ada:
```
OreUI::WorldStorageManagerFacet::exportWorld(std::string const&, World::ExportWorldFlags)
OreUI::WorldStorageManagerFacet::exportWorldAsTemplate(std::string const&, World::ExportWorldFlags)
OreUI::WorldStorageManagerFacet::exportWorldStatus         (properti read-only)
OreUI::WorldStorageManagerFacet::exportWorldResult          (optional<...>, read-only)
OreUI::WorldStorageManagerFacet::clearExportWorldResult()   (handler void())
World::WorldStorageHandler::_setupExportWorld(World::WorldID const&,
        FileArchiver::ExportType, World::ExportWorldFlags,
        std::function<void(World::IWorldStorageHandler::ExportWorldResult)>)
World::WorldStorageHandler::_exportWorld(World::WorldID const&,
        FileArchiver::ExportType,
        std::function<void(World::IWorldStorageHandler::ExportWorldResult)>)
```
**[FAKTA]** Callback `_exportWorld` menerima `shared_ptr<FilePickerSettings>`, `Core::Path const&`, `std::string const&` — artinya **pemilihan tujuan file** adalah bagian dari alur ekspor.

**[FAKTA]** `vanilla.worldOperations` adalah nama facet yang terdaftar di native (string di `libminecraftpe.so` dan dipakai `oi()` di JS).

#### 6.3 Lapisan Java / Android

**[FAKTA]** `com/mojang/minecraftpe/FilePickerManager.java` (classes3.dex):
```java
public static final int PICK_DIRECTORY_REQUEST_CODE = "PickDirectoryRequest".hashCode();
public static native void nativeDirectoryPickResult(String uri, String error);
public void pickDirectory(String prompt, String initialUri) {
    Intent i = new Intent("android.intent.action.OPEN_DOCUMENT_TREE");
    ... i.putExtra("android.provider.extra.PROMPT"/"INITIAL_URI", ...);
    mHandler.startPickerActivity(i, PICK_DIRECTORY_REQUEST_CODE);
}
```
`MainActivity implements FilePickerManagerHandler` → `startActivityForResult`, lalu `onActivityResult` meneruskan URI ke native.

**[FAKTA]** `MainActivity` memuat `libminecraftpe.so` lewat `System.loadLibrary("minecraftpe")`.

**[DUGAAN]** `SelectingFileDestination` sesuai dengan periode ketika `OPEN_DOCUMENT_TREE` ditampilkan; `Exporting` sesuai dengan proses zip/copy. Bukti tidak langsung: nama status + callback FilePickerSettings + overlay pemblokiran di UI.

#### 6.4 Pembatalan dan error

**[FAKTA]** UI menangani `QD.Cancelled` dengan `clearExportWorldResult()` (tanpa snackbar error). Error lain hanya dibedakan antara `IncorrectWorldId` dan "unknownError" — enums `NoFile`, `ZipError`, `PremiumContent`, `EditionMismatch`, `EditorMismatch`, `ZipDepthError` didefinisikan tetapi **tidak dipetakan ke pesan khusus** di komponen ini.

**[BELUM DIKETAHUI]** Apakah tombol Cancel pada file picker Android menghasilkan `Cancelled` secara konsisten; tidak ada kode sumber native yang tersedia, hanya typeinfo/lambda symbol.

---

### 7. Alur lengkap proses ekspor (Fase 4)

```mermaid
flowchart TD
    A[User buka daftar dunia: /play/:tab] --> B[User pilih world → Edit World]
    B --> C[Fwe: route /edit-world/:id/:tab]
    C --> D{QCe / KCe render tab}
    D -->|General| E[oSe → pSe: File management]
    E --> F{showExportButton = cW(platform)<br/>WIN32 / UWP_GDK_PC?}
    F -- Android/GOOGLE: false --> G[Tombol Export TIDAK dirender]
    F -- true & bukan trial --> H[Tombol general-export-world-button]
    D -->|Debug| I[VCe: debug-export-template-button<br/>juga digate cW]

    H --> J{worldHasBeenModified?}
    I --> J
    J -- ya --> K[Modal ywe: Save changes / Discard]
    K -- save --> L[Xe: saveLocalWorld(worldId) + snackbar]
    K -- discard --> M[Je: loadWorld(worldId)]
    J -- tidak --> N[Ke / Qe]
    L --> N
    M --> N
    N[router.push /export-world/id/template|regular] --> O[Wwe: ExportWorld flow]

    O --> P[baca worldId & type dari route<br/>baca flags & hardcore dari facet worldEditor]
    P --> Q[Render toggle: Clear player data<br/>footer zwe: Cancel / Export]
    Q --> R{Tombol Export ditekan}
    R -- Cancel --> S[clearExportWorldResult + goBack]
    R -- Export --> T{isRegular?}
    T -- regular --> U[facet vanilla.worldOperations<br/>.exportWorld(worldId, flags)]
    T -- template --> V[facet vanilla.worldOperations<br/>.exportWorldAsTemplate(worldId, flags)]

    U --> W[Native: OreUI::WorldStorageManagerFacet]
    V --> W
    W --> X[World::WorldStorageHandler::_setupExportWorld<br/>WorldID, FileArchiver::ExportType, flags, callback]
    X --> Y[Android: FilePickerManager.pickDirectory<br/>ACTION_OPEN_DOCUMENT_TREE → nativeDirectoryPickResult]
    Y --> Z[_exportWorld → zip/copy file]
    Z --> AA[callback ExportWorldResult → facet.exportWorldResult/status]
    AA --> AB[UI: Ok → snackbar + goBack<br/>Cancelled → clearResult<br/>error → noticeMerah]
    X -. status Setup/Exporting .-> AC[Global Rwe → modal Pwe 'Saving']
    Y -. SelectingFileDestination .-> AD[Global Rwe → Overlay blur]
```

#### Tabel file per tahap

| # | Tahap | File / komponen |
|---|---|---|
| 1 | Daftar dunia | `index-...js` route `/play/:tab/:id?/:type?` (`routes.json`) |
| 2 | Buka Edit World | `Fwe` → `QCe/XCe/KCe` |
| 3 | Tentukan tombol Export | `oSe/fSe/pSe` + `cW(platform)` + `zD` (trial) |
| 4 | Tekan Export | `qe`/`Qe` → `Ke()` → router |
| 5 | Simpan/buang perubahan | `Xe`/`Ye`/`Je`/`Ze` → `vanilla.worldEditor.saveLocalWorld/loadWorld` |
| 6 | Call facet | `Wwe` → `vanilla.worldOperations.exportWorld[AsTemplate]` |
| 7 | Proses native | `libminecraftpe.so`: `WorldStorageManagerFacet` → `WorldStorageHandler` → `FileArchiver` |
| 8 | Pilih tujuan (Android) | `FilePickerManager.java` + `MainActivity.java` |
| 9 | Hasil & status | `exportWorldResult` / `exportWorldStatus` → `Wwe`, `Rwe`, `Pwe`, `vanilla.notifications` |

---

### 8. Hubungan Ore UI dengan Export World (Fase 4)

**[FAKTA]** Rantai pemanggilan lengkaptersebut di atas: tombol di komponen React → router → komponen React lain → method facet native → engine C++ → callback hasil → React snackbar/modal.

**[FAKTA]** `Export World` **bukan** fitur resource pack: ia adalah kombinasi (a) komponen React di bundle `index-...js`, (b) method `vanilla.worldOperations` di native, (c) file picker Java di Android.

**[FAKTA]** Kedua lapisan UI dan native sama-sama mengetahui konsep `ExportWorldResult` (JS enum `QD` dan native type `World::IWorldStorageHandler::ExportWorldResult`). **[DUGAAN]** nilai numeriknya identik karena UI mencocokkan result langsung dengan enum JS, tetapi tabel nilai native tidak ditemukan dalam string biner (enum dikompilasi sebagai integer).

**[FAKTA]** Status `Setup`, `SelectingFileDestination`, `Exporting` juga dipakai oleh komponen global `Rwe` di luar halaman export, sehingga modal "Saving" muncul independen dari halaman.

---

### 9. Kelayakan modifikasi melalui Resource Pack (Fase 5)

#### 9.1 Apakah tombol Export bisa ditambahkan lewat Resource Pack?

**[FAKTA] TIDAK.** Tombol Export adalah elemen JSX di bundle `index-196362d73210d5a80339.js` (`pSe` dan `VCe`), bukan entitas JSON UI yang bisa didefinisikan ulang oleh resource pack. Resource pack `oreui` hanya berisi `manifest.json`, `contents.json`, dan `texts/*.lang`. Tidak ada file JS/HTML di dalamnya, dan resource pack tidak memiliki mekanisme untuk menimpa `/hbui/*.js` (path tersebut berada di `assets/assets/gui/dist/`, bukan di `resource_packs/`).

#### 9.2 Apakah Ore UI 26.66 bisa dimodifikasi via Resource Pack biasa?

**[FAKTA] Sebagian kecil saja.** Yang bisa diubah resource pack:
- **Teks/terjemahan** (`texts/*.lang`, kunci `hbui.*`) — mengubah label tombol, judul modal, pesan error.
- **Aset visual** (texture, font, warna tema) dalam batas yang diizinkan engine.
- Legacy JsonUI section (`__brarchive/ui/*.json`) **hanya untuk layar yang masih memakai JsonUI** (tech stack `JsonUI`), bukan untuk Ore UI.

**[FAKTA] Tidak bisa:** struktur komponen, syarat tampil tombol (logika `cW(platform)`), enum result, pemanggilan facet, atau route.

#### 9.3 Apakah fungsi Export World bisa dipanggil dari UI Resource Pack?

**[FAKTA] Tidak langsung.** `exportWorld`/`exportWorldAsTemplate` adalah method native yang diekspos ke CoHTML melalui `window.__commands__` / facet `vanilla.worldOperations`. Resource pack tidak memiliki JavaScript yang dijalankan di view Ore UI, sehingga tidak ada medium pemanggilan. **[DUGAAN]** Script behavior pack (Add-On) juga tidak akan membantu karena tidak ada API event `exportWorld` yang diekspos ke script API (tidak ditemukan bukti nama tersebut di script API docs/strings yang relevan).

#### 9.4 Batasan akses API

**[FAKTA]** Gate utama ada di tiga lapis:
1. **UI:** `showExportButton = cW(platform)` → hanya `WIN32` / `UWP_GDK_PC`. Di Android (`GOOGLE`) nilainya false. Juga `disabled` saat akun trial.
2. **Legacy JsonUI:** `ignored:"(($pocket_edition or $export_disabled or not $file_picking_supported) and not $education_edition)"`.
3. **Native/engine:** `FileArchiver::ExportType` + `FilePickerSettings` — butuh dukungan file picking platform.

**[FAKTA]** Jadi ini bukan sekadar "tombol disembunyikan", melainkan kombinasi platform + kemampuan file picking + flag `$export_disabled`.

#### 9.5 Mana di bundle UI, mana di native engine?

| Bagian | Lokasi |
|---|---|
| Definisi tombol, label, toggle, modal, route | Bundle React `index-...js` |
| Enumerate flags/result/status (nilai JS) | Bundle React |
| Terjemahan kunci `hbui.*` | `resource_packs/oreui/texts/*.lang` |
| Facet `exportWorld`, `exportWorldAsTemplate`, state | `libminecraftpe.so` (`OreUI::WorldStorageManagerFacet`) |
| Ekspor file, zip, `FileArchiver::ExportType` | `libminecraftpe.so` (`World::WorldStorageHandler`) |
| Pemilih folder Android | `classes3.dex` (`FilePickerManager`) + `MainActivity` |
| Render UI | `libminecraftpe.so` (CoHTML/Gameface) |

#### 9.6 Penyebab paling mungkin Resource Pack lama tidak menampilkan tombol Export di 26.66

**[FAKTA — kesimpulan berurutan]**
1. Di 26.66, Edit World default-nya adalah **Ore UI** (React), bukan JsonUI lama. Facet `vanilla.screenTechStack` mengontrol peralihan ke `JsonUI`, dan itu adalah pengaturan engine/user, bukan isi resource pack.
2. Resource pack lama biasanya mengubah `ui/*.json` (mis. `world_section.json`); pada 26.66 file tersebut tidak berada sebagai `ui/` biasa melainkan ter-archive di `__brarchive/ui/settings_sections.brarchive`, dan dipakai hanya bila layar berada di tech stack JsonUI.
3. Bahkan di JsonUI, tombol `export_world_button` memiliki `ignored` yang memblokirnya pada Pocket Edition / tanpa file-picking support / saat `$export_disabled`.
4. Di Ore UI, tombolnya dihapus dari render karena `cW(platform)` bernilai false untuk Android.
5. Resource pack tidak bisa mengubah poin 1–4 karena tidak memuat JS dan tidak punya hook ke facet.

**[DUGAAN]** Alasan desain: ekspor world membutuhkan dialog "pilih folder tujuan" yang stabil; di Android jalur SAF lebih kompleks, sehingga Mojang membatasi tombol ke desktop/UWP. Ini konsisten dengan `FilePickerManager.java` dan `$file_picking_supported`, tetapi motif internal tidak dapat dibuktikan dari APK.

**[BELUM DIKETAHUI]** Apakah ada build experimental/beta atau education edition 26.66 yang mengaktifkan tombol di Android (JsonUI memiliki pengecualian `$education_edition`, Ore UI tidak terlihat memiliki pengecualian serupa pada kode yang dianalisis).

---

### 10. Batasan dan hal yang belum diketahui

1. **[BELUM DIKETAHUI]** Implementasi C++ `_setupExportWorld` / `_exportWorld` secara source-level; hanya typeinfo/lambda symbol yang tersedia (`libminecraftpe.so` tidak memiliki `.symtab`, hanya `.dynsym`). Disassembly penuh tidak dilakukan karena tidak diperlukan untuk menjawab pertanyaan dan berisiko besar.
2. **[BELUM DIKETAHUI]** Nilai numerik native `ExportWorldResult` dan `ExportWorldStatus`; JS enum diketahui, tetapi tabel korespondensi native tidak muncul sebagai string.
3. **[BELUM DIKETAHUI]** Apakah `exportWorldStatus=Setup` di-set sebelum atau sesudah file picker; urutan pastinya tidak terbaca dari JS.
4. **[BELUM DIKETAHUI]** Tujuan `routes.json` yang mereferensikan `/hbui/editor-project.html` dan `/hbui/editor-menu.html` (file tidak ada di APK).
5. **[TERKOREKSI]** Toggle "Export as template" tidak dinonaktifkan; `condition:!1` adalah render-terbalik (lihat §6.1 dan §12.6 yang telah dikoreksi).
6. **[BELUM DIKETAHUI]** Perilaku tepat saat user membatalkan `OPEN_DOCUMENT_TREE` di Android — apakah `exportWorldResult=Cancelled` selalu dikirim.
7. **[BELUM DIKETAHUI]** Apakah deep-link langsung ke `/export-world/<id>/regular` akan menampilkan halaman di Android (route terdaftar, tetapi tidak ada tombol yang menuju ke sana di Android).
8. Analisis **statis**; tidak ada runtime instrumentation, jadi dugaan tentang perilaku runtime diberi label jelas.

---

### 11. Kesimpulan dan rekomendasi teknis

#### Kesimpulan

1. **Ore UI 26.66** adalah aplikasi React yang dijalankan oleh CoHTML/Gameface di dalam `libminecraftpe.so`, dengan 4 entry HTML, 125 route, dan ~211 facet native. UI utama ada di `index-196362d73210d5a80339.js`.
2. **Export World** diimplementasikan sebagai:
   - tombol di komponen `pSe` (General) dan `VCe` (Debug),
   - route `/export-world/:id/:type` → komponen `Wwe`,
   - method `vanilla.worldOperations.exportWorld` / `exportWorldAsTemplate` → `OreUI::WorldStorageManagerFacet` → `World::WorldStorageHandler::_setupExportWorld/_exportWorld`,
   - file picker Android via `FilePickerManager.java`,
   - umpan balik hasil via `exportWorldResult` / `exportWorldStatus` dan snackbar/modal.
3. **Tombol Export tidak tampil di Android** bukan karena resource pack, melainkan karena `showExportButton` dihitung dari platform (`WIN32`/`UWP_GDK_PC` saja) dan karena engine versi 26.66 memakai Ore UI yang tidak menimpa JsonUI lama.
4. **Resource pack tidak dapat menambahkan tombol Export atau memanggil API export.** Ia hanya dapat mengubah teks (`hbui.*`) dan aset visual. Fungsi export berada di bundle UI + native engine, di luar jangkauan resource pack.
5. Penyebab paling mungkin resource pack lama "hilang tombol Export": peralihan layar ke Ore UI + gate platform Android + (di JsonUI) condition `$pocket_edition`/`$file_picking_supported`.

#### Rekomendasi teknis

| Tujuan | Rekomendasi |
|---|---|
| Mengubah label/tampilan tombol Export | Edit `texts/*.lang` pada resource pack override (kunci `hbui.EditWorld.exportWorldFlow.*`, `hbui.CreateNewWorld.general.fileManagementExportWorldLabel`). Ini satu-satunya jalur aman via resource pack. |
| Menampilkan tombol Export di Android | **Tidak possible via resource pack.** Perlu integrasi di luar resource pack (mis. patch/build engine, modifikasi bundle UI, atau API resmi jika tersedia). Sesuai aturan riset ini, tidak dilakukan. |
| Menelusuri lebih lanjut | Jika diperlukan, lakukan dekompilasi/disassembly `_setupExportWorld` dengan debugger pada build yang diizinkan, atau bandingkan dengan APK versi desktop/UWP untuk melihat cabang platform. |
| Menghindari asumsi | Jangan menyimpulkan "fungsi ada" hanya dari nama file/symbol; selalu cek pemanggilnya seperti yang dilakukan di laporan ini. |

---

#### Lampiran: bukti kunci (path + offset pada bundle minified)

| Klaim | Bukti |
|---|---|
| `exportWorldAsTemplate` dipanggil | `index-...js` @1916268 |
| Enums flag/result/status | @629190 (`ClearPlayerData`), @629356 (`QD`), @629014 (`ZD`) |
| Route export | `routes.json` `"route":"/export-world/:id/:type"`; `index-...js` @2460667 |
| Komponen halaman export | `index-...js` @1915907 (`Wwe`) |
| Gate platform tombol | `index-...js` @667494 (`cW=e=>e===Ft.WIN32||e===Ft.UWP_GDK_PC`) |
| Tombol general | @1817925 (`data-testid":"general-export-world-button"`) |
| Modal Saving | @1894797 (`Pwe`) |
| Status global | @1897444 (`Rwe`) |
| Facet native | `libminecraftpe.so` string `vanilla.worldOperations`; symbol `OreUI::WorldStorageManagerFacet...exportWorld` |
| File picker | `FilePickerManager.java`: `ACTION_OPEN_DOCUMENT_TREE`, `nativeDirectoryPickResult` |
| JsonUI lama | `settings_sections.brarchive → world_section.json`: `export_world_button` + `ignored` |
| Tech stack | `index-...js` @621006 (`JsonUI=0, OreUI=1`, `EditWorldScreen="/edit-world"`) |

*Laporan dibuat dari analisis statis terhadap `Minecraft_1.26.66.1.xapk`. Tidak ada modifikasi APK atau library native.*

---

## Bagian 12 — Analisis lanjutan (tindak lanjut)

Bagian ini menindaklanjuti item **[BELUM DIKETAHUI]** dan memperdalam mekanisme yang sudah ditemukan. Seluruh bukti tetap berasal dari APK 26.66 yang sama.

### 12.1 Arsitektur native Ore UI lebih terperinci

**[FAKTA]** `libminecraftpe.so` menyimpan path sumber C++ berikut (string biner):
```
.../client/gui/oreui/OreUILibrary.cpp
.../client/gui/oreui/OreUIScene.cpp
.../client/gui/oreui/binding/facets/vanilla/OreUIWorldEditorFacet.cpp
.../client/gui/oreui/binding/facets/vanilla/OreUIWorldPackagesFacet.cpp
.../client/gui/oreui/binding/commands/menus/realms/OreUIRealms*CommandGroup.cpp
.../client/gui/oreui/binding/queries/menus/... (layout, realms, social, pre-start)
```
**[FAKTA]** String `resource_packs/oreui` juga ada di native → path pack teks UI memang dimuat oleh engine, bukan oleh bundle JS.

**[FAKTA]** Type/class native terkait: `OreUI::FacetRegistry`, `OreUI::IFacetRegistry`, `OreUI::View`, `OreUI::IView`, `OreUI::ViewsCoordinator`, `OreUI::Scene`, `OreUI::ScreenTechStackFacet`, `OreUI::WorldStorageManagerFacet`.

**[DUGAAN]** `OreUILibrary.cpp` mendaftarkan facet/command/query, `OreUIScene.cpp` mengelola siklus hidup view; ini konsisten dengan nama file dan type yang ada, tetapi isi source tidak tersedia.

### 12.2 Facet `screenTechStack` — API lengkap

**[FAKTA]** Dua method native terikat ke CoHTML (demangled):
```
cohtml::EventHandler<ui::TechStack (OreUI::ScreenTechStackFacet::*)
      (std::string const&) const>                    // getter
cohtml::EventHandler<void (OreUI::ScreenTechStackFacet::*)
      (std::string const&, ui::TechStack)>            // selectTechStackForScreen
```
**[FAKTA]** `WorldTemplatesScreenController` dibangun dengan `ui::ScreenTechStackSelector` (4 lambda constructor). Jadi pemilihan stack terjadi juga di sisi controller native, tidak hanya dipicu UI.

**[FAKTA]** Di JS, enum: scope `PlayScreen="/play"`, `EditWorldScreen="/edit-world"`; tech `JsonUI=0`, `OreUI=1`; pemanggilan:
```
a({button:"OptOut",screen:"Play"});    selectTechStackForScreen(PlayScreen, JsonUI); replace("/play/...")
E({button:"OptOut",screen:"EditWorld"}); closeWorld(id); selectTechStackForScreen(EditWorldScreen, JsonUI)
```

### 12.3 Tombol "Go back to old design" ternyata tidak dirender di build ini

**[FAKTA]** Di `oreui/texts/en_US.lang` ada tiga kunci:
```
hbui.CreateNewWorld.general.optOutButton=Go back to old design
hbui.EditRealmWorld.optOutButton=Go back to old design
hbui.PlayScreen.optOutButton=Go back to old UI
```
**[FAKTA]** String `optOutButton` **tidak ditemukan** di keempat bundle JS (`index`, `gameplay`, `gameplay-react`, `gameplay-solid`) maupun di string native. Prop `onOptOut` memang diteruskan dari `Fwe` → `QCe` → `KCe` → `fSe` → `oSe`, tetapi tidak ada pemakaian `onClick`/label yang merender tombol tersebut pada komponen yang ditelusuri.

**[FAKTA]** Modal konfirmasi `cwe` dengan namespace `CreateNewWorld.optBackModal` memang ada dan dipakai di EditWorld (`re,{when:V.isVisible}, cwe.Component`), dengan callback `Me` yang melakukan `closeWorld` + `selectTechStackForScreen(EditWorldScreen, JsonUI)`. Namun **trigger yang menampilkan `V` tidak ditemukan** di bundle.

**[KESIMPULAN FAKTA]** Pada build 26.66 ini, jalur perpindahan ke JsonUI tersedia di level facet/native, tetapi tidak ada tombol UI yang terlihat memicunya di bundle yang dikirim. **[DUGAAN]** Ini sisa kode/fitur yang dinonaktifkan atau dikontrol oleh flag native yang tidak terekspos.

**[IMPLIKASI]** Menjawab pertanyaan resource pack lama: selain Ore UI jadi default, tombol untuk kembali ke UI lama juga tidak tersedia di UI standar 26.66 — sehingga resource pack lama tidak punya jalur pamungkas untuk memakai JsonUI lagi.

### 12.4 Dua jalur export di native (Ore UI vs legacy)

**[FAKTA]** Selain jalur OreUI (`WorldStorageManagerFacet::exportWorld[AsTemplate]` → `WorldStorageHandler`), `libminecraftpe.so` juga berisi jalur legacy yang dipakai layar JsonUI:
```
MinecraftScreenModel::generateFilePickerSettingsForExport(std::string const&,
        std::string const&, FileArchiver::ExportType)
MinecraftScreenModel::generateFilePickerSettingsForExport()
World::WorldTemplateHandler::_generateFilePickerSettingsForExport(std::string const&,
        std::string const&, FileArchiver::ExportType)
TemplateExportScreenController::_pickTemplateImage()
TemplateExportScreenController::_pickTemplateLocalization()
```
dan callback lambda `FileArchiver::Result&` yang sama seperti jalur Ore UI.

**[FAKTA]** Jalur legacy ini terkait dengan `WorldTemplatesScreenController` dan `ui::ScreenTechStackSelector` (lihat §12.2).

**[KESIMPULAN]** Export World sebenarnya diimplementasikan **dua kali** di engine: jalur Ore UI (facet) dan jalur legacy JsonUI (screen model/controller). Keduanya berujung pada `FileArchiver`/`FilePickerSettings` yang sama. Ini menjelaskan mengapa resource pack lama yang mengubah JsonUI `world_section.json` dulu bisa menampilkan/menyembunyikan tombol Export: ia berada di jalur legacy, sedangkan 26.66 mengarahkan Edit World ke jalur Ore UI.

### 12.5 JNI file picker — bukti langsung

**[FAKTA]** Symbol export JNI di `libminecraftpe.so`:
```
Java_com_mojang_minecraftpe_FilePickerManager_nativeDirectoryPickResult
```
**[FAKTA]** Native juga berisi:
```
Bedrock::FilePickerManager, Bedrock::FilePickerManagerImpl,
Bedrock::FilePickerManager::DirectoryPickerResult,
.../src/common/util/SystemFilePicker.cpp
```
**[FAKTA]** Di Java (`FilePickerManager.java`), `onActivityResult` memanggil `nativeDirectoryPickResult(uri, "")` untuk `RESULT_OK` atau `nativeDirectoryPickResult("", "No directory selected")` untuk gagal.

**[KESIMPULAN]** Rantai Android lengkap terbukti: `facet.exportWorld` → native `WorldStorageHandler::_setupExportWorld` → `Bedrock::FilePickerManager` → JNI `pickDirectory` → `MainActivity.startPickerActivity(OPEN_DOCUMENT_TREE)` → `FilePickerManager.onActivityResult` → JNI `nativeDirectoryPickResult` → callback `ExportWorldResult` → UI.

### 12.6 Koreksi: pola `condition:!1` = render-terbalik, bukan fitur dimatikan

**[FAKTA]** Definisi komponen di bundle (offset ~148139):
```js
re = ({when:e, children:t, condition:n=!0}) => p(e) === n ? t : null
```
Artinya `condition:!1` (=false) merender `children` **ketika `when` bernilai false**, bukan mematikan fitur. Pola ini muncul 114× di bundle, berpasangan dengan `re,{when:X}` (render saat X true) — misalnya dua gambar alternatif untuk kondisi true/false.

**[KOREKSI]** Klaim sebelumnya bahwa toggle "Force hardcore" dan "Export as template" dinonaktifkan adalah **keliru**: keduanya dirender pada route template (`o=false`, karena `o = type===LD.Regular`). Export as Template tetap tersedia sebagai fungsi.

### 12.7 File HTML Editor tidak ada di XAPK

**[FAKTA]** Tidak ada `editor-project.html` / `editor-menu.html` di enam split APK (pencarian eksplisit). `routes.json` tetap menyebut keduanya.
**[FAKTA]** Satu-satunya kemunculan `editor-project` di JS adalah label `Realms.RealmsHub.SavesScreen.OptionsMenu.downloadEditorProject` (opsi unduh project Editor), bukan halaman UI Editor itu sendiri.
**[KESIMPULAN]** Bundle Editor tidak dikirim di XAPK yang dianalisis; ini di luar cakupan alur Export World standar dan tidak mengubah temuan utama.

### 12.8 Aset random di base APK bukan Ore UI

**[FAKTA]** 20 file `assets/<16 karakter acak>` di base APK memiliki magic `00 49 41 50` (`IAP`), bukan JS/zip/HTML. Ukuran 122–339 KB. **[KESIMPULAN]** Ini bukan bundle Ore UI; seluruh UI ada di `install_pack.apk`.

### 12.9 Telemetry export

**[FAKTA]** `ZipAndExportWorld` dan `WorldExported` muncul di `libminecraftpe.so` di tengah kumpulan kunci telemetry lain (`ShareButtonPressed`, `ChunkProfilerCapture`, dll.). **[DUGAAN]** keduanya adalah nama event telemetry yang dipicu saat ekspor; tidak ada bukti source-level lebih lanjut.

### 12.10 Batasan tambahan

- **[BELUM DIKETAHUI]** Nilai numerik enum native `ExportWorldResult`/`ExportWorldStatus` tetap tidak bisa dipastikan: `libminecraftpe.so` tidak punya `.symtab` (hanya `.dynsym`), dan percobaan `objdump -d` penuh melebihi 10 menit tanpa hasil. Tidak ada disassembler interaktif (radare2/Ghidra) atau modul Capstone di lingkungan ini.
- **[BELUM DIKETAHUI]** Apakah flag bit `1` dari `World::ExportWorldFlags` (JS `qD` hanya mendefinisikan 0, 2, 4, -1) memiliki arti; tidak ada nama enum tersebut dalam string biner.
- **[BELUM DIKETAHUI]** Urutan persis pengiriman `ExportWorldStatus` sebelum/sesudah file picker; bukti tidak langsung hanya dari callback `FilePickerSettings`.

### 12.11 Revisi kecil pada kesimpulan

Temuan baru ini **memperkuat** kesimpulan Bagian 9 dan 11 tanpa mengubahnya:

1. Resource pack tetap tidak bisa menambah/menampilkan tombol Export; sekarang ada bukti tambahan bahwa jalur alternatif ("kembali ke UI lama") juga tidak punya tombol aktif di bundle 26.66.
2. Alasan resource pack lama gagal bukan hanya "Ore UI menggantikan JsonUI", tetapi juga karena **dua jalur export native berbeda** dan UI 26.66 mengarah ke jalur facet OreUI yang platform-gated.
3. Rantai Android kini terbukti sampai ke symbol JNI `Java_com_mojang_minecraftpe_FilePickerManager_nativeDirectoryPickResult`, bukan hanya dari kode Java saja.

---

## BAGIAN 13 — Investigasi Dependensi Export World (mantan `EXPORT_WORLD_MISSING_DEPENDENCIES_26.66.1.md`)

**Target:** `Minecraft_1.26.66.1.xapk` (`com.mojang.minecraftpe`, version_code `972606601`).
**Dasar:** `MINECRAFT_26.66_ORE_UI_EXPORT_RESEARCH.md` + investigasi baru pada loader, override, bridge, dan jalur template.
**Batasan:** analisis statis saja. Tidak ada mod, resource pack, JavaScript, patch, instalasi, atau perubahan file produksi yang dibuat.

**Konvensi bukti:** `[FAKTA]` langsung dari APK; `[DUGAAN]` interpretasi; `[BELUM DIKETAHUI]` tidak terbukti; `[BUTUH RUNTIME]` hanya bisa dipastikan dengan menjalankan game. Status komponen memakai label yang diminta pengguna.

---

#### 13.1. Ringkasan

1. **Resource Pack loader berada di native**, bukan Java. Tidak ditemukan kelas Java `ResourcePackManager`/`ResourcePackRepository` di DEX. Engine memakai `ResourcePackManager`, `IResourcePackRepository`, `ExternalContentManager`, `ResourceLoadManager`, `PackManifestFactory`.
2. **Tidak ditemukan mekanisme Resource Pack untuk memuat `.js`, `.html`, atau `.css` tambahan.** Tidak ada file JS/HTML di dalam `resource_packs/` mana pun; yang ada hanyalah `texts/*.lang`, `__brarchive/texts.brarchive`, dan `__brarchive/ddui/*.brarchive`.
3. **`vanilla.resourcePackOverrides` bukan pengganti bundle.** Facet ini hanya menyalurkan `FacetDefinitionData` berisi `propertyData` (nama+nilai properti) dan `textureData` (identifier+path) untuk **theme kontrol gameplay yang sudah ada**. Tidak ada jalur ke JS/HTML/route.
4. **Ore UI dimuat dari `/hbui/*.html`** oleh CoHTML (`ViewImpl::LoadURL`, `ViewLoader::LoadHTML`), dengan URL hardcoded di native (`/hbui/index.html`, `/hbui/gameplay*.html`, `/hbui/assets`, `/hbui/fonts`) dan `routes*.json`.
5. **Route didaftarkan di dua lapis:** `routes.json` (JS router) dan `OreUI::EntryPoints::*` + `RouteMatcher` (native). Tidak ada `EntryPoints::ExportWorld`; route `/export-world/:id/:type` adalah route JS generik.
6. **Export World dan Export as Template tersedia di native** lewat `OreUI::WorldStorageManagerFacet::exportWorld/exportWorldAsTemplate` → `World::WorldStorageHandler::_setupExportWorld/_exportWorld` → `FileArchiver` → `Bedrock::FilePickerManager` → JNI → Android SAF.
7. **Koreksi penting:** `condition:!1` adalah **render-terbalik** (`re=({when,children,condition=!0})=>p(when)===condition?children:null`), bukan fitur yang dimatikan. Toggle "Force hardcore" dan "Export as template" justru tampil di **route template**.
8. **Kesimpulan awal:** Resource Pack biasa **tidak cukup** untuk menambahkan tombol Export maupun halaman baru. Jalur yang benar-benar ada hanyalah: terjemahan `hbui.*`, override warna/texture kontrol gameplay, dan DDUi untuk layar gameplay data-driven.

---

#### 13.2. Struktur APK

| Split | Isi relevan | Status |
|---|---|---|
| `com.mojang.minecraftpe.apk` | `classes.dex`–`classes4.dex`, `AndroidManifest.xml`, 20 aset `assets/<acak>` berformat `IAP` (`00 49 41 50`) | [TERSEDIA] |
| `config.arm64_v8a.apk` | `lib/arm64-v8a/libminecraftpe.so` (327 MB), 9 `.so` | [TERSEDIA] |
| `config.en.apk`, `config.in.apk`, `config.xhdpi.apk` | `resources.arsc`, `res/` | [TERSEDIA] |
| `install_pack.apk` | `assets/assets/gui/dist/hbui/`, `assets/assets/resource_packs/**`, `behavior_packs/`, `definitions/` | [TERSEDIA] |

Path inti:
```
install_pack.apk/assets/assets/gui/dist/hbui/
  index.html
  index-196362d73210d5a80339.js
  gameplay.html / gameplay-react.html / gameplay-solid.html
  routes.json / routes-react.json / routes-solid.json
install_pack.apk/assets/assets/resource_packs/
  oreui/          -> manifest.json, contents.json, texts/*.lang, __brarchive/texts.brarchive
  script_ui/      -> manifest.json, contents.json, __brarchive/ddui/root.brarchive
  vanilla_1.21.130/ -> __brarchive/ddui/root.brarchive
  vanilla/        -> __brarchive/ui/settings_sections.brarchive (JsonUI lama)
config.arm64_v8a.apk/lib/arm64-v8a/libminecraftpe.so
```

---

#### 13.3. Resource Pack loader

##### 3.1 Bukti loader

**[FAKTA]** Di `libminecraftpe.so` (string/symbol demangled):
```
ResourcePackManager
IResourcePackRepository
ExternalContentManager(LevelLoader, IResourcePackRepository, ResourcePackManager,
                       WorldTemplateManager, PackManifestFactory, IContentKeyProvider,
                       SkinRepository, PersonaRepository, PackSourceFactory, ResourceLoadManager)
ResourceLoadManager
PackManifestFactory
resource_packs/oreui
```
**[FAKTA]** Pencarian di `jadx_out/sources` tidak menemukan satu pun kelas Java dengan nama `ResourcePackManager`, `ResourcePackRepository`, `ResourcePackLoader`, atau `PackManifestFactory`. Jadi loader ada di native C++, bukan DEX.

**[FAKTA]** `OreUI::RouterConfigurationFactory::createRouterConfiguration` menerima `ResourcePackManager&`, `IFileAccess`, `Core::FileSystem`, `Core::Path`, dan `ui::ScreenTechStackSelector` — artinya konfigurasi router/navigasi Ore UI dibangun dengan melibatkan resource pack manager (untuk data/override), bukan untuk memuat kode UI.

##### 3.2 Apa yang bisa dimuat Resource Pack

**[FAKTA]** Inventory seluruh path di `assets/assets/resource_packs/**` yang berakhir `.js`, `.html`, atau `.css`: **tidak ada**. Satu-satunya file non-gambar non-json yang relevan:
- `texts/*.lang` + `__brarchive/texts.brarchive` → terjemahan.
- `__brarchive/ddui/root.brarchive` → definisi UI data-driven (JSON).
- `__brarchive/ui/settings_sections.brarchive` → JsonUI lama.

**[FAKTA]** Format arsip `__brarchive` diawali magic `7d 27 25 b1 a0 52 70 26`, diikuti jumlah entri, lalu nama file dan konten JSON yang dapat dibaca langsung. Contoh isi `script_ui/__brarchive/ddui/root.brarchive`:
```json
{"format_version":"1.21.130","minecraft:ui-root":{
  "description":{"identifier":"minecraft:custom_form"},
  "attribs":{"root_point":"minecraft:screen"},
  "layout":{...}}}
```
(entri lain: `minecraft:message_box`, dan di `vanilla_1.21.130`: `barrel_screen`, `chest_screen`, `copper_chest_screen`, `default_chest_screen`, `ender_chest_screen`, `shulker_box_screen`).

**[KESIMPULAN FAKTA]** Resource Pack dapat menyediakan **data UI (JSON DDUi)**, **terjemahan**, **texture**, dan **properti tema** — tetapi **tidak ada bukti** ia dapat menyediakan JavaScript, HTML, CSS, atau route Ore UI baru. Status: **[TIDAK DIDUKUNG]** untuk kode/HTML/route; **[TERSEDIA TAPI TERBATAS]** untuk data UI.

---

#### 13.4. JavaScript loader

##### 4.1 Entry point

**[FAKTA]** `install_pack.apk/assets/assets/gui/dist/hbui/index.html`:
```html
<script defer src="/hbui/index-196362d73210d5a80339.js"></script>
<link href="/hbui/index-8a62c541ed5f344be00f.css" rel="stylesheet">
<link href="/hbui/menus-theme-ed1e9065b019d5f4427f.css" rel="stylesheet">
<link href="/hbui/gameplay-theme-922e7c15cd35326d4a6a.css" rel="stylesheet">
<body><div id="root"></div></body>
```
Bundle lain: `gameplay-6de8...js`, `gameplay-react-ab7e...js`, `gameplay-solid-fc79...js` dengan HTML masing-masing.

##### 4.2 Loader native

**[FAKTA]** String path di `libminecraftpe.so`: `/hbui/index.html`, `/hbui/gameplay.html`, `/hbui/gameplay-react.html`, `/hbui/gameplay-solid.html`, `/hbui/assets`, `/hbui/fonts`, `routes.json`, `routes-react.json`, `routes-solid.json`.

**[FAKTA]** Symbol CoHTML (demangled):
```
cohtml::ViewImpl::LoadURL(char const*)
cohtml::ViewImpl::LoadURLImpl(char const*, bool)
cohtml::ViewLoader::LoadHTML(CoURL const&, ...)
cohtml::SystemLoader::LoadHTML(...)
cohtml::ViewImpl::ExecuteScript(char const*)
cohtml::ViewImpl::AddInitialScript(char const*)
OreUI::_loadImage(Gameface::ResourceRequest const&, Core::Path const&, IFileAccess&,
                  Gameface::ResourceResponse&, Gameface::TemporaryTextureHolder&)
OreUI::defaultOnResourceRequest(...)
```
**[FAKTA]** `ViewImpl::ExecuteScript` dan `AddInitialScript` ada di engine CoHTML, tetapi **tidak ada bukti** resource pack dapat memanggilnya. Keduanya adalah API internal C++.

**[KESIMPULAN]** JavaScript yang berjalan di Ore UI hanyalah bundle yang dirujuk HTML bawaan. Tidak ditemukan jalur `resource_packs/<pack>/...js → CoHTML view`. Status: **[TIDAK DIDUKUNG]** untuk JS dari resource pack. **[BUTUH RUNTIME]** untuk memastikan tidak ada mekanisme undocumented.

---

#### 13.5. Ore UI

##### 5.1 Sistem route

**[FAKTA]** `routes.json` = 125 route; contoh: `/play/:tab/:id?/:type?`, `/edit-world/:id/:tab/:worldTemplateId?`, `/export-world/:id/:type`, `/create-new-world/:tab/:worldTemplateId?`.

**[FAKTA]** Di native ada `OreUI::EntryPoints::*` untuk banyak layar (`PlayScreen`, `EditWorld`, `CreateNewWorld`, `PackSettings`, `MainMenuScreen`, dll.) dengan method:
```
addToMatcher(OreUI::RouteMatcher&, SceneFactory&,
             gsl::not_null<Bedrock::NonOwnerPointer<ISceneStack>> const&) const
```
**[FAKTA]** Tidak ada `EntryPoints::ExportWorld` dalam daftar symbol. Route export sepenuhnya ditangani router JS.

**[DUGAAN]** `RouteMatcher` native adalah lapisan yang menerjemahkan URL ke scene/view; `routes.json` memberi daftar route ke JS router. Keduanya dipakai bersama, tetapi source tidak tersedia.

##### 5.2 Sistem komponen dan render bersyarat

**[FAKTA]** Definisi wrapper kondisi (bundle `index-...js` offset ~148139):
```js
re = ({when:e, children:t, condition:n=!0}) => p(e) === n ? t : null
```
`condition:!1` → render ketika `when` **false**. Ini dikonfirmasi oleh pasangan pemakaian `re,{when:X}` / `re,{when:X,condition:!1}` untuk dua gambar alternatif.

**[KOREKSI]** Laporan sebelumnya yang menyatakan toggle "Force hardcore" dan "Export as template" dinonaktifkan adalah keliru. Keduanya dirender pada route **template** (`o = type===LD.Regular`; `re,{when:o,condition:!1}` → `o=false`).

##### 5.3 Event dan komunikasi native

**[FAKTA]** Di bundle:
```js
vr = window.engine
yr(e,t) => { vr.on(e,t); return () => vr.off(e,t) }
vr.trigger("facet:request", name, name, {})
vr.trigger("facet:discard", name)
vr.on(`facet:updated:${name}`, cb)
vr.trigger(`query:subscribe/${facet}`, id, ...args)
window.__commands__[facet][method]   // Bu() membungkus menjadi callable
```
**[FAKTA]** String `facet:request`, `facet:discard`, `facet:updated:`, `query:subscribe`, `query:updated/`, `query:unsubscribe`, dan `__commands__` juga ada di `libminecraftpe.so`.

**[KESIMPULAN]** Semua akses native lewat global `window.engine` dan `window.__commands__` di dalam view CoHTML. Script mana pun yang **benar-benar berjalan di view yang sama** secara teknis akan melihat global yang sama — namun tidak ada mekanisme resource pack untuk menjalankan script di view tersebut. Status bridge: **[TERSEDIA TAPI TERBATAS]** (hanya untuk kode di dalam bundle/view).

##### 5.4 Memperluas UI tanpa mengganti seluruh bundle

| Jalur | Bukti | Status |
|---|---|---|
| Menambah komponen di `index-...js` | Tidak ada mekanisme eksternal; bundle statis | [TIDAK DIDUKUNG] via resource pack |
| Menambah route baru | `routes.json` + native `RouteMatcher`, keduanya di APK | [TIDAK DIDUKUNG] via resource pack |
| DDUi (`__brarchive/ddui/root.brarchive`) | `minecraft:ui-root`, `root_point:"minecraft:screen"`, facade `vanilla.ddui.*` di gameplay bundle | [TERSEDIA TAPI TERBATAS] — gameplay only |
| JsonUI lama (`settings_sections.brarchive`) | `world_section.json` berisi `export_world_button` | [TERSEDIA TAPI TERBATAS] — butuh tech stack JsonUI |
| Terjemahan `hbui.*` | `oreui/texts/*.lang` | [TERSEDIA] |

---

#### 13.6. Resource Pack Override (`vanilla.resourcePackOverrides`)

##### 6.1 Pendaftaran

**[FAKTA]** Nama facet `vanilla.resourcePackOverrides` ada di `libminecraftpe.so` dan dirujuk bundle. Class native:
```
OreUI::ResourcePackOverridesFacet
OreUI::FacetBase_DEPRECATED<OreUI::ResourcePackOverridesFacet>
```
**[FAKTA]** Properti yang terikat CoHTML (demangled):
```
vector<OreUI::ResourcePackOverridesFacet::FacetDefinitionData>        (read-only)
FacetDefinitionData::string
FacetDefinitionData::vector<UI::Resources::ResolvedTextureData>
FacetDefinitionData::vector<UI::Resources::ResolvedPropertyData>
```

##### 6.2 Cara pemakaian di JavaScript

**[FAKTA]** Di `index-...js` offset ~724915:
```js
oi("vanilla.resourcePackOverrides");   // dipanggil, hasilnya TIDAK disimpan
const rU = () => {};
```
Artinya facet diminta (subscription native aktif), tetapi state-nya tidak dibaca oleh bundle utama.

**[FAKTA]** Di `gameplay-6de8...js` offset ~618400–620100, state facet dipakai:
```js
if (a.definitions) for (const f of a.definitions) {
  const p = f.identifier;
  const m = f.control || "default";
  if (ON[p]) {
    for (const r of f.propertyData||[]) {
      const target = ON[p][m][r.name];
      const val = TN(r.value);
      if (val && target) PN(themeObj, target, val, ctx);
    }
    for (const r of f.textureData||[]) {
      const target = ON[p][m][r.identifier];
      if (r.path && target) PN(themeObj, target, wN(r), ctx);
    }
  }
}
if (keys) return So({id:"resourcePackOverrides", color:{}, component:themeObj})
```

##### 6.3 Parameter dan jenis file

**[FAKTA]** Struktur data: `definitions[]` dengan field `identifier`, `control`, `propertyData[]{name,value}`, `textureData[]{identifier,path}`.

**[KESIMPULAN FAKTA]** Yang dapat di-override: **properti tema bernama** dan **path texture** dari kontrol UI yang sudah terdaftar di registry (`ON`). Tidak ada field `html`, `js`, `css`, `route`, `component`, atau `onClick`. Status: **[TERSEDIA TAPI TERBATAS]**.

##### 6.4 Hubungan dengan facet lain

| Facet | Hubungan | Bukti |
|---|---|---|
| `vanilla.resourcePacks` | Berbeda: `OreUI::ResourcePacksFacet_DEPRECATED` mengelola aktivasi pak (`_tryActivatePack`, `_showPackSettings`, `_showDownloadPrompt`), bukan override UI | symbol demangled |
| `vanilla.screenTechStack` | Berbeda: memilih JsonUI vs OreUI per layar; tidak dipengaruhi `resourcePackOverrides` | `ScreenTechStackFacet` getter/setter |
| `vanilla.ddui.*` | Jalur data UI terpisah; dipakai gameplay bundle | lihat §10 |

**[BELUM DIKETAHUI]** Apakah `resourcePackOverrides` dapat menimpa tema halaman **Edit World** (bukan gameplay). Tidak ada bukti pemakaian di `index-...js` selain `oi()` tanpa pembacaan state. **[BUTUH RUNTIME]**.

---

#### 13.7. Native Bridge

##### 7.1 Akses facet

**[FAKTA]** `oi("vanilla.worldOperations")`, `oi("vanilla.worldEditor")`, `oi("vanilla.notifications")`, dll. memakai custom store `S({initialValue, startSubscription})` dengan subscription via `window.engine` events. Facet berisi state + method callable.

**[FAKTA]** Command groups terdaftar di `window.__commands__` (string di native): `coreScreenReaderCommandGroup`, `vanillaStorageManagerCommandGroup`, `vanillaWorldStorageCommandGroup`. Class: `OreUI::StorageCommandGroup`, `OreUI::StorageManagerCommandGroup`, `OreUI::WorldStorageCommandGroup` (operasi storage/import/konversi, bukan export).

**[FAKTA]** Export World **bukan** command group melainkan method facet:
```
OreUI::WorldStorageManagerFacet::exportWorld(std::string const&, World::ExportWorldFlags)
OreUI::WorldStorageManagerFacet::exportWorldAsTemplate(std::string const&, World::ExportWorldFlags)
```

##### 7.2 Parameter, callback, status

**[FAKTA]** JS memanggil `facet.exportWorld(worldId, flags)`; `worldId = decodeURIComponent(route.id)` (string). Native mengonversi ke `World::WorldID` di `_setupExportWorld`. Callback `std::function<void(World::IWorldStorageHandler::ExportWorldResult)>`.

**[FAKTA]** Status/result dibaca dari facet: `exportWorldStatus`, `exportWorldResult`; direset via `clearExportWorldResult()`.

**[BELUM DIKETAHUI]** Format internal `WorldID` (likely folder name/database key), nilai numerik enum native, dan arti bit `1` dari `ExportWorldFlags` (JS hanya `None=0`, `ClearPlayerData=2`, `ForceHardcoreMode=4`, `All=-1`).

##### 7.3 Akses script eksternal

**[KESIMPULAN FAKTA]** Tidak ada mekanisme resource pack untuk mengeksekusi JS di view CoHTML. Karena itu pertanyaan "apakah script RP punya akses sama dengan bundle" tidak dapat dijawab positif: **tidak ada script RP yang berjalan**. Jika di masa depan ada jalur injeksi script, global `window.engine`/`window.__commands__` bersifat view-global — tetapi itu **[BUTUH RUNTIME]** dan bukan bukti dari APK.

---

#### 13.8. Export World (biasa)

##### 8.1 Rantai lengkap

```
Edit World (Fwe)
  -> onExportWorld = qe: if worldHasBeenModified -> modal simpan; else Ke()
  -> Ke() router.push(`/export-world/${worldId}/regular`)
  -> Wwe (route /export-world/:id/:type)
  -> flags = qD.None | (clear? qD.ClearPlayerData) | (hardcore? qD.ForceHardcoreMode)
  -> vanilla.worldOperations.exportWorld(worldId, flags)
  -> OreUI::WorldStorageManagerFacet::exportWorld(string, ExportWorldFlags)
  -> World::WorldStorageHandler::_setupExportWorld(WorldID, FileArchiver::ExportType, flags, callback)
  -> _exportWorld(...) + FilePickerSettings
  -> Bedrock::FilePickerManager -> JNI pickDirectory
  -> Android ACTION_OPEN_DOCUMENT_TREE -> nativeDirectoryPickResult
  -> callback ExportWorldResult -> exportWorldResult
  -> UI: Ok -> snackbar + goBack; Cancelled -> clearResult; else -> notice error
```

##### 8.2 Parameter wajib

- `worldId` (string, dari route).
- `flags` (bitmask; `ClearPlayerData=2` dinonaktifkan bila regular+hardcore).
- Secara implisit: world harus sudah tersimpan (`saveLocalWorld` sebelum masuk route bila ada perubahan).

##### 8.3 Status & hasil

**[FAKTA]** JS enum:
```
ExportWorldStatus: Idle=0, Setup=1, SelectingFileDestination=2, Exporting=3
ExportWorldResult: Ok=0, IncorrectWorldId=1, NoFile=2, ZipError=3, PremiumContent=4,
                   EditionMismatch=5, EditorMismatch=6, ZipDepthError=7, UnknownError=8, Cancelled=9
```
UI hanya memetakan `Ok`, `Cancelled`, `IncorrectWorldId`, dan "unknown" untuk sisanya.

##### 8.4 Callback / error

**[FAKTA]** Callback native bertipe `std::function<void(ExportWorldResult)>`; lambda `_exportWorld` menerima `FilePickerSettings`, `Core::Path`, `string`, dan `FileArchiver::Result&`. Pembatalan menghasilkan `Cancelled` (status **[BUTUH RUNTIME]** untuk konfirmasi).

##### 8.5 Batasan JavaScript eksternal

**[KESIMPULAN]** Fungsi native tersedia di dalam view, tetapi tidak ada API yang diekspos ke resource pack/script API. Memanggilnya tanpa mengubah native memerlukan kode yang berjalan di view CoHTML — yang tidak bisa disediakan resource pack biasa. Status: **[TERSEDIA TAPI TERBATAS]**.

---

#### 13.9. Export World as Template

##### 9.1 Fungsi

**[FAKTA]** `OreUI::WorldStorageManagerFacet::exportWorldAsTemplate(string const&, World::ExportWorldFlags)` terikat CoHTML dan dipanggil JS saat toggle `exportAsTemplate` aktif:
```js
r ? facet.exportWorldAsTemplate(worldId, flags) : facet.exportWorld(worldId, flags)
```
dengan `r = g` (state toggle "Export as template"). Toggle dirender hanya di route template (`condition:!1` pada `when:o`).

##### 9.2 Native tambahan

**[FAKTA]** Symbol demangled:
```
World::WorldTemplateHandler::_generateFilePickerSettingsForExport(std::string const&,
        std::string const&, FileArchiver::ExportType)
World::WorldTemplateHandler::_hasSufficientSpace()
World::WorldTemplateHandler::loadTemplate
World::WorldTemplateHandler::Result
TemplateExportScreenController::_pickTemplateImage()
TemplateExportScreenController::_pickTemplateLocalization()
```
**[FAKTA]** `FileArchiver::ExportType` dipakai baik oleh `WorldStorageHandler::_exportWorld` maupun `WorldTemplateHandler`.

**[BELUM DIKETAHUI]** Nilai `ExportType::Template` secara numerik; struktur metadata template lengkap; validasi yang dilakukan `_hasSufficientSpace`; apakah `TemplateExportScreenController` masih aktif di jalur Ore UI (symbol ada, tetapi belum dibuktikan dipanggil dari bundle 26.66).

##### 9.3 Gambar & localization

**[FAKTA]** `_pickTemplateImage` dan `_pickTemplateLocalization` menunjukkan proses template legacy memungkinkan pemilihan gambar dan file localization melalui file picker. **[BELUM DIKETAHUI]** apakah jalur Ore UI `exportWorldAsTemplate` juga menyediakan kontrol tersebut — toggle di `Wwe` hanya mencakup "Clear player data", "Force hardcore", dan "Export as template".

##### 9.4 Mengapa `condition:!1`

**[KOREKSI FAKTA]** Bukan penguncian fitur. `condition:!1` = render saat `when` false. Karena `o=isRegular`, toggle template tampil di route `/export-world/<id>/template`. Fungsi native tetap ada. **[BELUM DIKETAHUI]** apakah ada pembatasan platform/akun/konfigurasi tambahan di native untuk template; tidak ada bukti yang ditemukan.

**[KESIMPULAN]** Fitur template **tidak hanya disembunyikan** — ia benar-benar dapat dipanggil dari UI route template. Namun status implementasinya: **[TERSEDIA TAPI TERBATAS]** (terikat platform dan file picker yang sama dengan export biasa).

---

#### 13.10. Android File Picker

##### 10.1 Java

**[FAKTA]** `classes3.dex → com/mojang/minecraftpe/FilePickerManager.java`:
```java
public static final int PICK_DIRECTORY_REQUEST_CODE = "PickDirectoryRequest".hashCode();
public static native void nativeDirectoryPickResult(String uri, String error);
public void pickDirectory(String prompt, String initialUri) {
    Intent i = new Intent("android.intent.action.OPEN_DOCUMENT_TREE");
    i.putExtra("android.provider.extra.PROMPT", prompt);
    i.putExtra("android.provider.extra.INITIAL_URI", initialUri);
    mHandler.startPickerActivity(i, PICK_DIRECTORY_REQUEST_CODE);
}
onActivityResult -> nativeDirectoryPickResult(uri, error)
```
`MainActivity implements FilePickerManagerHandler` → `startActivityForResult`.

##### 10.2 JNI & native

**[FAKTA]** `libminecraftpe.so` berisi:
```
Java_com_mojang_minecraftpe_FilePickerManager_nativeDirectoryPickResult
Bedrock::FilePickerManager / FilePickerManagerImpl
Bedrock::FilePickerManager::DirectoryPickerResult
.../src/common/util/SystemFilePicker.cpp
```

##### 10.3 Persyaratan

**[FAKTA]** Manifest (XAPK `manifest.json` dan `AndroidManifest.xml`) mencakup `INTERNET`, `READ_EXTERNAL_STORAGE`, akses jaringan, dll. `ACTION_OPEN_DOCUMENT_TREE` (SAF) tidak memerlukan `WRITE_EXTERNAL_STORAGE` eksplisit untuk URI yang diberikan user, tetapi **implementasi native menulis melalui URI tersebut** — detail izin persistennya **[BUTUH RUNTIME]**.

**[FAKTA]** Gate UI: tombol export hanya dirender bila `cW(platform) = WIN32 || UWP_GDK_PC`. Di Android (`GOOGLE`) false. JsonUI lama juga punya `ignored:"($pocket_edition or $export_disabled or not $file_picking_supported)..."`.

**[KESIMPULAN]** Di Android, rantai picker **tersedia secara teknis** (JNI + SAF ada), tetapi **tombol entry point tidak dirender** oleh UI 26.66. Status picker: **[TERSEDIA TAPI TERBATAS]**; status tombol: **[TIDAK DIDUKUNG]** di Android.

---

#### 13.11. Inventaris dependensi

| Komponen | Lokasi APK | Fungsi | Status | Bukti | Masih dibutuhkan? |
|---|---|---|---|---|---|
| 1. Resource Pack loader | `libminecraftpe.so`: `ResourcePackManager`, `ExternalContentManager`, `ResourceLoadManager` | Memuat pack | [TERSEDIA] | symbol/string native | Ya (sudah ada) |
| 2. JavaScript loader | `/hbui/index.html` → `index-...js`; `ViewImpl::LoadURL`, `ViewLoader::LoadHTML` | Menjalankan bundle | [TERSEDIA TAPI TERBATAS] | HTML + symbol native | Ya, tapi tidak bisa dari RP |
| 3. HTML loader | `/hbui/*.html` string di native | Memuat halaman | [TERSEDIA TAPI TERBATAS] | string `/hbui/index.html` | Ya |
| 4. CSS loader | `menus-theme-*.css`, `gameplay-theme-*.css` di HTML | Tema | [TERSEDIA TAPI TERBATAS] | HTML link tag | Ya |
| 5. Ore UI bundle | `assets/assets/gui/dist/hbui/` | React UI | [TERSEDIA] | 4 HTML + 4 JS | Ya |
| 6. UI override mechanism | `OreUI::ResourcePackOverridesFacet`; `gameplay-*.js` ~618400 | Override properti/texture kontrol | [TERSEDIA TAPI TERBATAS] | struktur `definitions/propertyData/textureData` | Ya, tapi tidak untuk tombol |
| 7. Route registration | `routes.json` + `OreUI::EntryPoints::*` + `RouteMatcher` | Navigasi | [TERSEDIA] | 125 route + symbol native | Ya |
| 8. Native facet access | `window.engine`, `window.__commands__`, `oi()`, `facet:request` | Bridge JS↔C++ | [TERSEDIA TAPI TERBATAS] | string native + bundle | Ya |
| 9. World Operations | `vanilla.worldOperations` / `WorldStorageManagerFacet` | exportWorld, clearResult, status | [TERSEDIA TAPI TERBATAS] | symbol demangled | Ya |
| 10. Export World | `_WorldStorageHandler::_setupExportWorld/_exportWorld`, `FileArchiver` | Ekspor .mcworld | [TERSEDIA TAPI TERBATAS] | symbol + lambda | Ya |
| 11. Export Template | `WorldStorageManagerFacet::exportWorldAsTemplate`, `WorldTemplateHandler`, `TemplateExportScreenController` | Ekspor .mctemplate | [TERSEDIA TAPI TERBATAS] | symbol | Ya |
| 12. File Archiver | `FileArchiver::ExportType`, `FileArchiver::Result` | Zip/output | [TERSEDIA] | symbol native | Ya |
| 13. Android File Picker | `FilePickerManager.java`, JNI, `SystemFilePicker.cpp` | Pilih folder | [TERSEDIA TAPI TERBATAS] | Java + JNI symbol | Ya |
| 14. Callback/event | `facet:updated:*`, `query:updated/*`, `ExportWorldResult` | Status balik ke UI | [TERSEDIA] | bundle + native | Ya |
| 15. Permission & URI | `READ_EXTERNAL_STORAGE`, `OPEN_DOCUMENT_TREE`, `FileProvider` | Akses tulis | [TERSEDIA TAPI TERBATAS] | manifest + Java | Ya |
| 16. Status/error handling | `ZD`/`QD` enum, `Pwe`, `Rwe` | Modal/snackbar | [TERSEDIA] | bundle | Ya |

---

#### 13.12. Komponen yang masih kurang

| Kebutuhan mod | Status | Penjelasan |
|---|---|---|
| Cara memasukkan JS ke view CoHTML dari resource pack | **[BELUM DITEMUKAN]** | Tidak ada path `.js` di resource_packs; tidak ada loader JS dari pack |
| Cara menimpa `index.html` / `routes.json` dari resource pack | **[BELUM DITEMUKAN]** | Path `/hbui/*` bukan path pack |
| Cara mendaftarkan route baru dari resource pack | **[BELUM DITEMUKAN]** | Route di JS bundle + native `RouteMatcher` |
| Cara menambah tombol React ke Edit World | **[BELUM DITEMUKAN]** | Komponen ada di bundle statis |
| Akses `window.__commands__` dari script resource pack | **[TIDAK DIDUKUNG]** | Tidak ada script RP yang berjalan di view |
| Nilai enum native ExportWorldResult/Status | **[BELUM DIKETAHUI]** | Tanpa `.symtab`; disassembly penuh gagal |
| Arti bit `1` ExportWorldFlags | **[BELUM DIKETAHUI]** | Tidak ada nama enum di string |
| Konfirmasi `Cancelled` saat SAF dibatalkan | **[BUTUH RUNTIME]** | — |
| Apakah override tema berlaku di Edit World | **[BUTUH RUNTIME]** | Pemakaian hanya terbukti di gameplay bundle |

---

#### 13.13. Alternatif teknis

##### 13.1 Terjemahan (`hbui.*`) — [TERSEDIA]
**[FAKTA]** Resource pack dapat mengganti nilai `hbui.EditWorld.exportWorldFlow.*`, `hbui.CreateNewWorld.general.fileManagementExportWorldLabel`, dll. **Batasan:** hanya mengubah teks, bukan menambah tombol atau mengubah kondisi render.

##### 13.2 `resourcePackOverrides` — [TERSEDIA TAPI TERBATAS]
**[FAKTA]** Dapat mengubah `propertyData`/`textureData` kontrol gameplay. **Batasan:** tidak ada field untuk JS/HTML/route/komponen baru; tidak terbukti berlaku di Edit World.

##### 13.3 DDUi (`__brarchive/ddui/root.brarchive`) — [TERSEDIA TAPI TERBATAS]
**[FAKTA]** Resource pack dapat menyediakan `minecraft:ui-root` dengan `root_point:"minecraft:screen"`. JS gameplay memakai facet `vanilla.ddui.number/string/bool/object/objectArray/screenId` dan query `vanilla.CoreDataDrivenUIDefinitionQuery` (mode `Composition=0`, `Root=1`) untuk merender definisi dari pack (`sourcePackId`).
**Batasan:** bukti pemakaian hanya di `gameplay-*.js` untuk layar inventory/chest/custom_form/message_box. Tidak ada bukti DDUi dapat menyuntik ke halaman **Edit World** React.

##### 13.4 JsonUI lama — [TERSEDIA TAPI TERBATAS]
**[FAKTA]** `settings_sections.brarchive → world_section.json` memuat `export_world_button` dan `export_template_button`. native juga punya `MinecraftScreenModel::generateFilePickerSettingsForExport` + `TemplateExportScreenController`.
**Batasan:** layar harus berada di tech stack `JsonUI`; facet `screenTechStack` mengontrol ini, dan tombol UI "Go back to old design" **tidak dirender** di bundle 26.66 (kunci `.lang` ada, tapi string tidak dipakai di JS/native).

##### 13.5 Deep-link ke `/export-world/:id/:type` — [BELUM DIKETAHUI]
**[FAKTA]** Route terdaftar di `routes.json` tanpa `prerequisites`. **[BUTUH RUNTIME]** apakah navigasi langsung dari luar UI diizinkan router/native dan apakah tombol tetap tidak muncul di Android.

**[KESIMPULAN SEMUA ALTERNATIF]** Tidak ada yang memungkinkan resource pack biasa menambahkan tombol Export atau memanggil `exportWorld`. Semua jalur nyata berada di bundle UI + native.

---

#### 13.14. Batasan dan kompatibilitas

1. Analisis statis hanya; tidak ada runtime instrumentation.
2. `libminecraftpe.so` hanya `.dynsym` (tanpa `.symtab`); `objdump -d` penuh >10 menit tanpa hasil; tidak ada radare2/Ghidra/Capstone.
3. Enum numerik native dan bit flags tidak dapat dipastikan.
4. Beberapa simpulan bergantung pada nama symbol; sudah dibedakan dengan bukti pemanggilan bila tersedia.
5. Kompatibilitas: temuan khusus 26.66.1; versi lain belum diuji.

---

#### 13.15. Rencana pengujian (belum dilakukan)

| # | Pengujian | Tujuan |
|---|---|---|
| 1 | Pasang resource pack dengan `texts/en_US.lang` mengubah `hbui.EditWorld.exportWorldFlow.exportButtonLabel` | Verifikasi override teks benar-benar tampil |
| 2 | Pasang pack dengan `definitions` DDUi `ui-root` baru | Uji apakah DDUi dapat menambah layar di luar inventory |
| 3 | Buka `/export-world/<id>/template` lewat navigasi internal/deep-link | Uji tombol & toggle template pada Android |
| 4 | Batalkan `OPEN_DOCUMENT_TREE` | Amati apakah `exportWorldResult=Cancelled` |
| 5 | Uji `resourcePackOverrides` pada Edit World | Tentukan apakah theme override berlaku di luar gameplay |
| 6 | Periksa log CoHTML (`cohtmlConsole`) saat facet diminta | Konfirmasi `facet:request` dan error binding |
| 7 | Cek perilaku `selectTechStackForScreen(EditWorldScreen, JsonUI)` lewat debugger | Verifikasi jalur legacy masih bisa dipakai |

Semua pengujian di atas **tidak dilakukan** dalam riset ini.

---

#### 13.16. Kesimpulan

1. **Komponen berhasil ditemukan:** loader pack native, HTML/JS/CSS bundle, 125 route, 4 entry HTML, bridge `window.engine`/`__commands__`, facet `worldOperations`/`worldEditor`/`resourcePackOverrides`/`resourcePacks`/`screenTechStack`, rantai export reguler dan template, JNI file picker, status/error handling.
2. **Komponen belum ditemukan:** loader JS/HTML dari resource pack, override `index.html`/`routes.json`, pendaftaran route dari pack, injeksi tombol React, akses `__commands__` dari script RP.
3. **Dependensi yang masih dibutuhkan** untuk membuat mod Export World lewat RP: mekanisme eksekusi JS di view CoHTML, mekanisme pendaftaran route/komponen, dan akses facet dari script eksternal — **semuanya tidak tersedia**.
4. **Apakah Resource Pack biasa cukup?** **Tidak**, berdasarkan bukti. Hanya teks, texture/properti tema, dan DDUi gameplay yang bisa diubah.
5. **Apakah Export World memungkinkan?** Secara engine ya; secara resource pack biasa **tidak**. Tombolnya juga tersembunyi di Android oleh `cW(platform)`.
6. **Apakah Export as Template memungkinkan?** Fungsi dan route ada; toggle template memang dirender di route template (koreksi dari laporan sebelumnya). Namun tetap tidak dapat dipicu/ditambahkan dari resource pack biasa.
7. **Bagian yang perlu diteliti berikutnya:** `ResourcePackOverridesFacet` secara runtime (cakupan layar), `ui::ScreenTechStackSelector`, dan apakah ada saluran script resmi (mis. `script_ui` DDUi) yang dapat menjangkau Edit World.

> Koreksi `condition:!1` juga telah diterapkan di Bagian 6.1, 10.5, dan 12.6 dari file gabungan ini.

---

# BAGIAN III — Riset Final Export World Android

## Riset Final — Export World di Android — Minecraft Bedrock 26.66.1

**Target:** `Minecraft_1.26.66.1.xapk` (`com.mojang.minecraftpe`, version_code `972606601`).
**Sumber sebelumnya:** `MINECRAFT_26.66_ORE_UI_EXPORT_RESEARCH.md` (file gabungan, Bagian 1–13). Riset ini hanya menindaklanjuti enam fokus yang diminta dan **tidak mengulang** bukti yang sudah kuat.
**Batasan:** statis. Tidak ada mod/resource pack/kode implementasi yang dibuat; APK, DEX, dan native library tidak diubah; tidak ada instalasi/emulator/patch.

### Status pembuktian

| Status | Arti |
|---|---|
| **TERBUKTI** | Didukung bukti langsung dari APK (isi file, potongan kode, simbol, manifest) |
| **INDIKASI** | Didukung petunjuk kuat, tetapi belum terbukti sepenuhnya |
| **BELUM DIKETAHUI** | Belum ditemukan bukti cukup (keterbatasan: tanpa source/symtab/runtime) |
| **TIDAK DITEMUKAN** | Sudah ditelusuri secara terarah, tidak ada hasil |

---

### 1. Temuan yang sudah terbukti

#### 1.1 Definisi platform dan gate (Fokus 1)

**[TERBUKTI] Enum platform di bundle** `install_pack.apk → assets/assets/gui/dist/hbui/index-196362d73210d5a80339.js`, offset ~166005:
```js
Ft = {
  IOS:0, GOOGLE:1, AMAZON_HANDHELD:2, UWP_GDK_PC:3, XBOX:4,
  NX_HANDHELD:5, PS4:6, WIN32:7, MACOS:8, NX_TV:9, PS5:10,
  SWITCH2_HANDHELD:11, SWITCH2_TV:12
}
```
Enum pembaca (`Dt`) memetakan `GOOGLE→"Google"`, `WIN32→"Win32"`, dll.

**[TERBUKTI] Fungsi gate** offset ~667538:
```js
cW = e => e === Ft.WIN32 || e === Ft.UWP_GDK_PC
sW = e => cW(e)   // alias
```
Jadi `cW(GOOGLE=1) = false`, `cW(WIN32=7) = true`, `cW(UWP_GDK_PC=3) = true`.

**[TERBUKTI] Sumber nilai platform** offset ~250679:
```js
const ci = oi("core.deviceInformation");
```
di `oSe` (offset ~1810498): `E = Fo(ci)`, `P = k(e=>cW(e.platform), [],[E])` lalu `P` dikirim sebagai `showExportButton` ke `pSe`. Di `pSe` (offset ~1817925) tombol dirender hanya dengan `re,{when:r}`.

**[TERBUKTI] Native sumber platform** (`libminecraftpe.so`, demangled):
```
OreUI::DeviceInformationFacet
OreUI::DeviceInformationFacet::Platform() const        // cohtml::ConcretePropertyReadOnly
cohtml::TypedProperty<OreUI::DeviceInformationFacet::Platform>
OreUI::Property<BuildPlatform, BuildPlatform>
```
Artinya nilai platform berasal dari properti **read-only** di facet native bertipe `BuildPlatform`. Tidak ada setter JS untuk properti ini.

**[INDIKASI]** Karena tipe `BuildPlatform` dan sifat read-only, nilai `GOOGLE` kemungkinan besar konstanta build-time, bukan preferensi pengguna yang bisa diubah lewat UI/config. Tidak ada bukti source-level.

**[TERBUKTI] Gate juga dipakai di tempat lain** (7 pemakaian `cW(`): Realms join-as-editor (1319098, 1319573), narration friends drawer (1512781), download editor project (1683980), splash text (2383222), tombol Export General (1810498), tombol Export Debug (1871602). Jadi `cW` adalah flag generik "PC desktop", bukan sakelar export khusus.

**[TERBUKTI] Kondisi tambahan tombol:** `disabled:u` dengan `u = isTrialAccount` (`zD = ii(e=>e.isTrialAccount,[WD])`, offset ~625650). Akun trial membuat tombol disabled.

**[TERBUKTI] Gate bersifat UI:** `showExportButton` hanya mengontrol `t.createElement(re,{when:r},...)` di `pSe`, dan `f=k(e=>e&&p,[p],[m])` di `$Ce` untuk tab Debug. Tidak ada `cW`/`Ft` di dalam komponen `Wwe` (offset ~1915907–1918650) maupun di route `/export-world/:id/:type`.

**[INDIKASI]** Mengubah nilai `cW`/platform di JavaScript hanya akan mengubah keputusan render tombol; tidak ada bukti bahwa itu mengubah perilaku native. Karena properti platform read-only dan berasal dari native, "mengubah platform" dari JS bukan jalur yang didukung dan berisiko merusak logika UI lain (7 pemakaian).

**[TERBUKTI] Gate legacy JsonUI berbeda:** `settings_sections.brarchive → world_section.json`:
```json
"export_world_button@settings_common.action_button": {
  "ignored": "(($pocket_edition or $export_disabled or not $file_picking_supported) and not $education_edition)",
  "$pressed_button_name": "export_world_button"
}
```
Ini adalah ekspresi **visibilitas UI**, bukan pemeriksaan di fungsi export. Sumber variabel `$export_disabled` / `$file_picking_supported` **[BELUM DIKETAHUI]** (tidak ada sebagai file konfigurasi yang dapat diubah di APK).

#### 1.2 Route `/export-world/:id/:type` (Fokus 2)

**[TERBUKTI] Deklarasi route** (`routes.json`):
```json
{"route":"/export-world/:id/:type","transition":"RouteSlideTransition"}
```
Tanpa `prerequisites`, tanpa `disabledCached`, tanpa `modes`.

**[TERBUKTI] Registrasi JS** offset ~2460666:
```js
t.createElement(Vo,{component:Wwe, route:"/export-world/:id/:type", transitionComponent:Ux})
```
Komponen `Vo`/`mo` (offset ~239476) menerima props `route, component, transitionComponent, alwaysMounted, disabledCached, match, action` — tidak ada platform gate. `prerequisites` tidak dikonsumsi oleh `mo` (muncul di route lain seperti `/achievements` tetapi tidak diproses di komponen ini).

**[TERBUKTI] Navigasi dari Edit World** offset ~1910152:
```js
Ke = J(e => t => { g.push(`/export-world/${e}/${t ? LD.Template : LD.Regular}`) }, [g],[p])
```
`LD.Template="template"`, `LD.Regular="regular"` (offset ~624387).

**[TERBUKTI] Router event-driven** offset ~513921 dan ~237221:
```js
dI() = () => ({
  push: e => io("core:router:push", e),
  replace: e => io("core:router:replace", e),
  goBack: () => io("core:router:back"),
  go: e => io("core:router:go", e)
})
io = (e, ...t) => vr.trigger(e, ...t)     // vr = window.engine
```
Router mendengar `core:router:changed`. Artinya navigasi adalah event `window.engine`, bukan pemanggilan komponen langsung.

**[TERBUKTI] Pemrosesan parameter di `Wwe`:**
```js
id        = decodeURIComponent(route.id)
isRegular = route.type === LD.Regular
```
Tidak ada validasi format `id`; nilai `type` selain `"regular"` diperlakukan sebagai template. Satu-satunya validasi tidak langsung adalah hasil export `IncorrectWorldId` dari native.

**[INDIKASI] Ketergantungan state:** `Wwe` memanggil `hwe()` yang membaca `worldData` dari facet `vanilla.worldEditor` (`hwe(){ const e=k(e=>e.worldData,[],[Fo(XD)]); ... }`, offset ~1892336). Edit World (`Fwe`, offset ~1903336) memuat world saat mount lewat `loadWorld(worldId)` + `loadPacksData(worldId)`. Jika route dibuka langsung tanpa Edit World, `worldData` berisiko kosong sehingga perhitungan `h=k((e,t)=>t&&e.isHardcore,[],[b,o])` dapat gagal. **[BUTUH RUNTIME]** untuk memastikan apakah native facet sudah mengisi worldData saat route diaktifkan.

**[INDIKASI] Route dapat dibuka tanpa menekan tombol:** secara statis tidak ada dependensi `Wwe` terhadap tombol di halaman sebelumnya; ia hanya memerlukan `id`, `type`, dan state facet. Namun **pemicu navigasinya** masih harus berupa event `core:router:*` dari kode yang berjalan di view — yang tidak bisa disediakan resource pack biasa.

**[TIDAK DITEMUKAN]** String event `core:router:push/go/replace/back` di `libminecraftpe.so` (pencarian eksplisit pada dump string). **[BELUM DIKETAHUI]** apakah native mengirim event tersebut untuk deep-link; bisa jadi nama event dibangun dinamis atau hanya ditangani di dalam view.

#### 1.3 Native facet & JavaScript bridge (Fokus 3)

**[TERBUKTI] Facet diperoleh lewat `oi()`:**
```
n_ = oi("vanilla.worldOperations")     // offset ~629400
n  = Fo(n_)                            // state + method di Wwe
```
`oi(e,t)` (offset ~250484) memakai store `S({initialValue,startSubscription})`.

**[TERBUKTI] Mekanisme permintaan facet** offset ~305339:
```js
vr.on(`facet:updated:${e}`, i)
vr.on(`facet:error:${e}`, o)
vr.trigger("facet:request", e, e, {})       // saat pertama kali dipakai
vr.trigger("facet:discard", e)              // saat referensi terakhir dilepas
```
String `facet:request`, `facet:discard`, `facet:updated:` juga ada di `libminecraftpe.so`.

**[TERBUKTI] Command bridge** offset ~305853:
```js
window.__commands__[facet][method]  // Bu(e,t) mengikat callable native
```
String `__commands__` ada di `libminecraftpe.so` (1 kemunculan), bersama `coreScreenReaderCommandGroup`, `vanillaStorageManagerCommandGroup`, `vanillaWorldStorageCommandGroup`.

**[INDIKASI]** Hubungan tepat `oi()` → `Mu()` (facet request) dan `oi()` → `Bu()` (command binding) tidak dapat dibuktikan baris-demi-baris karena minifikasi webpack lintas modul, tetapi kedua mekanisme ada dan dipakai untuk facet lain.

**[TERBUKTI] Parameter pemanggilan** di `Wwe` (offset ~1916268):
```js
let l = qD.None;
clearPlayerData && (l |= qD.ClearPlayerData);
forceHardcore   && (l |= qD.ForceHardcoreMode);
exportAsTemplate ? facet.exportWorldAsTemplate(worldId, l)
                  : facet.exportWorld(worldId, l);
```
- `worldId`: string (UTF-8 path/ID dunia, dari `decodeURIComponent(route.id)`).
- `flags`: bitmask `qD`: `None=0`, `ClearPlayerData=2`, `ForceHardcoreMode=4`, `All=-1` (offset ~629190).
- Inisialisasi khusus: facet harus diminta/diaktifkan (`facet:request`), dan dunia harus tersimpan (`saveLocalWorld` sebelum masuk route bila ada perubahan — `Xe`, offset ~1910300).

**[TERBUKTI] Hasil & status kembali ke JS:**
```
facet.exportWorldResult    -> QD enum
facet.exportWorldStatus    -> ZD enum
facet.clearExportWorldResult()
```
Native: `cohtml::ConcretePropertyReadOnly<optional<World::IWorldStorageHandler::ExportWorldResult>>` dan `cohtml::ConcretePropertyReadOnly<World::IWorldStorageHandler::ExportWorldStatus>` pada `OreUI::WorldStorageManagerFacet`.

**[BELUM DIKETAHUI]** Apakah `WorldStorageManagerFacet::exportWorld` melakukan pemeriksaan platform/internal di dalam C++. Tidak ada source; hanya nama method dan typeinfo yang tersedia. Tidak ada parameter platform pada method.

**[TIDAK DITEMUKAN]** API resmi yang mengekspos `exportWorld` ke resource pack/script API. Tidak ada JS di `resource_packs/**`.

#### 1.4 Android File Picker dan SAF (Fokus 4)

**[TERBUKTI] Rantai Java** (`classes3.dex → com/mojang/minecraftpe/FilePickerManager.java`):
```java
PICK_DIRECTORY_REQUEST_CODE = "PickDirectoryRequest".hashCode();
public static native void nativeDirectoryPickResult(String uri, String error);
public void pickDirectory(String prompt, String initialUri) {
  Intent i = new Intent("android.intent.action.OPEN_DOCUMENT_TREE");
  i.putExtra("android.provider.extra.PROMPT", prompt);
  i.putExtra("android.provider.extra.INITIAL_URI", initialUri);
  mHandler.startPickerActivity(i, PICK_DIRECTORY_REQUEST_CODE);
}
onActivityResult(...) -> nativeDirectoryPickResult(uri, "") / ("", "No directory selected")
```
`MainActivity implements FilePickerManagerHandler` → `startActivityForResult`.

**[TERBUKTI] JNI** di `libminecraftpe.so`:
```
Java_com_mojang_minecraftpe_FilePickerManager_nativeDirectoryPickResult
Bedrock::FilePickerManager / FilePickerManagerImpl
Bedrock::FilePickerManager::DirectoryPickerResult
.../src/common/util/SystemFilePicker.cpp
```

**[TERBUKTI] Manifest** (`aapt2 dump xmltree`):
```
android.permission.WRITE_EXTERNAL_STORAGE  (maxSdkVersion=32)
android.permission.READ_EXTERNAL_STORAGE
```
Artinya di Android 13+ (target SDK 36) penulisan mengandalkan URI SAF hasil `OPEN_DOCUMENT_TREE`.

**[TERBUKTI] Hubungan dengan export native** — lambda `World::WorldStorageHandler::_exportWorld(...)` menerima `shared_ptr<FilePickerSettings>`, `Core::Path const&`, `std::string const&`, dan callback `FileArchiver::Result&`. `_setupExportWorld` menerima `FileArchiver::ExportType` + `ExportWorldFlags` + callback `ExportWorldResult`.

**[INDIKASI KUAT]** Mekanisme picker ini memang jalur export: satu-satunya alasan `FilePickerSettings` muncul di lambda `_exportWorld` adalah pemilihan direktori tujuan. Namun tidak ada source C++, jadi urutan internalnya **[BELUM DIKETAHUI]**.

**[TERBUKTI] Pembatalan sisi Java:** hasil gagal dikirim sebagai error string `"No directory selected"`. UI menangani `QD.Cancelled` dengan `clearExportWorldResult()`. Apakah error string tersebut selalu dipetakan ke `Cancelled` **[BELUM DIKETAHUI / BUTUH RUNTIME]**.

**[INDIKASI]** Proses export di Android tidak memerlukan perubahan native library — jalur JNI+SAF sudah ada di APK. Yang tidak ada adalah **tombol/pemicu UI** dan akses dari resource pack.

#### 1.5 Implementasi native Export World & Template (Fokus 5)

Semua di bawah adalah **[TERBUKTI] keberadaan simbol**, **bukan** bukti implementasi internal:

```
OreUI::WorldStorageManagerFacet::exportWorld(std::string const&, World::ExportWorldFlags)
OreUI::WorldStorageManagerFacet::exportWorldAsTemplate(std::string const&, World::ExportWorldFlags)
OreUI::WorldStorageManagerFacet::{deleteWorld, makeWorldInfinite, startDuplicateWorld}
World::WorldStorageHandler::_setupExportWorld(World::WorldID const&, FileArchiver::ExportType,
        World::ExportWorldFlags, std::function<void(World::IWorldStorageHandler::ExportWorldResult)>)
World::WorldStorageHandler::_exportWorld(World::WorldID const&, FileArchiver::ExportType,
        std::function<void(World::IWorldStorageHandler::ExportWorldResult)>)
World::WorldTemplateHandler::_generateFilePickerSettingsForExport(std::string const&,
        std::string const&, FileArchiver::ExportType)
World::WorldTemplateHandler::_hasSufficientSpace()
World::WorldTemplateHandler::loadTemplate / Result
TemplateExportScreenController::_pickTemplateImage()
TemplateExportScreenController::_pickTemplateLocalization()
FilePickerSettings::FilePickerSettings()
```
**[INDIKASI]** Telemetry: string `ZipAndExportWorld` dan `WorldExported` berada di tengah kumpulan kunci telemetry lain di `.rodata`.

**[BELUM DIKETAHUI]** Nilai numerik `FileArchiver::ExportType::Template`, struktur metadata template, validasi `_hasSufficientSpace`, dan apakah `TemplateExportScreenController` masih dipakai di jalur Ore UI 26.66. Tidak ada `.symtab`; disassembly penuh tidak feasible dengan tool yang tersedia.

**[TERBUKTI] Status template di UI:** toggle "Export as template" dirender dengan `re,{when:o,condition:!1}` dan `o = isRegular`. Karena `re=({when,children,condition=!0})=>p(when)===condition?children:null` (offset ~148139), toggle **tampil pada route template** (`o=false`). Fitur template tidak dimatikan di UI.

#### 1.6 Jalur alternatif (Fokus 6)

| Jalur | Bukti | Status |
|---|---|---|
| Direct route `/export-world/:id/:type` | Route terdaftar, tanpa guard; `Wwe` tanpa platform check | INDIKASI (pemicu navigasi masih harus ada) |
| Event `window.engine.trigger("core:router:push", path)` | `io()` di bundle | TERBUKTI di JS; TIDAK DITEMUKAN di native strings |
| `window.__commands__` / facet langsung | `Bu()`, `__commands__` di native | TERBUKTI; hanya untuk kode di dalam view |
| Legacy JsonUI + `screenTechStack` | `world_section.json` punya `export_world_button`; facet `selectTechStackForScreen(string, ui::TechStack)` + getter; `WorldTemplatesScreenController` memakai `ui::ScreenTechStackSelector` | TERBUKTI (komponen), INDIKASI (dapat dipakai) |
| Tombol "Go back to old design" | Kunci `.lang` ada, tetapi string `optOutButton` tidak ada di JS/native; prop `onOptOut` tidak dirender | TIDAK DITEMUKAN (trigger UI) |
| Native screen/controller (`MinecraftScreenModel::generateFilePickerSettingsForExport`, `TemplateExportScreenController`) | Symbol di native | TERBUKTI (simbol), BELUM DIKETAHUI (invokasi dari 26.66) |
| Konfigurasi resmi pengaktif export di Android | Tidak ada flag selain `cW` dan `$export_disabled` di JsonUI | TIDAK DITEMUKAN |
| Resource Pack / DDUi / `resourcePackOverrides` | Lihat dokumen gabungan Bagian 13 | TIDAK DIDUKUNG untuk fungsi export |

---

### 2. Lokasi file dan simbol terkait

| Komponen | Path / offset | Bukti |
|---|---|---|
| Enum platform `Ft` | `index-...js` ~166005 | Terbukti |
| Gate `cW` | `index-...js` ~667538 | Terbukti |
| `ci=oi("core.deviceInformation")` | `index-...js` ~250679 | Terbukti |
| `showExportButton` / `pSe` | `index-...js` ~1810498, ~1817925 | Terbukti |
| Debug export button | `index-...js` ~1871602, ~1873780 | Terbukti |
| Route export | `routes.json`; `index-...js` ~2460666 | Terbukti |
| `Wwe` halaman export | `index-...js` ~1915907–1918650 | Terbukti |
| `re` conditional renderer | `index-...js` ~148139 | Terbukti |
| Facet bridge | `index-...js` ~305339, ~305853, ~513921 | Terbukti |
| Device facet native | `libminecraftpe.so`: `DeviceInformationFacet::Platform` | Terbukti |
| Export facet native | `libminecraftpe.so`: `WorldStorageManagerFacet::exportWorld*` | Terbukti |
| File picker Java | `classes3.dex`: `FilePickerManager.java`, `MainActivity.java` | Terbukti |
| JNI picker | `libminecraftpe.so`: `Java_com_mojang_minecraftpe_FilePickerManager_nativeDirectoryPickResult` | Terbukti |
| Manifest | `com.mojang.minecraftpe.apk → AndroidManifest.xml` | Terbukti |
| Legacy JsonUI | `install_pack.apk → .../vanilla/__brarchive/ui/settings_sections.brarchive` | Terbukti |

---

### 3. Nama fungsi dan hubungan antarkomponen

```
[UI] oSe (General) / $Ce (Debug)
   -> showExportButton = cW(deviceInformation.platform)
   -> qe / Qe -> Ke(templateFlag)
   -> engine.trigger("core:router:push", "/export-world/<id>/<type>")
   -> Wwe
   -> facet("vanilla.worldOperations").exportWorld[AsTemplate](id, flags)
   -> [native] OreUI::WorldStorageManagerFacet::exportWorld[AsTemplate]
   -> World::WorldStorageHandler::_setupExportWorld(WorldID, ExportType, Flags, cb)
   -> World::WorldStorageHandler::_exportWorld(..., FilePickerSettings, cb)
   -> Bedrock::FilePickerManager -> JNI pickDirectory
   -> MainActivity.startActivityForResult(OPEN_DOCUMENT_TREE)
   -> FilePickerManager.onActivityResult -> nativeDirectoryPickResult(uri, err)
   -> cb(ExportWorldResult) -> facet.exportWorldResult/status
   -> Wwe / Rwe / Pwe -> snackbar / modal / error notice
```

---

### 4. Parameter dan alur pemanggilan

| Parameter | Tipe | Sumber | Status |
|---|---|---|---|
| `worldId` | string | `decodeURIComponent(route.id)` | TERBUKTI |
| `flags` | bitmask `qD` | toggle UI (clear player data, hardcore) | TERBUKTI |
| `type` | `"regular"` / `"template"` | route param | TERBUKTI |
| `FileArchiver::ExportType` | enum native | dipilih dari `exportWorld` vs `exportWorldAsTemplate` | INDIKASI |
| `FilePickerSettings` | object native | dibuat di `_setupExportWorld` | TERBUKTI (symbol) |
| `ExportWorldResult` callback | `std::function<void(Result)>` | native → facet | TERBUKTI |

---

### 5. Dependensi Android

1. `core.deviceInformation` facet dengan `platform` read-only (nilai `GOOGLE=1` untuk Android).
2. Router event `core:router:*` via `window.engine`.
3. Facet `vanilla.worldOperations` aktif (`facet:request`).
4. Facet `vanilla.worldEditor` memiliki `worldData` (dimuat oleh Edit World).
5. `vanilla.notifications` untuk snackbar hasil.
6. `FilePickerManager` + `MainActivity` + JNI `nativeDirectoryPickResult`.
7. Android SAF `ACTION_OPEN_DOCUMENT_TREE`; izin `READ_EXTERNAL_STORAGE` dan `WRITE_EXTERNAL_STORAGE` (maxSdk 32).
8. Cukup ruang penyimpanan (native `_hasSufficientSpace` untuk template; enum `InsufficientDiskSpace` di JS).

---

### 6. Pemeriksaan yang menghalangi Export World

| Penghalang | Lokasi | Dampak | Status |
|---|---|---|---|
| `showExportButton = cW(platform)` | `oSe`/`pSe` | Tombol General tidak dirender di Android | TERBUKTI |
| Gate Debug tab `f=k(e=>e&&p,[p],[m])` | `$Ce` | Tombol Export Debug tidak dirender | TERBUKTI |
| `disabled:isTrialAccount` | `pSe` | Tombol disabled untuk akun trial | TERBUKTI |
| `ignored:($pocket_edition or $export_disabled or not $file_picking_supported)` | JsonUI lama | Tombol legacy disembunyikan di Android | TERBUKTI |
| Tidak ada JS/HTML loader dari resource pack | `resource_packs/**` | Tidak bisa menambah tombol/halaman | TERBUKTI |
| Tidak ada API export di resource pack / script API | seluruh APK | Tidak bisa memanggil `exportWorld` dari RP | TIDAK DITEMUKAN |
| Pemeriksaan platform di dalam native `exportWorld` | `libminecraftpe.so` | Jika ada, gate UI saja tidak cukup | BELUM DIKETAHUI |

---

### 7. Jalur alternatif yang ditemukan

1. **Route langsung** — `/export-world/:id/:type` terdaftar tanpa guard; dapat dirender bila ada event navigasi di view. (INDIKASI; BUTUH RUNTIME)
2. **Legacy JsonUI** — tombol `export_world_button` / `export_template_button` ada di `world_section.json`; native `MinecraftScreenModel::generateFilePickerSettingsForExport` mendukung jalur lama. Perlu tech stack `JsonUI` yang diatur `selectTechStackForScreen`. (TERBUKTI komponen; INDIKASI pemakaian)
3. **Native screen/controller** — `TemplateExportScreenController`, `WorldTemplateHandler` ada. (TERBUKTI simbol; BELUM DIKETAHUI pemanggilan)
4. **`window.__commands__`** — akses penuh dari kode yang berjalan di view. (TERBUKTI; tidak tersedia dari RP)
5. **DDUi / `resourcePackOverrides`** — hanya data UI gameplay, bukan export. (TERBUKTI keterbatasan)

---

### 8. Hal yang belum dapat dibuktikan

| Hal | Alasan keterbatasan |
|---|---|
| Nilai numerik `ExportWorldResult`/`ExportWorldStatus` native | `.so` hanya `.dynsym`, tanpa `.symtab`; enum tidak muncul sebagai string |
| Nilai `FileArchiver::ExportType::Template` | Sama |
| Arti bit `1` `ExportWorldFlags` | Tidak ada nama enum di string biner |
| Apakah native `exportWorld` memeriksa platform | Tidak ada source C++ |
| Urutan internal `_setupExportWorld` ↔ file picker | Hanya lambda/typeinfo |
| Pemetaan error string `"No directory selected"` → `Cancelled` | BUTUH RUNTIME |
| Apakah route langsung bisa diakses tanpa state Edit World | BUTUH RUNTIME |
| Apakah native mengirim `core:router:push` untuk deep-link | Event tidak ditemukan di string native |
| Apakah `TemplateExportScreenController` aktif di 26.66 | Hanya simbol |

---

### 9. Kesimpulan teknis

| Pertanyaan | Jawaban |
|---|---|
| 1. Export World biasa punya jalur native di Android? | **Ya, secara engine.** Facet `WorldStorageManagerFacet::exportWorld`, `WorldStorageHandler`, `FileArchiver`, JNI picker, dan SAF semuanya ada di APK Android. [TERBUKTI untuk simbol; INDIKASI untuk alur penuh] |
| 2. Export as Template juga punya jalur native? | **Ya.** `exportWorldAsTemplate`, `WorldTemplateHandler::_generateFilePickerSettingsForExport`, `_pickTemplateImage`, `_pickTemplateLocalization` ada. Toggle template tidak dimatikan—ditampilkan di route template. [TERBUKTI simbol + logika UI] |
| 3. Apa yang menghalangi tombol/proses di Android? | Penghalang utama adalah **UI gate** `cW(platform)` (hanya WIN32/UWP_GDK_PC) dan ketiadaan jalur eksekusi JS dari resource pack. Penghalang tambahan: akun trial dan kondisi JsonUI legacy. Tidak ada bukti penghalang platform di dalam native. [TERBUKTI UI; BELUM DIKETAHUI native] |
| 4. Apakah route export dapat dibuka tanpa tombol? | **Secara statis ya** — route terdaftar tanpa guard dan `Wwe` tidak memeriksa platform. Namun tetap dibutuhkan pemicu navigasi (`core:router:push`) dan state world yang valid. [INDIKASI; BUTUH RUNTIME] |
| 5. Apakah Resource Pack biasa punya akses terbukti ke fungsi native? | **Tidak.** Tidak ada JS/HTML loader dari pack, tidak ada `exportWorld` di script API, dan `window.__commands__` hanya tersedia untuk kode yang berjalan di view CoHTML. [TIDAK DITEMUKAN] |
| 6. Dependensi yang masih belum diketahui? | Enum numerik native, arti bit flags, pemeriksaan platform internal, pemetaan pembatalan SAF, state route langsung, deep-link native, invokasi controller template. |
| 7. Kesimpulan paling realistis untuk mod sendiri | **Resource pack biasa tidak cukup.** Jalur yang benar-benar ada di APK adalah (a) kode di dalam bundle Ore UI yang berjalan di view CoHTML dan (b) native facet/command. Untuk menghadirkan Export World di Android diperlukan kemampuan menjalankan kode di view CoHTML atau mengubah lapisan UI/native—bukan sekadar menambahkan file ke resource pack. Sebelum mencoba, uji runtime terarah (route langsung, `facet:request`, pembatalan picker) untuk mengurangi hal yang masih belum diketahui. |

> Dokumen ini hanya analisis APK. Tidak ada mod, resource pack, JavaScript, patch, atau perubahan APK yang dibuat.

---

# LAMPIRAN — Catatan progres riset

## Checkpoint riset — Minecraft 1.26.66.1

### Fakta utama yang sudah terverifikasi
- XAPK: `Minecraft_1.26.66.1.xapk`, version_name 1.26.66.1, version_code 972606601, target SDK 36.
- Split: base 24MB, config.arm64 104MB, config.en/in/xhdpi, install_pack 899MB.
- Ore UI bundle: `install_pack.apk -> assets/assets/gui/dist/hbui/`
  - `index.html` -> `index-196362d73210d5a80339.js` (2.46MB, React)
  - `routes.json` -> 125 route, 4 file HTML; `/export-world/:id/:type` ada.
- Resource pack `assets/assets/resource_packs/oreui/` HANYA berisi `manifest.json`, `contents.json`, `texts/*.lang`, `__brarchive/texts.brarchive`. Tidak ada JS/HTML/UI logic.
- `vanilla.worldOperations` = facet native (nama terverifikasi di `libminecraftpe.so`), dipetakan ke `OreUI::WorldStorageManagerFacet` (symbol `exportWorld`, `exportWorldAsTemplate`, properti `exportWorldStatus`, `exportWorldResult`).
- UI Engine = Coherent CoHTML/Gameface 2.2.8.1 di `libminecraftpe.so`; bridge `window.engine` (`on/off/trigger`) + event `facet:request`, `facet:updated:<name>`, `facet:discard`, `window.__commands__`.
- Komponen export:
  - Route `/export-world/:id/:type` -> komponen `Wwe` (offset ~1915907).
  - `Ke` = navigasi `/export-world/${id}/${template?"template":"regular"}` (offset ~1910153).
  - Tombol general: `pSe` (offset ~1816436), `showExportButton=P=k(e=>cW(e.platform),[],[Fo(ci)])`; `cW=platform===WIN32||UWP_GDK_PC` (offset ~667494) → Android (GOOGLE) = false.
  - Tombol debug: `VCe` (offset ~1873780), `data-testid=debug-export-template-button`, juga digate `cW`.
  - Footer `zwe`: exportButtonLabel / exportTemplateButtonLabel; cancel.
  - Modal `Pwe`: "Saving" + "Please do not exit the game..."; dipakai global `Rwe` saat status Setup/Exporting, overlay saat SelectingFileDestination.
  - Enums: qD(None=0, ClearPlayerData=2, ForceHardcoreMode=4, All=-1), QD(Ok=0..Cancelled=9), ZD(Idle=0,Setup=1,SelectingFileDestination=2,Exporting=3), LD(Template="template", Regular="regular").
- Native export: `World::WorldStorageHandler::_setupExportWorld(WorldID, FileArchiver::ExportType, ExportWorldFlags, callback)` -> `_exportWorld(...)`; callback `IWorldStorageHandler::ExportWorldResult`.
- Android file picker: `FilePickerManager.pickDirectory()` -> `ACTION_OPEN_DOCUMENT_TREE` -> `nativeDirectoryPickResult(String,String)` (DEX `FilePickerManager.java`).
- Legacy JsonUI masih ada: `resource_packs/vanilla/__brarchive/ui/settings_sections.brarchive` -> `world_section.json` berisi `export_world_button` dengan `ignored:"(($pocket_edition or $export_disabled or not $file_picking_supported) and not $education_edition)"` dan `export_template_button`.
- Screen tech stack: facet `vanilla.screenTechStack`, enum `{PlayScreen:"/play", EditWorldScreen:"/edit-world"}`, tech `{JsonUI:0, OreUI:1}`; ada "OptOut" yang memanggil `selectTechStackForScreen(..., JsonUI)`.

### Analisis lanjutan selesai (Bab 12)
- `OreUILibrary.cpp`, `OreUIScene.cpp`, binding facets/commands/queries di native; string `resource_packs/oreui` ada di native.
- `ScreenTechStackFacet`: getter `TechStack(string)` + `selectTechStackForScreen(string, TechStack)`; `WorldTemplatesScreenController` pakai `ui::ScreenTechStackSelector`.
- Kunci `hbui.*.optOutButton` ada di `.lang`, TAPI string `optOutButton` tidak ada di 4 bundle JS maupun native → tombol "Go back to old design" tidak dirender di build ini; prop `onOptOut` tidak terpakai di render yang ditemukan.
- Dua jalur export native: OreUI facet vs legacy `MinecraftScreenModel::generateFilePickerSettingsForExport` + `WorldTemplateHandler::_generateFilePickerSettingsForExport` + `TemplateExportScreenController`.
- JNI `Java_com_mojang_minecraftpe_FilePickerManager_nativeDirectoryPickResult` terbukti di `libminecraftpe.so`; `Bedrock::FilePickerManager`, `SystemFilePicker.cpp`.
- `condition:!1` muncul 114x → pola feature-gating generik; toggle hardcore/template di halaman export sengaja dimatikan.
- HTML Editor tidak ada di split mana pun; aset random base APK berformat IAP (`00 49 41 50`), bukan UI.
- `ZipAndExportWorld` / `WorldExported` = kunci telemetry.
- objdump penuh >10 menit gagal; tidak ada r2/ghidra/capstone → enum numerik native tetap unknown.

### Analisis dependensi (dokumen baru, 04 Des 2026)
- File: `EXPORT_WORLD_MISSING_DEPENDENCIES_26.66.1.md` (490 baris, 16 bagian).
- Loader resource pack ada di native (`ResourcePackManager`, `ExternalContentManager`, `ResourceLoadManager`), TIDAK di DEX.
- Tidak ada JS/HTML/CSS di resource_packs; tidak ada loader JS dari pack.
- `vanilla.resourcePackOverrides` = `OreUI::ResourcePackOverridesFacet`, hanya `propertyData{name,value}` + `textureData{identifier,path}` untuk tema kontrol gameplay (bukti: gameplay-*.js @618400). Tidak bisa override HTML/JS/route.
- `vanilla.resourcePacks` = `ResourcePacksFacet_DEPRECATED` (aktivasi pak), beda fungsi.
- DDUi: `script_ui`/`vanilla_1.21.130` `ddui/root.brarchive` berisi `minecraft:ui-root` (`root_point:"minecraft:screen"`); JS gameplay pakai `vanilla.ddui.*` + `vanilla.CoreDataDrivenUIDefinitionQuery`. Tidak terbukti bisa menyuntik ke Edit World.
- KOREKSI?: `re=({when,children,condition=!0})=>p(when)===condition?children:null` → `condition:!1` = render saat when FALSE. Toggle template/hardcore TAMPIL di route template, tidak dinonaktifkan. Laporan lama sudah dikoreksi (§6.1, §10.5, §12.6).
- `__commands__` ada di native (1x) beserta `coreScreenReaderCommandGroup`, `vanillaStorageManagerCommandGroup`, `vanillaWorldStorageCommandGroup`.
- Native route: `OreUI::EntryPoints::*` + `RouteMatcher`; TIDAK ada `EntryPoints::ExportWorld`.
- JNI `Java_com_mojang_minecraftpe_FilePickerManager_nativeDirectoryPickResult` terkonfirmasi.

### Status
- Satu dokumen gabungan: `MINECRAFT_26.66_ORE_UI_EXPORT_RESEARCH.md` (1129 baris) — menggabungkan laporan utama + Bab 12 + Bab 13 (investigasi dependensi). File duplikat `EXPORT_WORLD_MISSING_DEPENDENCIES_26.66.1.md` telah dihapus sesuai permintaan.

---

# BAGIAN IV — Penelusuran celah lanjutan (permintaan "cari celah")

Investigasi tambahan ini dilakukan khusus untuk mencari kemungkinan celah yang belum dicakup di Bagian I–III. **Tidak ada mod/resource pack/kode yang dibuat.** Status memakai pengertian yang sama seperti sebelumnya.

## IV.1 Ringkasan

**Tidak ditemukan celah yang TERBUKTI berupa resource pack biasa untuk menjalankan Export World.** Enam kandidat ditelusuri; satu pun tidak lolos dari penghalang yang sudah dibuktikan. Dua kandidat (route langsung + bridge) tetap menjadi titik paling dekat secara konseptual, tetapi keduanya menuntut kode yang berjalan di view CoHTML — yang tidak bisa disediakan oleh resource pack.

## IV.2 Tabel kandidat celah

| Kandidat celah | Bukti dari APK | Status | Penghalang / alasan |
|---|---|---|---|
| Route `/export-world/:id/:type` dibuka langsung | Route terdaftar tanpa `prerequisites`/`disabledCached`; `Wwe` tanpa platform check; navigasi via `core:router:push` | **INDIKASI** | Membutuhkan pemicu `window.engine.trigger("core:router:push", ...)` dari kode di dalam view. Tidak ada pemicu yang demikian di resource pack. |
| `window.__commands__` dipanggil langsung | `io=(e,...t)=>vr.trigger(e,...t)`; `Bu()` binding; string `__commands__` di native | **TERBUKTI (di dalam view)** | Tidak ada mekanisme resource pack untuk mengeksekusi JavaScript di view CoHTML. |
| Override JSON UI lama `world_section.json` agar tombol export tampil | `export_world_button` dengan `ignored:"($pocket_edition or $export_disabled or not $file_picking_supported)"`; native punya `MinecraftScreenModel::generateFilePickerSettingsForExport` | **INDIKASI** | (a) Belum terbukti pack dapat menimpa isi `__brarchive/ui/settings_sections.brarchive`; (b) Edit World default = OreUI; (c) tech stack `JsonUI` tidak punya tombol pemicu di build 26.66; (d) variabel kondisi berasal dari native, bukan file pack. |
| DDUi custom screen memanggil export | `ddui/root.brarchive` punya `action`/`onClick`; `OreUI::DataDrivenUIDefinitionQuery` + `vanilla.ddui.*` | **TERBUKTI (terbatas)** | Semua `action`/`onClick` yang ditemukan hanya `closeAction`/`closeCommand`. Tidak ada action yang memanggil `exportWorld` atau command group export. |
| Intent/URI `minecraft://` atau `nativeProcessIntentUriQuery` | `MainActivity.processIntent` → JNI `nativeProcessIntentUriQuery(action, uri)`; string `minecraft://openStore/?getLayoutPage=` | **TERBUKTI (mekanisme), BELUM DIKETAHUI (untuk export)** | String `/export-world` tidak ditemukan di `libminecraftpe.so` (0 kemunculan). Tidak ada bukti URI dapat membuka route export. |
| Intent extra `SET_OPTIONS_FILE` menulis file opsi | `MainActivity.processIntent` menulis string ke `/storage/.../games/com.mojang/logs/options-test.txt` | **TERBUKTI (Java)** | File ditulis ke folder `logs/options-test.txt`; tidak ada bukti engine membacanya sebagai konfigurasi. Tidak ada kaitan dengan `screenTechStack` maupun export. |

## IV.3 Temuan tambahan yang relevan

1. **`getPreferredTechStackForScreen`** — string ini ada di `libminecraftpe.so` (~0x24c3cef) di dekat `vanilla.screenTechStack`. Bersama `selectTechStackForScreen`, ini menunjukkan facet tech stack memiliki getter/setter yang diekspos ke CoHTML. Namun tetap hanya bisa dipanggil dari kode di view, bukan dari resource pack. **TERBUKTI (keberadaan API), TIDAK DITEMUKAN (pemicu dari pack)**.
2. **`hbui/routes.json`** — string path konfigurasi route ada di native (~0x261e67d). `RouterConfigurationFactory::createRouterConfiguration` menerima `ResourcePackManager&`, `IFileAccess`, `Core::FileSystem`, dan `Core::Path`. **INDIKASI** bahwa resolusi file UI melibatkan resource pack, tetapi tidak ada bukti bahwa pack dapat mengganti `routes.json` atau menambah entri route. **BELUM DIKETAHUI**.
3. **`__brarchive`** — string ada di native (1 kemunculan) di dekat command group Realms. Tidak ada bukti bahwa resource pack user dapat menimpa arsip `__brarchive/ui/*.brarchive` milik vanilla. **BELUM DIKETAHUI**.
4. **Script API** — pencarian `@minecraft/server`, `server-ui`, `ScriptEvent`, `ScriptManager` pada dump string yang tersedia tidak menghasilkan bukti API yang dapat memanggil export. **TIDAK DITEMUKAN** dalam cakupan analisis ini.

## IV.4 Kesimpulan penelusuran celah

- **Resource pack murni:** tetap tidak ada celah yang terbukti. Kandidat JSON UI gagal karena tech stack + variabel kondisi + belum terbukti adanya override arsip; kandidat DDUi hanya menutup form; kandidat intent/options tidak terhubung ke export.
- **Mod sejati:** celah konseptual tetap **route langsung + `window.engine`/`__commands__`**, karena keduanya sudah ada di Android dan halaman export tidak digate. Namun celah ini menuntut eksekusi kode di dalam view CoHTML atau intervensi native/bundle — di luar resource pack standar dan di luar pekerjaan riset ini.
- **Yang perlu diuji runtime antesi kepastian:** apakah pack dapat menimpa `__brarchive/ui/*.brarchive`, apakah `nativeProcessIntentUriQuery` menerima route UI, dan apakah route export dapat dibuka dengan state world valid. Semua masih **BELUM DIKETAHUI / BUTUH RUNTIME**.

> Catatan: bagian ini hanya mendokumentasikan kemungkinan dan keterbatasannya. Tidak ada celah yang dinyatakan berfungsi tanpa bukti, dan tidak ada implementasi mod yang dibuat.

## IV.5 Pemeriksaan khusus: "pasang sebagai global resource saja"

Permintaan: apakah dengan mengaktifkan mod hanya sebagai **global resource pack** (paket resource yang berlaku untuk semua dunia) celah Export World menjadi bisa?

**Hasil penelusuran:**

| Yang diperiksa | Hasil |
|---|---|
| String `global resource`, `globalResource`, `global_pack`, `GlobalResource` di `libminecraftpe.so` dan DEX | **TIDAK DITEMUKAN** (kecuali noise `_GLOBAL__N_` dari namespace anonim C++, bukan konsep pack) |
| Apakah aktivasi global memberi hak tambahan pada isi pack | **TIDAK DITEMUKAN** — tidak ada cabang kode/string yang menunjukkan Resource Pack global boleh memuat JS/HTML/CSS atau mendaftarkan route/facet |
| `ResourcePackOverridesFacet` | Tetap hanya `propertyData` + `textureData` untuk kontrol gameplay |
| `DataDrivenUIDefinitionQuery(DefinitionType, string)` | Tetap query definisi UI, `action`/`onClick` yang ada hanya `closeAction`/`closeCommand` |
| `hbui.*` lewat `texts/*.lang` | **TERBUKTI** bekerja, dan berlaku global bila pack diaktifkan global — tetapi hanya mengubah teks |
| Tombol Export di Android | Tetap digate `cW(platform)`; tidak ada kaitan dengan cakupan aktivasi pack |

**Kesimpulan:** "Global" hanya mengubah **cakupan pemakaian** pack (semua dunia), bukan **kemampuan teknis** pack. Tidak ada bukti di APK 26.66.1 bahwa resource pack yang diaktifkan secara global mendapat akses ke bundle UI, route, atau fungsi native. Jadi jawabannya tetap: **tidak bisa** untuk Export World, meski dipasang sebagai global resource saja.

## IV.6 Koreksi: Behaviour Pack / Script API dan pertanyaan "tidak terdeteksi cheat"

**Koreksi terhadap IV.4 butir 4:** pencarian lama hanya memakai dump string yang sudah difilter, sehingga menyatakan Script API "TIDAK DITEMUKAN". Pemeriksaan langsung terhadap biner `libminecraftpe.so` menemukan modul script berikut: `@minecraft/server`, `@minecraft/server-ui`, `@minecraft/server-gametest`, `@minecraft/server-graphics`, `@minecraft/server-net`, `@minecraft/server-admin`, serta `ScriptManager`, `ScriptEngine`, `ScriptPlugin`, `ScriptEvent`, dan pola file `scripts/server-{}.0.0.js` / `scripts/server-alpha.js`. Jadi: **Script API ada (TERBUKTI)**.

Namun:

| Pertanyaan | Hasil |
|---|---|
| Apakah Script API mengekspos `exportWorld` / `exportWorldAsTemplate`? | **TIDAK DITEMUKAN** dalam cakupan string/simbol yang dianalisis. Fungsi export hanya muncul pada `OreUI::WorldStorageManagerFacet` → `WorldStorageHandler` → `FileArchiver`, bukan pada binding script. |
| Apakah behaviour pack bisa menjalankan kode di view CoHTML (`window.engine` / `__commands__`)? | **TIDAK DITEMUKAN** mekanismenya. Script API berjalan di engine script terpisah dari view CoHTML. |
| Apakah ada telemetri terkait export? | **TERBUKTI**: string `WorldExported`, `ZipAndExportWorld`, `OreUI::TelemetryFacet`, command group telemetry; juga `PlayIntegrity` di DEX dan `libpairipcore.so`. |
| Apakah bisa dijamin "tidak terdeteksi cheat"? | **TIDAK DAPAT DIBUKTIKAN / TIDAK SAYA BANTU**. Tidak ada bukti di APK yang mendukung klaim tersebut, dan menghindari deteksi bukan bagian dari analisis. |

**Kesimpulan revisi:** keberadaan Script API tidak mengubah kesimpulan utama — tidak ada API yang terbukti memanggil export dari behaviour pack. Telemetri yang terkait export memang ada, sehingga klaim "tidak terdeteksi" tidak mempunyai dasar dari APK.

## IV.7 Cara praktis export world tanpa mod (permintaan "cara mudah")

Catatan: ini **bukan** tombol Export World di Ore UI dan **bukan** mod. Ini jalur file-level yang didukung bukti path di APK.

**Bukti APK:**
- String native `games/com.mojang/minecraftWorlds` (~0x2d8c102) dan `minecraftWorlds/` (~0x276cdee).
- String `.mcworld` (~0x24c314e) dan pola intent `.mcworld` di AndroidManifest (dari dump UTF-16).
- `level.dat` muncul 21× di native; `world_icon.jpeg` juga ada.

**Kesimpulan bertahap:**

| Langkah | Status | Keterangan |
|---|---|---|
| Dunia Android disimpan di `.../games/com.mojang/minecraftWorlds/<folder-world>/` | TERBUKTI | Path ada di biner |
| Folder dunia berisi `level.dat` / `world_icon.jpeg` | INDIKASI | Nama file ada di native; struktur lengkap tidak dibaca satu per satu |
| `.mcworld` adalah format file world yang dikenal game | TERBUKTI (ekstensi & intent filter) | Struktur ZIP internal belum diverifikasi dari APK |
| Menyalin folder dunia lalu mengompresnya menjadi `.mcworld` dapat dipakai sebagai "export" | INDIKASI / BUTUH RUNTIME | Perlu uji apakah game mengimpor kembali file hasil kompresi |
| Di Android 11+, akses ke `Android/data/...` dibatasi SAF | BELUM DIKETAHUI dari APK | Ini batasan OS Android, bukan mekanisme game |

**Jalur termudah yang benar-benar didukung bukti:** gunakan fitur Export World bawaan pada edisi/platform yang menampilkannya (PC/Windows), atau salin folder dunia manual lewat file manager/ADB lalu kompres — bukan dengan mengubah APK, resource pack, atau behaviour pack.

Saya tidak membuat file `.mcworld`, tidak menyalin data dunia, dan tidak menjalankan game; ini hanya peta jalur berdasarkan analisis statis.

## IV.8 Transfer dunia berulang tanpa ADB (pertanyaan lanjutan)

Kebutuhan: memindahkan world secara berkala ketika ADB tidak bisa dipakai.

**Jalur resmi yang terbukti ada di APK 26.66.1:**

| Jalur | Bukti | Status | Catatan |
|---|---|---|---|
| Cloud sync | Route `/cloud-sync`; `OreUI::WorldCloudSyncFacet::syncWorld(string)`; `WorldCloudSyncCommandGroup` | TERBUKTI (komponen) | Butuh akun/layanan cloud; belum diuji apakah menghasilkan `.mcworld` lokal |
| Upload ke Realms | `OreUI::RealmWorldUploaderFacet`, `RealmWorldUploaderFacet_v2::uploadWorldToRealm(string,string)`, `uploadWorldToRealmTaskState` | TERBUKTI (komponen) | Butuh langganan/akses Realms |
| Download world/template | `OreUI::WorldPackagesFacet::_downloadWorld(...)`, `WorldTemplateOperationsFacet::downloadWorldTemplate(string)` | TERBUKTI (komponen) | Dipakai untuk mengambil world dari layanan |
| Backup world | `OreUI::WorldTransferFacet::backupWorld(string)` | TERBUKTI (simbol) | Tidak ada bukti bahwa ini menghasilkan file `.mcworld` yang bisa dipindah bebas |
| Export World tombol Ore UI | Gate `cW(platform)` | TERBUKTI | Android tidak menampilkannya; tidak bisa diaktifkan dari resource/behavior pack |

**Kesimpulan:** untuk transfer berulang tanpa ADB, jalur yang paling realistis adalah fitur **cloud/Realms bawaan game**, bukan mod. Namun apakah alur itu benar-benar menggantikan ekspor `.mcworld` lokal masih **BELUM DIKETAHUI / BUTUH RUNTIME**. Membuat mod untuk memaksa Export World tetap tidak punya dasar API yang terbukti di resource pack maupun behaviour pack; itu akan menuntut perubahan bundle/native yang berada di luar batas analisis ini.

## IV.9 Apakah memodifikasi komponen yang sudah ada bisa membuatnya berfungsi?

Pertanyaan: daripada menambah dari nol, bisakah mengubah elemen yang **sudah ada** di APK agar Export World jalan di Android?

**Jawaban teknis singkat:** secara logika, ya — jalurnya sudah ada di dalam APK, jadi mengubah bagian yang sudah ada akan lebih masuk akal daripada menambah API baru. Bukti:

| Elemen yang sudah ada | Offset / simbol | Efek jika diubah |
|---|---|---|
| `cW = e=>e===Ft.WIN32||e===Ft.UWP_GDK_PC` | `index-...js` ~667538 | Mengubah gate ini akan membuat tombol Export dirender di Android |
| `showExportButton=P` di `pSe` | ~1810498 / ~1817925 | Tombol General muncul |
| `f=k(e=>e&&p,[p],[m])` di `$Ce` | ~1871602 | Tombol Debug muncul |
| `vanilla.worldOperations.exportWorld[AsTemplate]` | ~629400 / ~1916268 | Fungsi ekspor sudah terikat dan siap dipanggil |
| `Wwe` | ~1915907 | Tidak punya platform check, jadi halaman export bisa jalan |

**Namun ini adalah patch bundle/APK, bukan resource pack, bukan behaviour pack, dan bukan konfigurasi global.** Ini termasuk operasi yang dilarang dalam aturan riset Anda (jangan patch APK, jangan ubah library native, jangan buat mod pada tahap riset). Karena itu saya tidak melakukan dan tidak memberikan langkah patch-nya.

**Catatan integritas:** APK memuat `PlayIntegrity` (DEX: `PlayIntegrity.java`, `nativeSetIntegrityToken`) dan `libpairipcore.so`. Saya tidak punya bukti bahwa modifikasi akan terdeteksi atau tidak, dan saya tidak membantu soal menghindari deteksi.

**Kesimpulan:** "memodifikasi yang sudah ada" secara teknis lebih memungk daripada menambah fitur baru, tetapi itu keluar dari ruang lingkup resource pack/behaviour pack dan dari batas riset yang disepakati. Tidak ada jalur mod resmi yang terbukti di APK 26.66.1.

## IV.10 Klarifikasi: "mengubah yang sudah ada memakai resource pack"

Maksud pertanyaan: bisakah resource pack mengubah komponen yang sudah ada (misalnya `cW`, `pSe`, `Wwe`) tanpa patch APK?

**Jawaban: TIDAK.** Alasannya bukan karena komponennya tidak ada, melainkan karena **resource pack tidak punya jalur ke file itu**.

| Fakta | Bukti |
|---|---|
| Bundle UI ada di `assets/assets/gui/dist/hbui/`, bukan di `resource_packs/` | `install_pack.apk` ZIP listing |
| Native memakai path root `gui/dist/` dan `gui/dist/hbui/fonts`, serta `/hbui/index.html` | string native @0x26bb70e, @0x2737dff, @0x2c3e38e |
| Nama facet/route yang dipakai pack adalah `texts/`, `textures/ui/`, `ddui/`, `__brarchive/` | inventory pack |
| Tidak ada string/mekanisme yang menunjukkan pack dapat menimpa `/hbui/*.js`, `routes.json`, atau `atlas.json` | pencarian terarah: TIDAK DITEMUKAN |

Jadi:
- Mengubah file yang **ada di dalam pack** (mis. `texts/*.lang`) hanya mengubah **teks**.
- Mengubah `world_section.json` (JsonUI) hanya berpengaruh jika layar memakai tech stack JsonUI, dan itu pun tidak mengubah `cW` di bundle OreUI.
- `cW`, `showExportButton`, `Wwe`, dan `exportWorld` berada di bundle/native — **tidak bisa disentuh resource pack**.

Kesimpulan: tidak ada perbedaan antara "menambah" dan "mengubah yang sudah ada" lewat resource pack — keduanya tidak mencapai kode yang menentukan tombol Export.

## IV.11 Konteks Android 13+: akses data aplikasi lain

Ini adalah perilaku platform Android umum, bukan bukti dari APK Minecraft, tetapi menjelaskan kendala transfer world tanpa ADB.

| Mekanisme | Dapat mengakses `Android/data/<paket lain>` di Android 13+? |
|---|---|
| File API biasa dari aplikasi lain | TIDAK — sandbox + scoped storage |
| `READ_EXTERNAL_STORAGE` | TIDAK untuk app-specific dir paket lain (hanya media) |
| SAF `ACTION_OPEN_DOCUMENT_TREE` | Umumnya TIDAK untuk `Android/data` milik paket lain (dibatasi sistem) |
| `MANAGE_EXTERNAL_STORAGE` ("All files access") | Mungkin, tetapi izin khusus Play dan tidak selalu tersedia/otoatis |
| ContentProvider/FileProvider yang diekspor aplikasi pemilik | YA, jika aplikasi pemilik mengizinkan URI grant |
| ADB (USB debugging) | YA bila diizinkan perangkat — ini yang kadang terkendala pengguna |
| Root / device-owner | YA, di luar kondisi normal |

Implikasi untuk Minecraft: folder `.../Android/data/com.mojang.minecraftpe/files/games/com.mojang/minecraftWorlds` adalah data app-specific. Aplikasi file manager biasa di Android 13+ umumnya **tidak bisa** membacanya tanpa bantuan mekanisme di atas. Ini menjelaskan mengapa jalur "salin folder manual" sering gagal pada device tanpa ADB/root, dan mengapa fitur bawaan game (SAF melalui `FilePickerManager`) atau cloud/Realms menjadi jalur yang lebih realistis.

Catatan: status ini adalah pengetahuan platform umum, bukan temuan statis dari APK 26.66.1; perilaku pasti dapat berbeda menurut OEM/versi Android dan perlu diuji runtime.

## IV.12 Arah solusi untuk NBT editor Android tanpa ADB

Konteks: pengguna ingin mengedit world MCPE di HP tanpa ADB; Android 13+ melarang aplikasi lain membaca `Android/data/com.mojang.minecraftpe/...`, dan mod/resource pack tidak bisa menambah Export.

**Bukti APK yang bisa dipakai:**

| Mekanisme | Bukti | Status |
|---|---|---|
| Minecraft bisa membagikan file lewat Android share sheet | `MainActivity.shareFile(subject,title,path)` → `FileProvider.getUriForFile()` → `Intent ACTION_SEND` + `EXTRA_STREAM`; authority `com.mojang.minecraftpe.fileprovider` (`grantUriPermissions=true`, `exported=false`) | TERBUKTI |
| Facet `vanilla.share` punya method `shareFile(title,text,filePath)` | `oi("vanilla.share")` @621062; pemakaian @1187317 | TERBUKTI |
| Namun pemakaian `shareFile` yang ditemukan hanya untuk **screenshot** Realms Stories | `H6.ShareToExternal` dengan `t.filePath` dari screenshot | TERBUKTI (terbatas) — berbagi world TIDAK DITEMUKAN |
| Format `.mcworld` dikenalAndroid | intent filter `.mcworld` di manifest; string `.mcworld` di native | TERBUKTI |
| Cloud/Realms transfer | `syncWorld`, `uploadWorldToRealm`, `_downloadWorld`, `downloadWorldTemplate` | TERBUKTI (komponen), BUTUH RUNTIME untuk hasil `.mcworld` |

**Solusi yang realistis untuk aplikasi NBT editor (bukan mod):**

1. **Posisikan aplikasi sebagai pembaca/penulis `.mcworld` dari share/SAF, bukan pembaca folder privat Minecraft.**
   - Daftarkan `ACTION_SEND` (mime `*/*` atau `application/octet-stream`) dan/atau `ACTION_OPEN_DOCUMENT` untuk `.mcworld`.
   - User mendapat file `.mcworld` dari jalur resmi: Export di edisi PC/Windows, cloud/Realms, atau file yang sudah ada di storage bersama.
   - Aplikasi mengedit NBT lalu menulis file `.mcworld` baru; user mengimpor kembali lewat game.
   - Status: TERBUKTI secara mekanis dari sisi Android; **belum terbukti** Minecraft bisa langsung share world file (baru screenshot).

2. **Jika harus langsung membaca folder game di HP yang sama:**
   - `MANAGE_EXTERNAL_STORAGE` ("All files access") — perlu diuji apakah `Android/data` benar-benar terbuka di perangkat/OEM Anda.
   - Shizuku / wireless debugging (setup sekali, bukan ADB kabel terus-menerus) — memberi izin shell-like ke aplikasi. Perlu persetujuan pengguna dan dukungan OEM.
   - Root — di luar skenario normal.
   - Status: BELUM DIKETAHUI / tergantung perangkat; ini bukan fitur resource pack dan bukan dari APK Minecraft.

3. **Jembatan cloud/Realms** — sinkronkan world ke layanan, lalu ambil file di perangkat/PC yang bisa export, lalu pindahkan `.mcworld` ke storage bersama untuk dibaca aplikasi Anda. Status: komponen TERBUKTI, hasil akhir BUTUH RUNTIME.

**Kesimpulan:** solusi paling kuat secara teknis adalah mengubah model aplikasi: jangan baca data privat Minecraft; terima `.mcworld` lewat `ACTION_SEND`/SAF. Ini memakai mekanisme yang terbukti ada di APK, tidak memerlukan mod, patch, atau akses lintas-aplikasi yang dilarang Android 13+.

# BAGIAN V — Analisis versi baru 1.26.70.3

## V.1 Identitas

| Item | 26.66.1 | 26.70.3 |
|---|---|---|
| XAPK | `Minecraft_1.26.66.1.xapk` (1.075 GB) | `Minecraft_1.26.70.3.xapk` (1.064 GB) |
| version_name | 1.26.66.1 | 1.26.70.3 |
| version_code | 972606601 | 972607003 |
| target/min SDK | 36 / 32 | 36 / 32 |
| package | com.mojang.minecraftpe | com.mojang.minecraftpe |
| Split | sama 6plit | sama 6plit |

## V.2 Perubahan bundle UI

| File | 26.66.1 | 26.70.3 | Status |
|---|---|---|---|
| `index-*.js` | 2.464.403 B | 2.510.911 B | Berubah (hash beda) |
| `routes.json` | 10.649 B, 125 route | 11.328 B, 130 route | Berubah (+5 route) |
| `atlas.json` | 39.622 B | 66.356 B | Berubah |
| `assets/` | 1232 file | 631 file | Berkurang |
| `en_US.lang` | export keys ada | export keys masih ada (baris ~960, 1345–1364, 1411–1412) | Tidak dihapus |

## V.3 Gate Export World — TIDAK berubah secara fungsional

| Aspek | 26.66.1 | 26.70.3 |
|---|---|---|
| Fungsi gate | `cW = e=>e===Ft.WIN32||e===Ft.UWP_GDK_PC` (~667538) | `WO = e=>e===ei.WIN32||e===ei.UWP_GDK_PC` (~617295), alias `zO=WO` |
| Sumber platform | `oi("core.deviceInformation")` | `or("core.device.platform", cr())` → hook `Md()` (~248245) |
| `showExportButton` | `P=k(e=>cW(e.platform),[],[Fo(ci)])` (~1810498) | `w=T(e=>WO(e),[],[Md()])` (~1834710) |
| Tombol General | `pSe`, `data-testid="general-export-world-button"` | `Jve` dengan struktur sama (~1842124) |
| Tombol Debug | `data-testid="debug-export-template-button"` | Masih ada (~1898608) |
| Route export | `/export-world/:id/:type` | Masih ada, component `PCe` (~2507429) |
| Halaman export | `Wwe` | `PCe` (~1940850), logika `exportWorld/exportWorldAsTemplate` identik |
| Enum flags/result/status | `qD/QD/ZD` | `FR/DR/_R` (nilai tidak dicek ulang, pola sama) |
| Render bersyarat | `re=({when,condition=!0})...`, `condition:!1` 114× | `condition:!1` masih 114× |

**Kesimpulan gate:** hanya nama internal/alias yang berubah. Android (`GOOGLE=1`) tetap **tidak memenuhi** `WIN32/UWP_GDK_PC`. Tombol Export tetap tidak dirender.

## V.4 Native & resource pack

| Aspek | Hasil 26.70.3 |
|---|---|
| `WorldStorageManagerFacet::exportWorld/exportWorldAsTemplate` | Masih ada (string/simbol) |
| `WorldStorageHandler`, `FileArchiver`, `WorldExported`, `ZipAndExportWorld` | Masih ada |
| `Java_com_mojang_minecraftpe_FilePickerManager_nativeDirectoryPickResult` | Masih ada |
| `__commands__`, `vanilla.worldOperations` | Masih ada |
| `vanilla.resourcePackOverrides`, `vanilla.resourcePacks`, `vanilla.screenTechStack`, `vanilla.ddui.screenId` | Masih ada |
| Baru: `globalResourcePacks` | String ada di native, **tetap tidak ada bukti** pack global boleh memuat JS/HTML/route |
| Baru: `commands.reload.ddui.success` | String command DDUi; tidak ada bukti bisa memanggil export |
| JsonUI `world_section.json` | `ignored:"($pocket_edition or $export_disabled or not $file_picking_supported) and not $education_edition)"` — **tidak berubah** |
| Integritas | `AndroidPlayIntegrityCheck`, `PlayIntegrity`, `libpairipcore.so` masih ada |

## V.5 Dampak untuk rencana Anda

- **Tidak ada perubahan yang membantu:** gate, route, facet, picker, dan batasan resource pack tetap seperti 26.66.1.
- Jalur yang masih sama: tombol tersembunyi di Android; route ada tetapi butuh pemicu dari view; export callable hanya dari `window.engine`/`__commands__` di bundle.
- Jalur praktis tetap: edisi Windows/PC, cloud/Realms, atau SAF/Share untuk file `.mcworld` di aplikasi NBT editor Anda.
- Belum diuji runtime: apakah `globalResourcePacks` atau `commands.reload.ddui.success` membuka kemampuan baru; status **BELUM DIKETAHUI**.

> Versi baru dianalisis secara statis. Tidak ada APK yang diubah, tidak ada mod/resource pack yang dibuat.
