<p align="center">
  <img src="./assets/banner.svg" alt="Spotrust — patcher Spotify desktop bertenaga Rust" width="900">
</p>

<p align="center">
  <a href="./README.md">English</a> &nbsp;|&nbsp; <b>Bahasa Indonesia</b>
</p>

# Spotrust

**Patcher ad-block bergaya SpotX untuk klien desktop Spotify — ditulis dalam Rust.**

Spotrust mem-patch bundle `xpui.spa` milik Spotify langsung di disk: ia menambahkan patch ad-block dan perilaku premium ke JavaScript/CSS yang sudah diminifikasi, menyuntikkan helper runtime kecil, dan menyimpan cadangan file asli sehingga semuanya bisa dibatalkan dengan satu perintah.

Spotrust juga dirancang untuk berdampingan dengan **SpotX**: pada klien yang sudah ter-patch SpotX ia membangun ulang dari `Apps\xpui.bak` bersih milik SpotX (atau menambal di atasnya tanpa duplikasi bila file itu tidak ada), dan pengguna Windows bisa mem-patch atau me-restore lewat launcher `.bat` sekali klik bergaya SpotX — `Spotrust.bat`, `Spotrust_Auto.bat`, `Uninstall.bat` — yang selalu mengambil dan mengganti binary rilis terbaru dan, di PC yang belum punya Spotify, memasang build Spotify yang diketahui cocok terlebih dahulu.

<p align="center">
  <img src="https://img.shields.io/badge/Rust-1.x-fb923c?logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/Windows--macOS--Linux-7dd3fc" alt="Platform">
  <img src="https://img.shields.io/badge/tanpa-dependensi-2dd4bf" alt="Tanpa dependensi">
  <img src="https://img.shields.io/badge/lisensi-MIT-7dd3fc" alt="MIT">
  <img src="https://img.shields.io/badge/SpotX-compatible-2dd4bf" alt="SpotX compatible">
  <a href="https://github.com/ImRutz/Spotrust/releases/latest"><img src="https://img.shields.io/github/v/release/ImRutz/Spotrust?color=fb923c&label=release" alt="Rilis terbaru"></a>
  <a href="https://github.com/ImRutz/Spotrust/pkgs/container/spotrust"><img src="https://img.shields.io/badge/ghcr.io-imrutz%2Fspotrust-2496ed?logo=github&logoColor=white" alt="GitHub Packages"></a>
</p>

<p align="center">
  <a href="#fitur">Fitur</a> &nbsp;•&nbsp;
  <a href="#cara-kerja">Cara kerja</a> &nbsp;•&nbsp;
  <a href="#patch-yang-tersedia">Patch</a> &nbsp;•&nbsp;
  <a href="#kebutuhan">Kebutuhan</a> &nbsp;•&nbsp;
  <a href="#instalasi--build">Instalasi</a> &nbsp;•&nbsp;
  <a href="#penggunaan">Penggunaan</a> &nbsp;•&nbsp;
  <a href="#keamanan">Keamanan</a> &nbsp;•&nbsp;
  <a href="#pengembangan">Pengembangan</a> &nbsp;•&nbsp;
  <a href="#lisensi">Lisensi</a>
</p>

---

## Fitur

- **Spotify bebas iklan** — iklan banner, iklan beranda, dan slot iklan audio di-patch agar hilang (rewrite JS/CSS plus patch binary native pada `Spotify.exe`)
- **Patch binary native** — 5 patch in-place berukuran tetap pada `Spotify.exe` menonaktifkan deskriptor slot iklan, endpoint telemetri iklan, dan auto-updater (backup: `Spotify.exe.spotrust.bak`)
- **Status mirip premium** — override product state membuka perilaku katalog premium
- **UI upgrade disembunyikan** — tombol dan entri menu "Upgrade to Premium" menghilang
- **Tanpa telemetri / logging** — pelaporan Sentry dan endpoint logging dinetralkan
- **Pembersihan beranda (opsional)** — `--hide-podcasts` menyembunyikan rak podcast, episode, dan audiobook di Beranda
- **Override cache** — `--cache-limit <MB>` menaikkan batas cache penyimpanan offline Spotify (500–20000 MB)
- **Backup & restore satu perintah** — `xpui.spa.spotrust.bak` dan `Spotify.exe.spotrust.bak` identik byte-per-byte dengan file aslinya
- **Verifikasi & status** — memeriksa integritas arsip, marker, file helper, tautan `index.html`, dan patch binary `Spotify.exe` setelah patching
- **Idempoten** — menjalankan `patch` lagi akan memulihkan backup terlebih dahulu lalu menerapkan ulang patch dengan bersih
- **Ramah SpotX** — mendeteksi klien yang ter-patch SpotX, memakai `Apps\xpui.bak` bersih milik SpotX sebagai basis, dan melewati patch yang sudah terpasang alih-alih menduplikasinya
- **Launcher `.bat` sekali klik** — `Spotrust.bat`, `Spotrust_Auto.bat`, dan `Uninstall.bat` (meniru launcher SpotX) mengambil `spotrust.exe` terbaru dari rilis, mengganti salinan lokal, memasang Spotify dulu bila belum ada, lalu menjalankannya
- **Gagal dengan aman** — patch pertama yang gagal di-rollback: backup dihapus dan `xpui.spa` dibiarkan utuh

