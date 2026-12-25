<p align="center">
  <img src="./assets/banner.svg" alt="SpotRust — patcher Spotify desktop bertenaga Rust" width="900">
</p>

<p align="center">
  <a href="./README.md">English</a> &nbsp;|&nbsp; <b>Bahasa Indonesia</b>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-1.x-fb923c?logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/Windows--macOS--Linux-7dd3fc" alt="Platform">
  <img src="https://img.shields.io/badge/tanpa-dependensi-2dd4bf" alt="Tanpa dependensi">
  <img src="https://img.shields.io/badge/lisensi-MIT-7dd3fc" alt="MIT">
  <img src="https://img.shields.io/badge/SpotX-compatible-2dd4bf" alt="SpotX compatible">
  <a href="https://github.com/ImRutz/SpotRust/releases/latest"><img src="https://img.shields.io/github/v/release/ImRutz/SpotRust?color=fb923c&label=release" alt="Rilis terbaru"></a>
  <a href="https://github.com/ImRutz/SpotRust/pkgs/container/spotrust"><img src="https://img.shields.io/badge/ghcr.io-imrutz%2Fspotrust-2496ed?logo=github&logoColor=white" alt="GitHub Packages"></a>
</p>

# SpotRust

**Patcher ad-block bergaya SpotX untuk klien desktop Spotify — ditulis dalam Rust.**

SpotRust mem-patch `xpui.spa`, `Spotify.exe`, dan `Spotify.dll` milik Spotify langsung di
disk untuk memblokir iklan dan membuka perilaku premium, menyimpan backup yang identik
byte-per-byte, dan bisa mengembalikan semuanya dengan satu perintah. Mendukung build
klasik single-bundle (1.2.63.394) maupun build modern split-layout (1.2.64+ hingga
1.3.14.3042), dan bisa berjalan berdampingan dengan SpotX.

## Instalasi

### One-liner (Windows, all-in-one)

Tempel di PowerShell — memasang SpotRust, memastikan klien Spotify yang bisa di-patch
tersedia, mem-patch dan memverifikasinya, lalu mendaftarkan task auto-patch:

```powershell
irm https://github.com/ImRutz/SpotRust/releases/latest/download/install.ps1 | iex
```

Opsi bila dijalankan sebagai file: `-Version <tag>`, `-InstallDir <dir>`, `-NoPath`,
`-NoSpotify`, `-NoPatch`, `-NoAutoPatch`.

### Launcher `.bat` sekali klik (Windows)

| File | Fungsinya |
|------|-----------|
| `Spotrust.bat` | Perbarui `spotrust.exe` dari GHCR, pastikan klien Spotify bisa di-patch, lalu jalankan `patch` (tanya y/N) |
| `Spotrust_Auto.bat` | Sama, tanpa interaksi (`patch -y`) |
| `Uninstall.bat` | Kembalikan file asli, hapus backup dan task auto-patch |

Logika Spotify: belum ada → pasang senyap 1.2.63.394; split-layout modern → dibiarkan
apa adanya; build klasik lain → dipindahkan ke `%APPDATA%\Spotify.spotrust-old`, diganti
1.2.63.394, lalu `Users` + `prefs` Anda disalin kembali. Flag diatur di baris
`set "PARAM=..."` di bagian atas (`GETSPOTIFY=0` mematikan langkah instal Spotify).

### Paket container (GHCR)

```powershell
oras pull ghcr.io/imrutz/spotrust:0.3.3 -o spotrust
```

