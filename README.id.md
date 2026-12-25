<p align="center">
  <img src="./assets/banner.svg" alt="Spotrust — patcher Spotify desktop berbasis Rust" width="900">
</p>

# Spotrust

**Patcher pemblokir iklan bergaya SpotX untuk klien Spotify desktop — ditulis dalam Rust.**

Spotrust mem-patch bundle `xpui.spa` milik Spotify langsung di disk: ia menambahkan
patch pemblokir iklan dan perilaku premium ke JavaScript/CSS yang sudah diminifikasi,
menyuntikkan helper runtime kecil, dan menyimpan cadangan file asli sehingga semuanya
bisa dibatalkan dengan satu perintah. Hasilnya satu binary native — tanpa PowerShell,
tanpa Node.js, tanpa dependensi runtime.

<p align="center">
  <img src="https://img.shields.io/badge/Rust-1.x-fb923c?logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/Windows-macOS-Linux-7dd3fc" alt="Platforms">
  <img src="https://img.shields.io/badge/dependencies-zero-2dd4bf" alt="Zero dependencies">
  <img src="https://img.shields.io/badge/license-MIT-7dd3fc" alt="MIT">
</p>

<p align="center">
  <a href="../README.md">English</a> &nbsp;•&nbsp;
  <b>Bahasa Indonesia</b>
</p>

<p align="center">
  <a href="#fitur">Fitur</a> &nbsp;•&nbsp;
  <a href="#cara-kerja">Cara kerja</a> &nbsp;•&nbsp;
  <a href="#patch">Patch</a> &nbsp;•&nbsp;
  <a href="#kebutuhan">Kebutuhan</a> &nbsp;•&nbsp;
  <a href="#instalasi--build">Instalasi</a> &nbsp;•&nbsp;
  <a href="#penggunaan">Penggunaan</a> &nbsp;•&nbsp;
  <a href="#keamanan">Keamanan</a> &nbsp;•&nbsp;
  <a href="#pengembangan">Pengembangan</a> &nbsp;•&nbsp;
  <a href="#lisensi">Lisensi</a>
</p>

---

## Fitur

- **Spotify bebas iklan** — iklan banner, iklan di Home, dan banner iklan audio dihilangkan
- **Status mirip premium** — override product state membuka perilaku katalog premium
- **UI upgrade disembunyikan** — tombol "Upgrade to Premium" dan entri menunya hilang
- **Tanpa telemetri / logging** — pelaporan Sentry dan endpoint logging dinetralkan
- **Pembersihan Home (opsional)** — `--hide-podcasts` menyembunyikan rak podcast, episode, dan audiobook di Home
- **Override cache** — `--cache-limit <MB>` menaikkan batas cache penyimpanan offline Spotify (500–20000 MB)
- **Backup & restore satu perintah** — `xpui.spa.spotrust.bak` identik byte-per-byte dengan aslinya
- **Verifikasi & status** — memeriksa integritas arsip, marker, file helper, dan tautan `index.html` setelah patching
- **Idempoten** — menjalankan `patch` lagi akan memulihkan backup lebih dulu lalu menerapkan ulang dengan bersih

## Cara kerja

Spotify mengirim UI-nya sebagai arsip ZIP (`xpui.spa`) yang berisi `xpui.js`, `xpui.css`,
`index.html`, dan ratusan chunk route. Spotrust:

1. Mencari instalasi Spotify (`%APPDATA%\Spotify` secara default, atau `--path <dir>`).
2. Membaca `Apps\xpui.spa` dan menyimpan backup sebagai `Apps\xpui.spa.spotrust.bak` (hanya sekali; file yang sudah dipatch tidak pernah menimpanya).
3. Menerapkan patch regex ke `xpui.js` / `xpui.css` hasil dekompresi (pola disematkan dari `data/patches.json` saat build).
4. Menyuntikkan `spotrust/spotrust.js` dan `spotrust/spotrust.css` ke dalam arsip serta menambahkan tag `<link>`/`<script>`-nya ke `index.html`.
5. Menulis arsip secara atomik (file sementara + rename) lalu memverifikasi hasilnya.

