<p align="center">
  <img src="./assets/banner.svg" alt="Spotrust — patcher Spotify desktop bertenaga Rust" width="900">
</p>

<p align="center">
  <a href="./README.md">English</a> &nbsp;|&nbsp; <b>Bahasa Indonesia</b>
</p>

# Spotrust

**Patcher ad-block bergaya SpotX untuk klien desktop Spotify — ditulis dalam Rust.**

Spotrust mem-patch bundle `xpui.spa`, `Spotify.exe`, dan `Spotify.dll` milik Spotify langsung di disk: ia menambahkan patch ad-block dan perilaku premium ke JavaScript/CSS yang sudah diminifikasi, menerapkan patch binary serta patch DLL semantik bergaya SpotX untuk menghentikan permintaan slot iklan, menyuntikkan helper runtime kecil, dan menyimpan cadangan file asli sehingga semuanya bisa dibatalkan dengan satu perintah. Spotrust menangani kedua generasi klien: build klasik single-bundle (seperti 1.2.63.394) dan build modern split-layout (1.2.64+ hingga 1.3.14.3042).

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

- **Spotify bebas iklan** — iklan banner, iklan beranda, dan slot iklan audio di-patch agar hilang (rewrite JS/CSS, patch binary native, dan patch DLL semantik bergaya SpotX)
- **Patch binary native** — 5 patch in-place berukuran tetap pada `Spotify.exe` build klasik (2 pada `Spotify.dll` untuk build modern) menonaktifkan deskriptor slot iklan, endpoint telemetri iklan, dan auto-updater (backup: `Spotify.exe.spotrust.bak` / `Spotify.dll.spotrust.bak`)
- **Lapisan `Spotify.dll` (build modern)** — lima patch semantik x64 dari lapisan baru SpotX: pengecekan tanda tangan direset, slot iklan diblokir, serta music-ads inserter dan setting/cutoff crossfade di-patch; tanda tangan Authenticode dihapus dari `Spotify.dll`, `Spotify.exe`, dan `chrome_elf.dll`
- **Dukungan split-layout modern** — pada Spotify 1.2.64+ (`xpui-snapshot.js`) tabel modul webpack dilipat dari `v8_context_snapshot.bin` kembali ke `xpui.js` di memori sebelum patching, sehingga set patch klasik tetap bekerja; arsip split asli tetap bisa di-restore byte-per-byte
- **Status mirip premium** — override product state membuka perilaku katalog premium
- **UI upgrade disembunyikan** — tombol dan entri menu "Upgrade to Premium" menghilang
- **Tanpa telemetri / logging** — pelaporan Sentry dan endpoint logging dinetralkan
- **Pembersihan beranda (opsional)** — `--hide-podcasts` menyembunyikan rak podcast, episode, dan audiobook di Beranda
- **Override cache** — `--cache-limit <MB>` menaikkan batas cache penyimpanan offline Spotify (500–20000 MB)
- **Backup & restore satu perintah** — `xpui.spa.spotrust.bak`, `Spotify.exe.spotrust.bak`, `Spotify.dll.spotrust.bak`, dan `chrome_elf.dll.spotrust.bak` identik byte-per-byte dengan file aslinya
- **Verifikasi & status** — memeriksa integritas arsip, marker, file helper, tautan `index.html`, patch binary, dan lapisan `Spotify.dll` (patch + tanda tangan) setelah patching
- **Idempoten** — menjalankan `patch` lagi akan memulihkan backup terlebih dahulu lalu menerapkan ulang patch dengan bersih
- **Ramah SpotX** — mendeteksi klien yang ter-patch SpotX, memakai `Apps\xpui.bak` bersih milik SpotX sebagai basis, dan melewati patch yang sudah terpasang alih-alih menduplikasinya
- **Launcher `.bat` sekali klik** — `Spotrust.bat`, `Spotrust_Auto.bat`, dan `Uninstall.bat` (meniru launcher SpotX) mengambil `spotrust.exe` terbaru dari rilis, mengganti salinan lokal, memastikan build Spotify yang bisa di-patch tersedia (memasang 1.2.63.394 bila belum ada atau build klasiknya tidak didukung; klien split-layout modern dibiarkan apa adanya), lalu menjalankannya
- **Auto-patch setelah Spotify update** — `spotrust autopatch` menerapkan ulang patch saat klien berubah (dan melewati jika Spotify sedang berjalan); `spotrust autopatch --install` mendaftarkan scheduled task Windows `SpotrustAutoPatch` (tiap 15 menit, plus cek self-update harian). Installer mendaftarkannya otomatis
- **Self-update** — `spotrust update` mengunduh rilis GitHub terbaru dan mengganti `spotrust.exe` di tempat
- **Gagal dengan aman** — patch pertama yang gagal di-rollback: backup dihapus dan `xpui.spa` dibiarkan utuh