Binary tersedia di GHCR (layer `spotrust.exe`); installer dan launcher mengambilnya otomatis
dari sana (tanpa perlu `oras`/Docker). Halaman rilis hanya berisi installer, launcher, dan arsip source.
Tag: `0.3.3`, `v0.3.3`, `latest` (tag lama tetap tersedia) -
[halaman paket](https://github.com/ImRutz/SpotRust/pkgs/container/spotrust).

### Build dari source

Butuh Rust 1.85+ (edisi 2024). Tanpa toolchain lain dan tanpa dependensi crate.

```powershell
cargo build --release        # -> target\release\spotrust.exe
cargo run --release -- patch
```

## Penggunaan

```text
spotrust [--path <Spotify dir>] <command> [options]

  patch      Backup file asli, terapkan patch, suntik helper, verifikasi
  restore    Kembalikan file asli (--remove-backup sekaligus hapus backup)
  status     Tampilkan status patch dan info backup
  verify     Periksa kesehatan klien yang sudah di-patch
  autopatch  Patch hanya bila perlu; --install/--uninstall task terjadwal; --update
  update     Unduh dan pasang rilis SpotRust terbaru
  path       Cetak direktori Spotify yang terdeteksi
  help       Tampilkan bantuan
  version    Cetak versi
```

```powershell
spotrust patch                          # patch instalasi default (tanya y/N)
spotrust patch -y                       # tanpa konfirmasi
spotrust patch --hide-podcasts          # sembunyikan juga podcast/episode/audiobook di Beranda
spotrust patch --cache-limit 4000 --no-hide-upgrade
spotrust --path "D:\Spotify" patch -y   # lokasi instalasi non-default
```

| Opsi | Deskripsi |
|------|-----------|
| `-p, --path <dir>` | Direktori instalasi Spotify (default: `%APPDATA%\Spotify`) |
| `--hide-podcasts` | Sembunyikan rak podcast, episode, dan audiobook di Beranda |
| `--no-hide-upgrade` | Biarkan tombol "Upgrade to Premium" tetap terlihat |
| `--cache-limit <MB>` | Override cache penyimpanan, 500–20000 (default: 500) |
| `--no-stop` | Jangan tutup `Spotify.exe` yang sedang berjalan sebelum patching |
| `-y, --yes` | Jangan minta konfirmasi |

### Restore, auto-patch, self-update

```powershell
spotrust restore                  # kembalikan xpui.spa, Spotify.exe, Spotify.dll, chrome_elf.dll
spotrust restore --remove-backup  # sekaligus hapus file .spotrust.bak

spotrust autopatch                # patch hanya bila belum sehat; menunggu saat Spotify berjalan
spotrust autopatch --force        # tutup Spotify dan patch sekarang
spotrust autopatch --install      # daftarkan task terjadwal SpotrustAutoPatch (tiap 15 menit)
spotrust autopatch --install --interval 30
spotrust autopatch --uninstall
spotrust update                   # self-update spotrust.exe dari rilis terbaru
```

Task terjadwal menjalankan `spotrust autopatch --update`: tiap 15 menit memeriksa apakah
Spotify masih sehat dan tidak melakukan apa-apa bila sudah. Task dijalankan lewat pembungkus
tersembunyi `wscript.exe` sehingga tidak ada jendela konsol yang muncul. Setelah Spotify
self-update, run berikutnya menyegarkan backup dari file stok baru dan menerapkan ulang
patch, lalu mengecek rilis SpotRust yang lebih baru paling sering sekali sehari. Kode keluar:
`0` sukses, `1` error runtime, `2` argumen tidak valid.

## Yang di-patch

- **JS/CSS di `xpui.spa`** — product state mirip premium, iklan banner beranda dan slot
  iklan, playlist bersponsor, tombol/menu upgrade, Sentry/logging, perbaikan search dan
  collaboration, plus helper kecil yang disuntikkan (`spotrust/spotrust.js`,
  `spotrust/spotrust.css`). Build split modern lebih dulu melipat tabel modul webpack dari
  `v8_context_snapshot.bin` ke `xpui.js` di memori, jadi set patch klasik tetap bekerja.
- **`Spotify.exe`** (build klasik) — 5 patch byte in-place (`block_update`, `block_slots`,
  `block_slots_2`, `block_slots_3`, `block_gabo`) yang menonaktifkan deskriptor slot iklan,
  endpoint telemetri iklan, dan auto-updater. Hanya 13 byte berubah; ukuran file tetap.
- **`Spotify.dll`** (build modern) — 2 patch `others.binary` (`block_update`, `block_gabo`)
  plus 5 patch semantik x64 hasil port SpotX: `reset_dll_sign`, `block_slots`,
  `crossfade_music_ads`, `crossfade_setting`, `crossfade_cutoff`. Entri certificate table
  Authenticode dinolkan pada `Spotify.dll`, `Spotify.exe`, dan `chrome_elf.dll`.

Patch **dibatasi konten, bukan nomor versi**: setiap patch mencari polanya dan dilaporkan
dilewati bila build tidak memuatnya, jadi versi Spotify lain tetap berfungsi selama kode di
sekitar target masih cocok.

## Keamanan

- File asli di-backup di sebelahnya sebagai `<nama>.spotrust.bak`; `restore` mengembalikan
  file yang identik byte-per-byte. Bila Spotify self-update, patch berikutnya menyegarkan
  backup ke build baru.
- Sudah ter-patch SpotX? `Apps\xpui.bak` dipakai sebagai basis bersih bila ada; jika tidak,
  SpotRust menambal di atasnya dan melewati patch yang sudah terpasang.
- Hanya `Apps\xpui.spa`, `Spotify.exe`, `Spotify.dll`, dan `chrome_elf.dll` yang diubah.
  Hanya `spotrust update` / `autopatch --update` yang menghubungi GitHub; satu-satunya
  proses latar belakang adalah task opsional `SpotrustAutoPatch`.

## Pengembangan

```powershell
cargo test                               # 28 test (14 unit + 14 CLI)
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

```
src/                  source Rust (patcher, CLI, pembaca PE/ZIP, lapisan DLL, self-update)
src/helper/           helper runtime yang disuntikkan (spotrust.js, spotrust.css)
data/patches.json     definisi patch (sumber kebenaran)
scripts/              install.ps1 + launcher.ps1 (isi bersama .bat)
tools/                gen_patches.py -> src/patches_data.rs, make_bats.py -> *.bat
tests/cli.rs          test end-to-end pada arsip sintetis
```

Diuji pada Spotify 1.2.63.394 (klasik: 13 grup JS diterapkan / 3 dilewati, 5/5 patch
`Spotify.exe`) dan Spotify 1.3.14.3042 (modern: 9 grup JS diterapkan, 2/2 + 5/5 patch
`Spotify.dll`, tanda tangan dihapus). Pada keduanya `verify` sehat dan `restore` identik
byte-per-byte. Pola JS berasal dari [SpotX-Official/SpotX](https://github.com/SpotX-Official/SpotX)
(MIT). Tidak berafiliasi dengan Spotify atau SpotX.

## Lisensi

MIT — lihat [LICENSE](LICENSE).