Helper `spotrust/spotrust.js` yang disuntikkan itulah yang bekerja saat runtime: menyembunyikan
slot iklan di `/`, menghapus dialog upsell premium, dan (dengan `--hide-podcasts`)
menyembunyikan rak podcast, episode, serta audiobook di tampilan Home.

## Patch

| Grup | Yang diubah |
|------|-------------|
| `free.fullscreen` | Membuat Spotify memperlakukan akun `"free"` sebagai `"premium"` pada pemeriksaan tipe akun |
| `free.emptyblock` | Menghentikan klien mengaktifkan blok banner iklan (`adsEnabled`) |
| `free.playlistsponsor` | Menonaktifkan payload sponsorship playlist |
| `VariousJs.banner_home` | Memaksa reducer premium state menjadi `true` (tanpa iklan banner di Home) |
| `VariousJs.sentry` | Menonaktifkan pelaporan galat Sentry |
| `VariousJs.disablelog` | Menghentikan pengiriman pesan log yang tertunda |
| `VariousJs.upgradeButton` | Menyembunyikan tombol upgrade (media query min-width didorong keluar jangkauan) |
| `VariousJs.upgradeMenu` | Membuat komponen menu upgrade tidak merender apa pun |
| `VariousJs.mock` | Mengalihkan endpoint `/mock/list` ke `/localhost/list` |
| `VariousJs.hideEmptyYourEpisodes` | Menampilkan rak "Your Episodes" yang kosong |
| `VariousJs.GenreHubHashFix` | Membuat permintaan hash genre-hub mengabaikan query pencarian |
| `others.collaboration` | Menyembunyikan izin "Invite collaborators" |
| `others.searchFixes` | Memperbaiki crash ketika sebuah tipe pencarian tidak punya pemetaan hasil |
| `VariousJs.product_state` | Mengganti product state ke konfigurasi premium |
| `others.ForcedExp` | Nilai eksperimen paksaan (override remote config) |
| `xpui.css` additions | Menyembunyikan subfeed / panah carousel dan memperbaiki offset scrollbar |

Patch **digerbangi berdasarkan isi, bukan nomor versi**: setiap patch lebih dulu mencari
substring literal di dalam bundle dan dilewati (serta dilaporkan sebagai dilewati) bila
build tersebut tidak memuatnya. Jadi versi Spotify yang lebih baru maupun lebih lama tetap
berjalan selama kode di sekitar target masih cocok.

## Kebutuhan

- Windows, macOS, atau Linux dengan klien Spotify desktop terpasang
- Untuk build dari source: Rust 1.85+ (edition 2024) dan Cargo — tidak butuh toolchain lain

## Instalasi / build

```powershell
# build binary release
cargo build --release

# binary muncul di target\release\spotrust.exe
# opsional, salin ke salah satu folder di PATH, mis.
copy target\release\spotrust.exe "$env:USERPROFILE\bin\spotrust.exe"
```

Menjalankan langsung dari source tanpa instalasi:

```powershell
cargo run --release -- patch
```

## Penggunaan

> Blok di bawah adalah terjemahan dari keluaran `spotrust help`; teks bantuan yang
> dicetak binary tetap dalam bahasa Inggris. Nama perintah dan opsi tidak berubah.

```text
spotrust [--path <dir Spotify>] <perintah> [opsi]

Perintah:
  patch     Cadangkan xpui.spa, terapkan patch, suntikkan helper, verifikasi
  restore   Pulihkan xpui.spa asli dari backup
  status    Tampilkan status patch, info backup, dan entri arsip
  verify    Periksa bahwa arsip yang sudah dipatch masih utuh
  path      Cetak direktori Spotify yang akan dipakai
  help      Tampilkan bantuan
  version   Cetak versi
```

### Patch

```powershell
# patch instalasi Spotify default (meminta konfirmasi)
spotrust patch

# lewati prompt konfirmasi
spotrust patch -y

# sekaligus sembunyikan rak podcast/episode/audiobook di Home
spotrust patch --hide-podcasts

# naikkan batas cache offline ke 4 GB dan pertahankan tombol upgrade
spotrust patch --cache-limit 4000 --no-hide-upgrade

# lokasi instalasi bukan default
spotrust --path "D:\Spotify" patch -y

# membuat salinan terpatch baru tanpa memulihkan backup saat mem-patch ulang
# (selalu memulihkan backup murni lebih dulu, lalu menerapkan patch lagi)
spotrust patch -y
```