## Cara kerja

Spotify mengirim UI-nya sebagai arsip ZIP (`xpui.spa`) yang berisi `xpui.js`, `xpui.css`, `index.html`, dan ratusan chunk rute. Spotrust:

1. Mencari instalasi Spotify (`%APPDATA%\Spotify` secara default, atau `--path <dir>`).
2. Membaca `Apps\xpui.spa` dan menyimpan backup sebagai `Apps\xpui.spa.spotrust.bak` (hanya sekali, tidak pernah ditimpa oleh file yang sudah di-patch).
3. Menerapkan patch regex ke file `xpui.js` / `xpui.css` yang sudah didekompresi (pola tertanam dari `data/patches.json` saat build).
4. Menyuntikkan `spotrust/spotrust.js` dan `spotrust/spotrust.css` ke dalam arsip dan menambahkan tag `<link>`/`<script>`-nya ke `index.html`.
5. Menulis arsip secara atomik (file sementara + rename) lalu memverifikasi hasilnya.
6. Menerapkan patch binary berukuran tetap pada `Spotify.exe` di tempat (file asli disimpan sekali sebagai `Spotify.exe.spotrust.bak`), lalu memverifikasi arsip dan executable sekaligus.

Helper `spotrust/spotrust.js` yang disuntikkan itulah yang berjalan saat runtime: ia menyembunyikan slot iklan di `/`, menghapus dialog upsell premium, dan (dengan `--hide-podcasts`) menyembunyikan rak podcast, episode, dan audiobook di tampilan Beranda.

## Patch yang tersedia

| Grup | Apa yang diubah |
|------|-----------------|
| `free.fullscreen` | Membuat Spotify memperlakukan akun `"free"` sebagai `"premium"` pada pengecekan tipe akun |
| `free.emptyblock` | Mencegah klien mengaktifkan blok banner iklan (`adsEnabled`) |
| `free.playlistsponsor` | Menghapus penempatan playlist bersponsor (`allSponsorships`) di `xpui-routes-playlist.js` dan `playlist-leavebehinds.js` |
| `VariousJs.banner_home` | Memaksa reducer premium state menjadi `true` (tanpa iklan banner beranda) |
| `VariousJs.sentry` | Menonaktifkan pelaporan error Sentry |
| `VariousJs.disablelog` | Menghentikan pengiriman pesan log yang tertunda |
| `VariousJs.upgradeButton` | Menyembunyikan tombol upgrade (media query min-width dinaikkan di luar jangkauan) |
| `VariousJs.upgradeMenu` | Membuat komponen menu upgrade tidak merender apa pun |
| `VariousJs.mock` | Mengalihkan endpoint `/mock/list` ke `/localhost/list` |
| `VariousJs.hideEmptyYourEpisodes` | Menampilkan rak "Your Episodes" yang kosong |
| `VariousJs.GenreHubHashFix` | Membuat permintaan hash genre-hub mengabaikan query pencarian |
| `others.collaboration` | Menyembunyikan izin "Invite collaborators" |
| `others.searchFixes` | Memperbaiki crash saat sebuah tipe pencarian tidak memiliki pemetaan hasil |
| `VariousJs.product_state` | Meng-override product state ke konfigurasi premium |
| `others.ForcedExp` | Nilai eksperimen paksa (override remote config) |
| `xpui.css` additions | Menyembunyikan subfeed / panah carousel dan memperbaiki offset scrollbar |

### Patch binary pada `Spotify.exe`