## Cara kerja

Spotify mengirim UI-nya sebagai arsip ZIP (`xpui.spa`) yang berisi `xpui.js`, `xpui.css`, `index.html`, dan ratusan chunk rute. Spotrust:

1. Mencari instalasi Spotify (`%APPDATA%\Spotify` secara default, atau `--path <dir>`).
2. Membaca `Apps\xpui.spa` dan menyimpan backup sebagai `Apps\xpui.spa.spotrust.bak` (hanya sekali, tidak pernah ditimpa oleh file yang sudah di-patch).
3. Pada build split-layout modern, melipat tabel modul webpack dari `v8_context_snapshot.bin` (UTF-16LE) ke depan `xpui-snapshot.js` untuk membentuk `xpui.js` di memori, mengganti nama `xpui-snapshot.css` menjadi `xpui.css`, dan menulis ulang referensi di `index.html`.
4. Menerapkan patch regex ke file `xpui.js` / `xpui.css` yang sudah didekompresi (pola tertanam dari `data/patches.json` saat build).
5. Menyuntikkan `spotrust/spotrust.js` dan `spotrust/spotrust.css` ke dalam arsip dan menambahkan tag `<link>`/`<script>`-nya ke `index.html`.
6. Menulis arsip secara atomik (file sementara + rename).
7. Menerapkan patch `others.binary` di tempat: kelimanya ke `Spotify.exe` build klasik, atau subset yang valid untuk versinya (`block_update`, `block_gabo`) ke `Spotify.dll` bila build memilikinya (file asli disimpan sekali sebagai `<file>.spotrust.bak`).
8. Pada build dengan `Spotify.dll` x64, menerapkan patch DLL semantik, menolkan entri certificate table pada `Spotify.dll`, `Spotify.exe`, dan `chrome_elf.dll`, lalu memverifikasi arsip, binary, dan lapisan DLL sekaligus.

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

### Patch binary pada `Spotify.exe` / `Spotify.dll`

Iklan audio bukan sekadar urusan UI: binary klien membawa deskriptor slot iklan yang
memintanya. Spotrust menulis ulang bagian itu di tempat dengan ukuran file tetap sama
(hanya 13 byte yang berubah pada `Spotify.exe` klasik 1.2.63.394) sehingga image PE tetap
valid. Build klasik mendapat kelimanya di `Spotify.exe`; build modern (Spotify 1.2.70+
yang menyertakan `Spotify.dll`) mendapat `block_update` dan `block_gabo` di `Spotify.dll`,
sesuai rentang versi SpotX (rewrite `slots`/`payload` dihentikan setelah 1.2.93 karena
digantikan patch DLL semantik di bawah):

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

### Patch semantik pada `Spotify.dll` (build modern)