Opsi:

| Opsi | Keterangan |
|------|------------|
| `-p, --path <dir>` | Direktori instalasi Spotify (default: `%APPDATA%\Spotify`) |
| `--hide-podcasts` | Sembunyikan rak podcast, episode, dan audiobook di Home |
| `--no-hide-upgrade` | Biarkan tombol "Upgrade to Premium" tetap terlihat |
| `--cache-limit <MB>` | Override cache penyimpanan, 500–20000 (default: 500) |
| `--no-stop` | Jangan tutup `Spotify.exe` yang sedang berjalan sebelum patching |
| `-y, --yes` | Jangan minta konfirmasi |

Spotify yang sedang berjalan akan ditutup sebelum patching agar arsipnya tidak terkunci;
jalankan lagi setelah perintah selesai.

### Restore

```powershell
spotrust restore                 # kembalikan xpui.spa asli (backup tetap disimpan)
spotrust restore --remove-backup # sekaligus hapus backup setelahnya
```

### Inspeksi

```powershell
spotrust status   # sudah dipatch / belum, ukuran backup, status helper
spotrust verify   # arsip terbaca, marker, file helper, tautan index.html, aturan css
spotrust path     # cetak direktori Spotify yang terdeteksi
```

Kode keluar: `0` berhasil, `1` galat runtime (Spotify tidak ditemukan, patch gagal, tidak ada
yang bisa dipulihkan), `2` argumen CLI tidak valid.

## Keamanan

- Backup dibuat sekali dari `xpui.spa` yang murni dan tidak pernah ditimpa selama masih ada; `patch` selalu memulihkannya sebelum menerapkan patch lagi.
- `restore` mengembalikan byte asli secara persis (diverifikasi oleh tes).
- Jika Spotify melakukan update dan mengganti `xpui.spa`, `status` menampilkan `not patched (backup ready)` — jalankan `spotrust patch` lagi setelah update.
- Tidak ada yang disentuh di luar direktori `Apps` milik Spotify. Tanpa perubahan setting, tanpa panggilan jaringan, tanpa proses latar.

## Pengembangan

```powershell
cargo test                               # 13 tes (5 unit + 8 integrasi CLI)
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

```
src/
  main.rs          CLI: parsing argumen, prompt konfirmasi, perintah
  lib.rs           API tingkat tinggi patch / restore / status / verify
  patch.rs         mesin patch, injeksi CSS/HTML, konfigurasi helper
  rewriter.rs      penggantian regex dengan template $1/$&/$$
  backup.rs        deteksi status backup, penulisan atomik, restore
  paths.rs         resolusi dan validasi direktori Spotify
  zipfile.rs       pembaca/penulis ZIP minimal (entri stored + deflate)
  patches_data.rs  hasil generate: pola tersemat dari data/patches.json + tambahan CSS
  sample.rs        fixture xpui.spa sintetis untuk tes
  helper/          runtime helper: spotrust.js, spotrust.css
data/patches.json  definisi patch (sumber kebenaran untuk pola)
tools/gen_patches.py  menghasilkan ulang src/patches_data.rs dari data/patches.json
tests/cli.rs       tes end-to-end terhadap binary terpasang dan arsip sintetis
```

Pola JavaScript di `data/patches.json` berasal dari
[SpotX-Official/SpotX](https://github.com/SpotX-Official/SpotX) (MIT); Spotrust
mengimplementasikan ulang patcher-nya sendiri dalam Rust dan mempertahankan semantik
patch yang sama. Tidak berafiliasi dengan Spotify maupun SpotX.

Diuji pada Spotify 1.3.13.2972 di Windows: 10 grup patch diterapkan, 5 grup yang
digerbangi versi dilewati, `xpui.js` hasil patch lolos `node --check`, `verify`
melaporkan kondisi sehat.

## Lisensi

MIT — lihat [LICENSE](LICENSE).