Iklan audio bukan sekadar urusan UI: executable-nya sendiri membawa deskriptor slot
iklan yang memintanya. Spotrust menulis ulang bagian itu di tempat dengan ukuran file
tetap sama (hanya 13 byte yang berubah pada build 1.2.63.394) sehingga image PE tetap valid:

| Patch | Apa yang diubah |
|-------|-----------------|
| `others.binary.block_update` | Mengubah endpoint updater `desktop-update/v2/update` menjadi `desktop-update/v7/update`, sehingga auto-update tidak lagi menarik build split-layout |
| `others.binary.block_slots` | Mengubah deskriptor slot iklan `slots` (sebelum `override_url` / `queued_ads`) menjadi `slot}`, sehingga slot iklan tidak pernah diminta |
| `others.binary.block_slots_2` | Perubahan yang sama untuk deskriptor `slots...state` |
| `others.binary.block_slots_3` | Mengubah deskriptor ad-fetch `?payload=` menjadi `}payload=` |
| `others.binary.block_gabo` | Mengarahkan endpoint telemetri iklan `gabo-receiver-service` ke `dodo-receiver-service` (semua kemunculan) |

Setiap patch binary diperiksa dengan cara yang sama seperti patch JS: bila polanya tidak
ada di executable tersebut ia dilaporkan dilewati, dan bila byte targetnya sudah ada ia
dilaporkan sudah diterapkan. Patch binary yang akan mengubah ukuran file ditolak alih-alih
menulis executable yang rusak.

Patch **dibatasi versi berdasarkan konten, bukan berdasarkan nomor versi**: setiap patch lebih dulu mencari substring literal di bundle dan dilewati (serta dilaporkan sebagai skipped) bila build tersebut tidak memuatnya, sehingga versi Spotify yang lebih baru atau lebih lama tetap berfungsi selama kode di sekitar target masih cocok.

## Kebutuhan

- Windows, macOS, atau Linux dengan klien desktop Spotify terpasang
- Untuk build dari source: Rust 1.85+ (edisi 2024) dan Cargo — tidak perlu toolchain lain

## Instalasi / build

### Instalasi cepat (binary siap pakai, Windows)

Tempel ini di PowerShell — tidak perlu toolchain Rust:

```powershell
irm https://github.com/ImRutz/Spotrust/releases/latest/download/install.ps1 | iex
```