Spotify 1.2.64+ memblokir iklan audio di kode native, sehingga SpotX menambah lapisan binary
kedua yang mengubah instruksi x64 di dalam `Spotify.dll`. Spotrust mem-port lapisan itu: situs
patch ditemukan lewat pemindaian section PE plus pola byte bermasker dan referensi string
setting (tanpa offset file yang di-hard-code), jadi kelima patch yang sama ditemukan di setiap
build yang didukung, dan setiap edit menjaga panjang file.

| Patch | Apa yang diubah |
|-------|-----------------|
| `reset_dll_sign` | Menolkan entri certificate table PE pada `Spotify.dll`, `Spotify.exe`, dan `chrome_elf.dll`, menonaktifkan pengecekan tanda tangan Authenticode (SpotX `Reset-Dll-Sign` + `Remove-Signature-FromFiles`) |
| `block_slots` | Mem-patch mapper block-slots di `Spotify.dll` agar slot iklan tetap diblokir (SpotX `Set-BlockSlotsBinaryPatch`) |
| `crossfade_music_ads` | Mem-patch call site music-ads inserter (SpotX `Find-MusicAdsInserterPatchLocation`) |
| `crossfade_setting` | Mem-patch pasangan accessor setting playback crossfade (SpotX `Set-CrossfadeEnabledBinaryPatch`) |
| `crossfade_cutoff` | Mem-patch pengecekan setting cutoff crossfade |

Pada Spotify 1.3.14.3042 kelima situs ditemukan di offset file `0xE6FA8`, `0x11FC0A9`,
`0x197B200`, `0xAA32FF`, dan `0xC44376` - sama dengan offset yang dilaporkan locator SpotX
sendiri. Backup-nya `Spotify.dll.spotrust.bak` dan `chrome_elf.dll.spotrust.bak`;
`Spotify.exe` memakai bersama `Spotify.exe.spotrust.bak` dengan lapisan exe. `status` dan
`verify` melaporkan `dll patches` dan `dll signatures`, dan `verify` gagal bila ada patch
DLL atau penghapusan tanda tangan yang belum diterapkan.

Patch **dibatasi versi berdasarkan konten, bukan berdasarkan nomor versi**: setiap patch lebih dulu mencari substring literal di bundle dan dilewati (serta dilaporkan sebagai skipped) bila build tersebut tidak memuatnya, sehingga versi Spotify yang lebih baru atau lebih lama tetap berfungsi selama kode di sekitar target masih cocok.

## Kebutuhan

- Windows, macOS, atau Linux dengan klien desktop Spotify terpasang
- Untuk build dari source: Rust 1.85+ (edisi 2024) dan Cargo — tidak perlu toolchain lain

## Instalasi / build

### Instalasi cepat (all-in-one, Windows)

Tempel ini di PowerShell — tidak perlu toolchain Rust. Skrip ini memasang Spotrust, memastikan klien
desktop Spotify yang bisa di-patch terpasang, mem-patch-nya, lalu memverifikasi hasilnya:

```powershell
irm https://github.com/ImRutz/Spotrust/releases/latest/download/install.ps1 | iex
```

Yang dilakukan skrip:

1. mengunduh `spotrust.exe` dari [rilis terbaru](https://github.com/ImRutz/Spotrust/releases/latest) dan memeriksa bahwa binary-nya bisa dijalankan,
2. memasangnya ke `%LOCALAPPDATA%\Programs\Spotrust` dan menambahkan folder itu ke `PATH` pengguna (buka terminal baru setelahnya),
3. memastikan klien Spotify yang bisa di-patch tersedia: belum ada → mengunduh dan memasang Spotify 1.2.63.394 secara senyap; klien split-layout modern (1.2.64+) → dibiarkan apa adanya; build klasik lain → dipindahkan ke `%APPDATA%\Spotify.spotrust-old`, diganti 1.2.63.394, lalu `Users` + `prefs` Anda disalin kembali,
4. menjalankan `spotrust patch -y` dan memverifikasi arsip, `Spotify.exe`, serta `Spotify.dll`.

Opsi installer saat dijalankan sebagai file:

```powershell
.\install.ps1 -Version v0.3.0 -InstallDir "D:\Tools\Spotrust" -NoPath
.\install.ps1 -NoSpotify      # pasang CLI saja, jangan sentuh Spotify
.\install.ps1 -NoPatch        # pasang/pertahankan Spotify tapi jangan di-patch
```

**Unduh manual:** ambil `spotrust.exe` (atau `.zip`) dari
[halaman releases](https://github.com/ImRutz/Spotrust/releases/latest) dan letakkan di mana saja di `PATH`.

### Launcher `.bat` sekali klik (Windows)

Lebih suka klik dua kali daripada mengetik perintah? Ambil file `.bat` dari root repo (atau dari
[rilis terbaru](https://github.com/ImRutz/Spotrust/releases/latest)) lalu jalankan - tanpa kompilasi, tanpa instal:

| File | Fungsinya |
|------|-----------|
| `Spotrust.bat` | Mengunduh `spotrust.exe` terbaru ke `%LOCALAPPDATA%\Programs\Spotrust` (mengganti salinan lama), memastikan klien Spotify yang bisa di-patch terpasang (1.2.63.394 bila belum ada atau build klasiknya tidak didukung; klien split-layout modern dibiarkan), lalu menjalankan `spotrust patch` (bertanya y/N). |
| `Spotrust_Auto.bat` | Sama, tanpa interaksi: memastikan klien Spotify yang bisa di-patch terpasang, lalu menjalankan `spotrust patch -y`. |
| `Uninstall.bat` | Menyegarkan binary dengan cara yang sama, lalu menjalankan `spotrust restore --remove-backup` untuk mengembalikan `xpui.spa` dan `Spotify.exe` asli. |

Setiap launcher selalu mengambil `releases/latest/download/spotrust.exe`, jadi exe lokal diperbarui otomatis
setiap kali dijalankan. Flag diatur pada baris `set "PARAM=..."` di bagian atas file, misalnya
`set "PARAM=--hide-podcasts --cache-limit 4000"`. Jendelanya tetap terbuka (`pause`) agar hasilnya bisa dibaca.

`Spotrust.bat` dan `Spotrust_Auto.bat` juga menjaga klien Spotify tetap di build yang sudah terbukti:

- **Spotify belum ada** (`%APPDATA%\Spotify\Apps\xpui.spa` tidak ditemukan): launcher mengunduh lalu memasang **Spotify 1.2.63.394** secara senyap -
  build single-bundle (`xpui.js`) terbaru yang cocok dengan definisi patch bawaan - dari mirror installer LoaderSpot/SpotX
  (fallback ke `SpotifySetup.exe` resmi), menunggu klien muncul, lalu melanjutkan patch.
- **Build split-layout modern terpasang** (1.2.64+ dengan `xpui-snapshot.js`, misalnya 1.3.14.3042): launcher membiarkannya
  apa adanya (arsip split, atau backup `xpui.spa.spotrust.bak`-nya setelah Spotrust melipatnya) dan langsung menjalankan patch.
- **Build klasik lain yang berbeda terpasang** (build single-bundle lama selain 1.2.63.394): launcher menutup Spotify,
  memindahkan `%APPDATA%\Spotify` ke `%APPDATA%\Spotify.spotrust-old`, memasang 1.2.63.394, lalu menyalin kembali folder
  `Users` dan file `prefs` Anda, jadi login tetap tersimpan. Mencampur file dari dua build itulah yang membuat Spotify yang
  di-patch crash, karena itu folder lama dipindahkan, bukan ditimpa di tempat.
- **Spotify 1.2.63.394 sudah terpasang**: tidak ada yang diunduh; launcher langsung menjalankan patch.

Sakelarnya adalah baris `set "GETSPOTIFY=1"` di bagian atas file; ubah ke `0` untuk mematikan instal otomatis.
Isi PowerShell yang dipakai bersama oleh ketiga launcher ada di `scripts/launcher.ps1`; `tools/make_bats.py` menanamkannya
ke setiap `.bat` sebagai base64, jadi tiap launcher tetap satu file mandiri.


### Paket container (GitHub Packages)

Isi rilis yang sama (`spotrust.exe`, `install.ps1`, ketiga launcher `.bat`, kedua README, `LICENSE`) juga dipublikasikan sebagai paket
OCI publik di GitHub Container Registry:

```powershell
oras pull ghcr.io/imrutz/spotrust:0.3.0 -o spotrust
```

Tag: `0.3.0`, `0.2.1`, `0.2.0`, `0.1.5`, `0.1.4`, `0.1.3`, `0.1.2`, `0.1.1`, `0.1.0`, `v0.3.0`, `v0.2.1`, `v0.2.0`, `latest` — halaman paket:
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
  autopatch Self-heal: patch only when unhealthy; --install/--uninstall the scheduled task; --update
  update    Download and install the newest Spotrust release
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
spotrust restore                 # kembalikan xpui.spa, Spotify.exe, Spotify.dll, dan chrome_elf.dll asli (backup tetap disimpan)
spotrust restore --remove-backup # sekaligus hapus backup setelahnya
```

### Auto-patch dan self-update

```powershell
spotrust autopatch              # patch hanya jika klien belum sehat; lewati saat Spotify berjalan
spotrust autopatch --force      # sama, tapi tutup Spotify dan patch sekarang
spotrust autopatch --install    # daftarkan scheduled task SpotrustAutoPatch (tiap 15 menit)
spotrust autopatch --install --interval 30
spotrust autopatch --uninstall  # hapus scheduled task
spotrust update                 # self-update spotrust.exe dari rilis GitHub terbaru
```

Scheduled task menjalankan `spotrust autopatch --update`: setiap 15 menit ia memeriksa apakah
Spotify masih ter-patch dan sehat, dan tidak melakukan apa-apa jika sudah. Saat Spotify
auto-update (mengganti `xpui.spa`, `Spotify.exe`, dan `Spotify.dll`), file `.spotrust.bak` lama
milik build sebelumnya, jadi run berikutnya menyegarkan backup dari file stok baru sebelum
menerapkan ulang patch. Selama Spotify berjalan, task menunggu run berikutnya alih-alih menutup
Spotify. `--update` memeriksa rilis Spotrust yang lebih baru paling sering sekali sehari dan
melakukan self-update di tempat. `Uninstall.bat` / `spotrust restore` menghapus task ini.

### Inspeksi

```powershell
spotrust status   # ter-patch / belum, ukuran backup, status helper, status patch exe
spotrust verify   # arsip terbaca, marker, file helper, tautan index.html, aturan css, patch exe
spotrust path     # cetak direktori Spotify yang terdeteksi
```

Kode keluar: `0` sukses, `1` error runtime (Spotify tidak ditemukan, patch gagal, tidak ada yang bisa di-restore), `2` argumen CLI tidak valid.

## Keamanan

- Backup dibuat dari `xpui.spa` (dan `Spotify.exe`, `Spotify.dll`, `chrome_elf.dll`) murni dan disimpan selama build itu terpasang; `patch` selalu memulihkannya sebelum menerapkan patch lagi. Setelah self-update Spotify mengganti klien dengan file stok baru, patch berikutnya menyegarkan backup ke build baru alih-alih menyimpan file versi sebelumnya.
- `restore` mengembalikan byte asli persis seperti semula (diverifikasi oleh test).
- Jika Spotify update dan mengganti `xpui.spa`, `status` menampilkan `not patched (backup ready)` — jalankan `spotrust patch` lagi setelah update, atau biarkan task `SpotrustAutoPatch` mengerjakannya otomatis.
- Hanya `Apps\xpui.spa`, `Spotify.exe`, `Spotify.dll`, dan `chrome_elf.dll` yang diubah; backup-nya ada tepat di sebelahnya (`Apps\xpui.spa.spotrust.bak`, `Spotify.exe.spotrust.bak`, `Spotify.dll.spotrust.bak`, `chrome_elf.dll.spotrust.bak`). Hanya `spotrust update` / `autopatch --update` yang menghubungi GitHub (untuk self-update); satu-satunya proses latar belakang adalah scheduled task opsional `SpotrustAutoPatch`.
- Sudah ter-patch dengan [SpotX](https://github.com/SpotX-Official/SpotX)? SpotX menyimpan klien asli yang belum tersentuh sebagai `Apps\xpui.bak`. Jika `spotrust status` melihat `xpui.spa` ter-patch SpotX di samping `xpui.bak` yang bersih, `spotrust patch` memakai arsip asli itu sebagai basis (dan mencadangkannya sebagai `xpui.spa.spotrust.bak`) alih-alih menumpuk di atas hasil edit SpotX, sehingga hasilnya patch Spotrust yang bersih. Tanpa `xpui.bak` yang bersih, Spotrust kembali menambal di atasnya dan melaporkan patch yang sudah ada tanpa menduplikasinya.

## Pengembangan

```powershell
cargo test                               # 28 test (14 unit + 14 integrasi CLI)
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

```
src/
  main.rs          CLI: parsing argumen, prompt konfirmasi, perintah
  lib.rs           API tingkat tinggi patch / restore / status / verify
  patch.rs         mesin patch, injeksi CSS/HTML, konfigurasi helper
  split.rs         bootstrap split-layout: tabel modul dari v8_context_snapshot.bin -> xpui.js
  binpatch.rs      patch others.binary untuk Spotify.exe / Spotify.dll
  dllpatch.rs      patch semantik Spotify.dll + penghapusan tanda tangan Authenticode
  pe.rs            pembaca PE minimal (section, pemetaan RVA) + scanner byte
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
examples/dllprobe.rs  probe dev: locate/apply/inspect/restore lapisan DLL pada satu folder
```

Pola JavaScript di `data/patches.json` berasal dari [SpotX-Official/SpotX](https://github.com/SpotX-Official/SpotX) (MIT); Spotrust mengimplementasikan ulang patcher-nya sendiri dalam Rust dan mempertahankan semantik patch yang sama. Tidak berafiliasi dengan Spotify atau SpotX.

Diuji terhadap Spotify 1.2.63.394 di Windows (build single-bundle klasik): 13 grup patch diterapkan (termasuk kedua patch playlist bersponsor pada `xpui-routes-playlist.js` dan `playlist-leavebehinds.js`), 3 grup yang dibatasi versi dilewati, 5/5 patch `others.binary` pada `Spotify.exe`, `xpui.js` beserta dua chunk playlist ter-patch lolos parsing `node --check`, `verify` melaporkan sehat, dan `restore` mengembalikan setiap file byte-per-byte.

Diuji terhadap Spotify 1.3.14.3042 di Windows (build split-layout modern): tabel modul dilipat dari `v8_context_snapshot.bin` menjadi `xpui.js` 8,9 MB, 9 grup JS diterapkan (7 grup content-gated tidak ada di build ini, mis. `free.playlistsponsor` yang dihentikan SpotX setelah 1.2.77), `xpui.js` gabungan lolos `node --check`, `Spotify.dll` mendapat 2/2 patch `others.binary` + 5/5 patch DLL semantik, tanda tangan dihapus dari `Spotify.dll`, `Spotify.exe`, dan `chrome_elf.dll`, `verify` melaporkan sehat, dan `restore` mengembalikan `xpui.spa`, `Spotify.exe`, `Spotify.dll`, serta `chrome_elf.dll` byte-per-byte.

## Lisensi

MIT — lihat [LICENSE](LICENSE).