Skrip ini mengunduh `spotrust.exe` dari [rilis terbaru](https://github.com/ImRutz/Spotrust/releases/latest),
memeriksa bahwa binary-nya bisa dijalankan, memasangnya ke `%LOCALAPPDATA%\Programs\Spotrust`, lalu
menambahkan folder itu ke `PATH` pengguna (buka terminal baru setelahnya). Opsi installer saat dijalankan
sebagai file:

```powershell
.\install.ps1 -Version v0.1.5 -InstallDir "D:\Tools\Spotrust" -NoPath
```

**Unduh manual:** ambil `spotrust.exe` (atau `.zip`) dari
[halaman releases](https://github.com/ImRutz/Spotrust/releases/latest) dan letakkan di mana saja di `PATH`.

### Launcher `.bat` sekali klik (Windows)

Lebih suka klik dua kali daripada mengetik perintah? Ambil file `.bat` dari root repo (atau dari
[rilis terbaru](https://github.com/ImRutz/Spotrust/releases/latest)) lalu jalankan - tanpa kompilasi, tanpa instal:

| File | Fungsinya |
|------|-----------|
| `Spotrust.bat` | Mengunduh `spotrust.exe` terbaru ke `%LOCALAPPDATA%\Programs\Spotrust` (mengganti salinan lama), memastikan Spotify 1.2.63.394 terpasang, lalu menjalankan `spotrust patch` (bertanya y/N). |
| `Spotrust_Auto.bat` | Sama, tanpa interaksi: memastikan Spotify 1.2.63.394 terpasang, lalu menjalankan `spotrust patch -y`. |
| `Uninstall.bat` | Menyegarkan binary dengan cara yang sama, lalu menjalankan `spotrust restore --remove-backup` untuk mengembalikan `xpui.spa` dan `Spotify.exe` asli. |

Setiap launcher selalu mengambil `releases/latest/download/spotrust.exe`, jadi exe lokal diperbarui otomatis
setiap kali dijalankan. Flag diatur pada baris `set "PARAM=..."` di bagian atas file, misalnya
`set "PARAM=--hide-podcasts --cache-limit 4000"`. Jendelanya tetap terbuka (`pause`) agar hasilnya bisa dibaca.

`Spotrust.bat` dan `Spotrust_Auto.bat` juga menjaga klien Spotify tetap di build yang sudah terbukti:

- **Spotify belum ada** (`%APPDATA%\Spotify\Apps\xpui.spa` tidak ditemukan): launcher mengunduh lalu memasang **Spotify 1.2.63.394** secara senyap -
  build single-bundle (`xpui.js`) terbaru yang cocok dengan definisi patch bawaan - dari mirror installer LoaderSpot/SpotX
  (fallback ke `SpotifySetup.exe` resmi), menunggu klien muncul, lalu melanjutkan patch.
- **Versi Spotify yang terpasang berbeda** (misalnya build split-layout 1.3.x yang belum bisa di-patch Spotrust): launcher
  menutup Spotify, memindahkan `%APPDATA%\Spotify` ke `%APPDATA%\Spotify.spotrust-old`, memasang 1.2.63.394, lalu menyalin
  kembali folder `Users` dan file `prefs` Anda, jadi login tetap tersimpan. Mencampur file dari dua build itulah yang membuat
  Spotify yang di-patch crash, karena itu folder lama dipindahkan, bukan ditimpa di tempat.
- **Spotify 1.2.63.394 sudah terpasang**: tidak ada yang diunduh; launcher langsung menjalankan patch.

Sakelarnya adalah baris `set "GETSPOTIFY=1"` di bagian atas file; ubah ke `0` untuk mematikan instal otomatis.
Isi PowerShell yang dipakai bersama oleh ketiga launcher ada di `scripts/launcher.ps1`; `tools/make_bats.py` menanamkannya
ke setiap `.bat` sebagai base64, jadi tiap launcher tetap satu file mandiri.


### Paket container (GitHub Packages)

Isi rilis yang sama (`spotrust.exe`, `install.ps1`, kedua README, `LICENSE`) juga dipublikasikan sebagai paket
OCI publik di GitHub Container Registry:

```powershell
oras pull ghcr.io/imrutz/spotrust:0.1.5 -o spotrust
```

Tag: `0.1.5`, `0.1.4`, `0.1.3`, `0.1.2`, `0.1.1`, `0.1.0`, `v0.1.5`, `latest` — halaman paket:
[ghcr.io/imrutz/spotrust](https://github.com/ImRutz/Spotrust/pkgs/container/spotrust).

### Build dari source

```powershell
# build binary release
cargo build --release

# binary-nya ada di target\release\spotrust.exe
# opsional, salin ke suatu tempat di PATH, misalnya
copy target\release\spotrust.exe "$env:USERPROFILE\bin\spotrust.exe"
```

Jalankan langsung dari source tanpa instalasi:

```powershell
cargo run --release -- patch
```

## Penggunaan

```text
spotrust [--path <Spotify dir>] <command> [options]

Commands:
  patch     Back up xpui.spa, apply patches, inject the helper, verify
  restore   Restore the original xpui.spa from the backup
  status    Show patch state, backup info and archive entries
  verify    Check that a patched archive is well-formed
  path      Print the Spotify directory that would be used
  help      Show help
  version   Print the version
```

### Menerapkan patch

```powershell
# patch instalasi Spotify default (meminta konfirmasi)
spotrust patch

# lewati prompt konfirmasi
spotrust patch -y

# sekaligus sembunyikan rak podcast/episode/audiobook di Beranda
spotrust patch --hide-podcasts

# naikkan batas cache offline ke 4 GB dan pertahankan tombol upgrade
spotrust patch --cache-limit 4000 --no-hide-upgrade

# lokasi instalasi non-default
spotrust --path "D:\Spotify" patch -y

# buat salinan ter-patch baru tanpa memulihkan backup saat patch ulang
# (selalu memulihkan backup murni terlebih dahulu, lalu menerapkan patch lagi)
spotrust patch -y
```

Opsi:

| Opsi | Deskripsi |
|------|-----------|
| `-p, --path <dir>` | Direktori instalasi Spotify (default: `%APPDATA%\Spotify`) |
| `--hide-podcasts` | Sembunyikan rak podcast, episode, dan audiobook di Beranda |
| `--no-hide-upgrade` | Biarkan tombol "Upgrade to Premium" tetap terlihat |
| `--cache-limit <MB>` | Override cache penyimpanan, 500–20000 (default: 500) |
| `--no-stop` | Jangan tutup `Spotify.exe` yang sedang berjalan sebelum patching |
| `-y, --yes` | Jangan minta konfirmasi |

Spotify yang sedang berjalan ditutup sebelum patching agar arsip tidak terkunci; jalankan lagi setelah perintah selesai.

### Restore

```powershell
spotrust restore                 # kembalikan xpui.spa dan Spotify.exe asli (backup tetap disimpan)
spotrust restore --remove-backup # sekaligus hapus backup setelahnya
```

### Inspeksi

```powershell
spotrust status   # ter-patch / belum, ukuran backup, status helper, status patch exe
spotrust verify   # arsip terbaca, marker, file helper, tautan index.html, aturan css, patch exe
spotrust path     # cetak direktori Spotify yang terdeteksi
```

Kode keluar: `0` sukses, `1` error runtime (Spotify tidak ditemukan, patch gagal, tidak ada yang bisa di-restore), `2` argumen CLI tidak valid.

## Keamanan

- Backup dibuat sekali dari `xpui.spa` (dan `Spotify.exe`) murni dan tidak pernah ditimpa selama masih ada; `patch` selalu memulihkannya sebelum menerapkan patch lagi.
- `restore` mengembalikan byte asli persis seperti semula (diverifikasi oleh test).
- Jika Spotify update dan mengganti `xpui.spa`, `status` menampilkan `not patched (backup ready)` — jalankan `spotrust patch` lagi setelah update.
- Hanya `Apps\xpui.spa` dan `Spotify.exe` yang diubah; backup-nya ada tepat di sebelahnya (`Apps\xpui.spa.spotrust.bak`, `Spotify.exe.spotrust.bak`). Tanpa pengaturan, panggilan jaringan, atau proses latar belakang.
- Sudah ter-patch dengan [SpotX](https://github.com/SpotX-Official/SpotX)? SpotX menyimpan klien asli yang belum tersentuh sebagai `Apps\xpui.bak`. Jika `spotrust status` melihat `xpui.spa` ter-patch SpotX di samping `xpui.bak` yang bersih, `spotrust patch` memakai arsip asli itu sebagai basis (dan mencadangkannya sebagai `xpui.spa.spotrust.bak`) alih-alih menumpuk di atas hasil edit SpotX, sehingga hasilnya patch Spotrust yang bersih. Tanpa `xpui.bak` yang bersih, Spotrust kembali menambal di atasnya dan melaporkan patch yang sudah ada tanpa menduplikasinya.

## Pengembangan

```powershell
cargo test                               # 19 test (7 unit + 12 integrasi CLI)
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
  patches_data.rs  hasil generate: pola tertanam dari data/patches.json + tambahan CSS
  sample.rs        fixture xpui.spa sintetis untuk test
  helper/          runtime helper: spotrust.js, spotrust.css
data/patches.json  definisi patch (sumber kebenaran untuk pola)
scripts/launcher.ps1  isi PowerShell bersama untuk ketiga launcher .bat
tools/gen_patches.py  me-generate ulang src/patches_data.rs dari data/patches.json
tools/make_bats.py    menanamkan scripts/launcher.ps1 ke Spotrust.bat / Spotrust_Auto.bat / Uninstall.bat
tests/cli.rs       test end-to-end terhadap binary terpasang dan arsip sintetis
```

Pola JavaScript di `data/patches.json` berasal dari [SpotX-Official/SpotX](https://github.com/SpotX-Official/SpotX) (MIT); Spotrust mengimplementasikan ulang patcher-nya sendiri dalam Rust dan mempertahankan semantik patch yang sama. Tidak berafiliasi dengan Spotify atau SpotX.

Diuji terhadap Spotify 1.2.63.394 di Windows (build single-bundle klasik): 13 grup patch diterapkan (termasuk kedua patch playlist bersponsor pada `xpui-routes-playlist.js` dan `playlist-leavebehinds.js`), 3 grup yang dibatasi versi dilewati, `xpui.js` beserta dua chunk playlist ter-patch lolos parsing `node --check`, `verify` melaporkan sehat. Build yang memecah UI menjadi banyak chunk (`xpui-snapshot.js`, mis. Spotify 1.2.64+/1.2.99/1.3.14) belum dicocokkan oleh definisi patch saat ini - karena itu launcher memasang build 1.2.63.394 yang sudah terbukti.

## Lisensi

MIT — lihat [LICENSE](LICENSE).
