<div align="center">

<img src="docs/assets/dropdock-icon.png" width="96" height="96" alt="Ikon DropDock" />

# DropDock

**Manajer unduhan HTTP multi-segmen & BitTorrent lokal untuk Windows x64 — dibangun dengan Rust, Tauri 2, dan React 19.**

<p>
  <a href="README.md"><img src="docs/assets/flag-us.svg" width="20" height="14" alt="English" /> English (Default)</a>
  &nbsp;&nbsp;|&nbsp;&nbsp;
  <img src="docs/assets/flag-id.svg" width="20" height="14" alt="Bahasa Indonesia" /> <strong>Bahasa Indonesia</strong>
</p>

### Stack Teknologi Utama

[![Rilis](https://img.shields.io/badge/Rilis-v1.6.0-171717?style=for-the-badge&logo=github&logoColor=white)](https://github.com/zypherianastrid/DropDock/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-Engine-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri 2](https://img.shields.io/badge/Tauri_2-Desktop_Shell-24C8D8?style=for-the-badge&logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Tokio](https://img.shields.io/badge/Tokio-Async_Runtime-171717?style=for-the-badge&logo=rust&logoColor=white)](https://tokio.rs/)
[![SQLite](https://img.shields.io/badge/SQLite_WAL-Basis_Data-003B57?style=for-the-badge&logo=sqlite&logoColor=white)](https://sqlite.org/)
[![React 19](https://img.shields.io/badge/React_19-UI-20232A?style=for-the-badge&logo=react&logoColor=61DAFB)](https://react.dev/)
[![TypeScript](https://img.shields.io/badge/TypeScript-Strict-3178C6?style=for-the-badge&logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![Tailwind CSS v4](https://img.shields.io/badge/Tailwind_CSS_v4-Styling-06B6D4?style=for-the-badge&logo=tailwindcss&logoColor=white)](https://tailwindcss.com/)
[![Vite](https://img.shields.io/badge/Vite-Bundler-646CFF?style=for-the-badge&logo=vite&logoColor=white)](https://vite.dev/)
[![React Aria](https://img.shields.io/badge/React_Aria-Accessible_UI-E1251B?style=for-the-badge&logo=adobe&logoColor=white)](https://react-spectrum.adobe.com/react-aria/)
[![BitTorrent](https://img.shields.io/badge/librqbit-BitTorrent-3B6B91?style=for-the-badge&logo=bittorrent&logoColor=white)](https://github.com/ikatson/rqbit)
[![Browser Extensions](https://img.shields.io/badge/Chrome_%7C_Edge_%7C_Firefox-Integrasi_MV3-4285F4?style=for-the-badge&logo=googlechrome&logoColor=white)](extension/)
[![Windows 10/11](https://img.shields.io/badge/Windows_10_%2F_11-x64_NSIS-0078D6?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/zypherianastrid/DropDock/releases)

</div>

---

## Navigasi &amp; Daftar Isi

<p align="center">
  <a href="#apa-itu-dropdock"><strong>Apa itu DropDock</strong></a> &nbsp;·&nbsp;
  <a href="#kelebihan-dropdock-dibandingkan-aplikasi-lain"><strong>Perbandingan</strong></a> &nbsp;·&nbsp;
  <a href="#penjelasan-lengkap-seluruh-fitur-beserta-screenshot"><strong>Fitur</strong></a> &nbsp;·&nbsp;
  <a href="#arsitektur--stack-teknologi"><strong>Arsitektur</strong></a> &nbsp;·&nbsp;
  <a href="#instalasi--mulai-cepat"><strong>Mulai Cepat</strong></a> &nbsp;·&nbsp;
  <a href="#pintasan-keyboard"><strong>Pintasan</strong></a>
</p>

<details open>
<summary><strong>Direktori Fitur Lengkap (01–10)</strong></summary>

<table>
  <thead>
    <tr>
      <th width="50%">Mesin Transfer &amp; Penangkapan Tautan (01–05)</th>
      <th width="50%">Routing, Keamanan &amp; Antarmuka (06–10)</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td>
        <code>01</code> <a href="#1-mesin-transfer-http-multi-segmen-berbasis-rust"><strong>Mesin HTTP Multi-Segmen Rust</strong></a><br />
        <sub>32 thread, penulisan paralel, curi segmen &amp; refresh URL</sub>
      </td>
      <td>
        <code>06</code> <a href="#6-rute-file-otomatis--140-ekstensi-file"><strong>Rute File Otomatis &amp; 140+ Ekstensi</strong></a><br />
        <sub>Aturan prioritas, folder khusus &amp; Remember this path</sub>
      </td>
    </tr>
    <tr>
      <td>
        <code>02</code> <a href="#2-dukungan-bittorrent--magnet-bawaan"><strong>BitTorrent &amp; Magnet Bawaan</strong></a><br />
        <sub>Checklist file selektif, telemetri swarm &amp; batas upload</sub>
      </td>
      <td>
        <code>07</code> <a href="#7-keamanan-verifikasi-checksum--otomasi-pasca-unduhan"><strong>Keamanan, Checksum &amp; Pasca-Unduh</strong></a><br />
        <sub>SHA-256/MD5, uji ZIP, Windows Defender &amp; NTFS MOTW</sub>
      </td>
    </tr>
    <tr>
      <td>
        <code>03</code> <a href="#3-link-grabber-bergaya-idm-input-url-pintar-batch-wildcard--pustaka-terpisah"><strong>Link Grabber, Wildcard &amp; Pustaka</strong></a><br />
        <sub>Pemindai halaman, rentang batch, konfirmasi &amp; pustaka</sub>
      </td>
      <td>
        <code>08</code> <a href="#8-mini-window-mengambang-system-tray--nada-notifikasi"><strong>Mini Window, Tray &amp; Notifikasi</strong></a><br />
        <sub>Dialog Konfirmasi / Progres / Selesai &amp; pulih dari tray</sub>
      </td>
    </tr>
    <tr>
      <td>
        <code>04</code> <a href="#4-kontrol-kecepatan-throttle-panggilan-suara--proxy"><strong>Kecepatan, Throttle Panggilan &amp; Proxy</strong></a><br />
        <sub>Batas langsung, deteksi mikrofon WASAPI &amp; HTTP/SOCKS5</sub>
      </td>
      <td>
        <code>09</code> <a href="#9-integrasi-ekstensi-browser-mv3--native-messaging"><strong>Ekstensi Browser (MV3)</strong></a><br />
        <sub>Deteksi otomatis 7 browser melalui Native Messaging host</sub>
      </td>
    </tr>
    <tr>
      <td>
        <code>05</code> <a href="#5-penjadwalan-otomatis-proteksi-baterai--aksi-daya-windows"><strong>Penjadwalan, Baterai &amp; Daya PC</strong></a><br />
        <sub>Jadwal jam sepi, proteksi baterai &amp; aksi mati otomatis</sub>
      </td>
      <td>
        <code>10</code> <a href="#10-antarmuka-modern-tampilan-detail--pintasan-keyboard"><strong>UI Desktop, Detail &amp; Auto-Update</strong></a><br />
        <sub>Grafik kecepatan, tabel 5rb+ baris &amp; update Ed25519</sub>
      </td>
    </tr>
  </tbody>
</table>

</details>

---

## Apa itu DropDock?

**DropDock** adalah pengelola unduhan desktop sumber terbuka (open-source) berkecepatan tinggi khusus untuk **Windows 64-bit (`x86_64`)**. Alih-alih menggunakan antarmuka Win32 klasik yang kaku, Electron yang boros RAM, atau runtime Java/JVM yang berat, DropDock memadukan mesin transfer asinkron murni berbasis **Rust** (`tokio` + `reqwest` + `librqbit` + `rusqlite`) dengan antarmuka **Tauri 2 + React 19** yang presisi, cepat, dan bersih.

Mulai dari file tunggal, pembaruan tautan CDN kedaluwarsa tanpa mengulang dari nol, batch tautan berpola wildcard, hingga file torrent multi-isi, seluruh siklus unduhan dicatat, dijadwalkan, dirutekan ke folder yang tepat, dan diverifikasi integritasnya secara lokal di basis data **SQLite WAL**.

---

## Kelebihan DropDock Dibandingkan Aplikasi Lain

| Kemampuan | **DropDock** | Internet Download Manager (IDM) | Free Download Manager (FDM) | JDownloader 2 | Motrix |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Rust Engine + Tauri 2 (Installer ~7,85 MB)** | ✅ Ya | ❌ Win32 MFC Klasik | ❌ C++ / Qt | ❌ Berat (JVM) | ❌ Berat (Electron) |
| **HTTP Multi-Segmen (`1–32` koneksi + segment stealing)** | ✅ Ya | ✅ Ya | ✅ Ya | ✅ Ya | ⚠️ `aria2` Statis |
| **Dukungan BitTorrent / Magnet + Checklist File Selektif** | ✅ Bawaan (`librqbit`) | ❌ Tidak Ada | ✅ Ya | ❌ Tidak Ada | ✅ Lewat `aria2` |
| **Throttle Otomatis Saat Rapat / Mikrofon Aktif (`WASAPI`)** | ✅ Otomatis | ❌ Tidak Ada | ❌ Tidak Ada | ❌ Tidak Ada | ❌ Tidak Ada |
| **Aturan Routing File (`ext`, `domain`, `regex`, `MIME`, `size`)** | ✅ 14 Bawaan + JSON | ⚠️ Ekstensi Saja | ⚠️ Folder Dasar | ⚠️ Packagizer | ❌ Tidak Ada |
| **Verifikasi Multi-Hash (`SHA-256/1`, `MD5`, `CRC32`) & Uji ZIP** | ✅ Bawaan | ❌ Tidak Ada | ❌ Tidak Ada | ⚠️ CRC Dasar | ❌ Tidak Ada |
| **Auto-Ekstrak Aman (Anti Zip-Slip) & Scan Windows Defender** | ✅ Bawaan | ❌ Tidak Ada | ❌ Tidak Ada | ✅ Ekstrak Saja | ❌ Tidak Ada |
| **NTFS `Zone.Identifier` (MOTW) & Perbarui URL Kedaluwarsa** | ✅ Bawaan | ✅ Ya | ⚠️ Sebagian | ❌ Tidak Ada | ❌ Tidak Ada |
| **Mini Window Live 32 Segmen Scrollable & Tray 2× Klik** | ✅ Ya | ⚠️ Klasik | ❌ Tidak Ada | ❌ Tidak Ada | ❌ Tidak Ada |
| **Lisensi & Privasi** | ✅ 100% Gratis & Lokal | ❌ Berbayar / Trial Nag | ⚠️ Inti Tertutup | ⚠️ Adware Installer | ✅ Open Source |

---

## Penjelasan Lengkap Seluruh Fitur Beserta Screenshot

### 1. Mesin Transfer HTTP Multi-Segmen Berbasis Rust

![DropDock Active Transfers, 32/32 Connections & Smooth Speed Graph](docs/screenshots/active-transfers-light.png)

- **Hingga 32 Koneksi Paralel per File & 128 Koneksi Global:** Membagi unduhan HTTP/HTTPS ke dalam `1–32` segmen paralel sekaligus menjalankan `1–20` antrean simultan dengan batas koneksi global hingga `128` (`AppSettings`), terpantau langsung pada kartu **Active Connections / Koneksi Aktif** (`32 / 32`).
- **Penulisan Acak Teralokasi (`PositionalWriter`):** File sementara dialokasikan langsung dengan panjang targetnya dan tiap chunk ditulis langsung ke posisi byte-nya secara paralel — sehingga tidak ada jeda penggabungan file di akhir unduhan.
- **Pencurian Segmen Lambat Otomatis (*Dynamic Segment Stealing*):** Saat sebagian worker selesai lebih dulu, DropDock membelah sisa rentang segmen aktif terbesar agar kecepatan tetap maksimal sampai selesai.
- **Pemeriksaan Metadata & Proteksi Halaman HTML:** Melakukan probe `HEAD` / `GET Range: bytes=0-0` dengan `native-tls` (Windows Schannel), mengurai nama file RFC 6266 / RFC 5987, mendeteksi ekstensi dari header MIME, serta menolak respons HTML jebakan agar arsip seperti `.zip`/`.7z`/`.exe` tidak tersimpan menjadi file HTML/TXT.
- **Keamanan Lanjut (`If-Range` / `ETag`) & Perbarui URL Kedaluwarsa:** Memastikan file di server tidak berubah saat resume, serta memungkinkan penggantian URL CDN yang sudah kedaluwarsa (`Perbarui Alamat`) tanpa mengulang byte segmen yang sudah diunduh.
- **Pemulihan Crash Otomatis:** Jika aplikasi tertutup mendadak atau PC mati lampu, SQLite WAL otomatis memindahkan transfer yang terputus ke status `Dijeda` agar dapat dilanjutkan dengan aman.

---

### 2. Dukungan BitTorrent & Magnet Bawaan

![DropDock Native BitTorrent Peer Telemetry & Selective File Checklist](docs/screenshots/torrent-detail-dark.png)

- **Antrean Terpadu HTTP + BitTorrent (`librqbit`):** Mendukung URI `magnet:?`, file `.torrent` lokal melalui pemilih file, serta tautan URL `.torrent` dalam satu antrean yang sama dengan unduhan HTTP.
- **Checklist File Selektif:** Pratinjau daftar file di dalam torrent sebelum mulai atau aktif/nonaktifkan file tertentu kapan saja dari halaman **Detail Unduhan** (`Terapkan Pilihan File`).
- **Telemetri Swarm & Kontrol Seeding:** Memantau jumlah `peers`, `seeders`, kecepatan unggah (`KB/s`), total unggahan, serta opsi **Lanjutkan seeding setelah selesai** dan **Batas Kecepatan Unggah Torrent (KB/s)**.

---

### 3. Link Grabber Bergaya IDM, Input URL Pintar, Batch Wildcard & Pustaka Terpisah

![DropDock Link Grabber Workspace](docs/screenshots/link-grabber-dark.png)

![DropDock Batch URL Wildcard Expander](docs/screenshots/add-batch-wildcard-light.png)

- **Pengambil Tautan Bergaya IDM (`/grabber`):** Pindai halaman web mana pun (1 halaman atau kedalaman 2 pada origin yang sama) untuk mendeteksi installer, arsip, video, dokumen, dan media tertanam — lengkap dengan filter kategori, filter file langsung, pencarian instan, checkbox `Pilih semua`, pemilih folder tujuan, serta **Unduh Terpilih** dan **Jadwalkan Terpilih**.
- **Kontrol URL Tunggal Lengkap:** Atur ulang nama file, pilih folder/pustaka tujuan, sisipkan `Referer`, `User-Agent`, kredensial HTTP `Basic Auth`, checksum `SHA-256` target, prioritas (`Tinggi`, `Normal`, `Rendah`), atau mulai langsung / dijeda / terjadwal.
- **Ekspansi Wildcard Batch URL:** Mendukung banyak URL sekaligus maupun pola rentang berurutan seperti `[01..20]`, langkah lompat `[1..10:2]`, dan urutan alfabet `[a..z]` lengkap dengan pratinjau daftar URL.
- **Konfirmasi Sebelum Unduh & Drag-and-Drop:** Tautan yang ditangkap dari ekstensi browser maupun clipboard terlebih dahulu menampilkan Mini Window konfirmasi agar Anda dapat memeriksa detail, memilih folder, atau menjadwalkan sebelum unduhan dimulai.
- **Manajemen Multi-Pustaka:** Buat, ubah nama, pindahkan folder root, dan ganti pustaka unduhan kapan saja langsung dari sidebar.

---

### 4. Kontrol Kecepatan, Throttle Panggilan Suara & Proxy

![DropDock Speed, Concurrency, Call Throttling & Proxy Settings](docs/screenshots/settings-speed-proxy-light.png)

- **Pembatas Kecepatan Token-Bucket Langsung (`SpeedLimitCoordinator`):** Atur batas kecepatan global melalui popover cepat di header maupun per-unduhan secara langsung (`tanpa restart` segmen).
- **Throttle Adaptif Saat Rapat / Panggilan Suara (`WASAPI`):** Mendeteksi secara otomatis ketika mikrofon Windows aktif (rapat Zoom/Meet/Discord/Teams) lalu menurunkan kecepatan unduh ke persentase aman (`10–90%`), dan mengembalikannya saat panggilan selesai.
- **Konfigurasi Proxy Jaringan:** Mendukung mode `Proxy Sistem`, `HTTP`, `SOCKS5` (beserta autentikasi username/password), atau koneksi langsung (`Direct`).

---

### 5. Penjadwalan Otomatis, Proteksi Baterai & Aksi Daya Windows

![DropDock Off-Peak Scheduler & Power Automation](docs/screenshots/settings-schedule-dark.png)

- **Jendela Antrean Luar Jam Sibuk (*Off-Peak Scheduler*):** Atur jam mulai/berhenti (`HH:MM`) termasuk jadwal lintas tengah malam (mis. `00:00–06:00`), filter hari aktif (`Sen`–`Min`), tahan perubahan sleep/DST, serta tombol `Mulai Antrean Sekarang`.
- **Proteksi Daya Baterai (`Jeda saat menggunakan daya baterai`):** Memantau status AC/baterai laptop Windows dan menjeda antrean otomatis saat adaptor dicabut.
- **Aksi Setelah Antrean Selesai:** Dapat menjalankan `Sleep`, `Hibernate`, `Matikan PC`, atau `Tutup DropDock` secara otomatis saat seluruh transfer selesai, disertai dialog hitungan mundur yang dapat dibatalkan.

---

### 6. Rute File Otomatis & 140+ Ekstensi File

![DropDock Automated File Routing Rules](docs/screenshots/settings-routing-light.png)

![DropDock Completed Downloads with File Icons, Duration & Categories](docs/screenshots/completed-queue-light.png)

- **Mesin Aturan Prioritas (`crates/engine/src/routing.rs`):** Mengevaluasi aturan aktif secara berurutan berdasarkan **5 jenis kondisi**:
  1. `Ekstensi` (`.iso,.img,.vhd`, `.mp4,.mkv`, dll.)
  2. `Domain` (`github.com`, `releases.ubuntu.com`, dll.)
  3. `Regex URL` (ekspresi reguler penuh)
  4. `Tipe MIME` (`video/*`, `application/x-bittorrent`, dll.)
  5. `Rentang Ukuran` (batas minimum/maksimum byte)
- **14 Aturan Bawaan Siap Pakai:** Mulai dari Disk Images & ISO, Installer Windows, Paket Mobile, Arsip, Dokumen, Video, Audio, Gambar & Desain, Font & Subtitle, Rilis GitHub, Mirror Driver, Git Tarball, Stream Media, hingga File Besar (`> 100 MB`), lengkap dengan pengurutan prioritas, Ekspor/Impor JSON, dan `Kembalikan Aturan Bawaan`.
- **140+ Ekstensi File & 5 Kategori 1-Kata:** Mengenali lebih dari 140 ekstensi dengan ikon khusus masing-masing file, label jenis file lengkap (`Matroska Video (.mkv)`, `7-Zip Archive (.7z)`, dll.), durasi unduhan, serta kategori ringkas (`Dokumen`, `Video`, `Aplikasi`, `Arsip`, `Lainnya`).
- **Checkbox `Remember this path`:** Satu centang di Mini Window menyimpan folder tujuan file (aturan ekstensi atau fallback domain) secara permanen ke SQLite.

---

### 7. Keamanan, Verifikasi Checksum & Otomasi Pasca-Unduhan

![DropDock Integrity Verification, Post-Download Automation & Temp Cache](docs/screenshots/settings-advanced-security-dark.png)

- **Penandaan NTFS Mark-of-the-Web (`Zone.Identifier`):** Menyisipkan metadata keamanan Windows ADS pada setiap file hasil unduhan agar Windows Explorer dan SmartScreen tetap mengenali asal sumber unduhan.
- **Verifikasi Checksum & Uji Integritas ZIP:** Verifikasi otomatis `SHA-256` dari header HTTP `Digest`/`Content-Digest`, serta alat verifikasi manual `SHA-256`, `SHA-1`, `MD5`, `CRC32`, dan pengujian keutuhan arsip ZIP tanpa mengekstrak isinya.
- **Auto-Ekstrak Aman & Scan Windows Defender:** Ekstraksi arsip `.zip` otomatis dengan proteksi **anti Zip-Slip**, serta opsi pemindaian otomatis menggunakan **Microsoft Defender (`MpCmdRun.exe`)**.
- **Ekspor Riwayat & Manajemen Cache Aman:** Ekspor riwayat selesai ke **CSV (RFC 4180)** atau **JSON**, opsi hapus aman ke Windows Recycle Bin, dan pembersihan cache sementara yang melindungi file `.part` yang masih aktif.

---

### 8. Mini Window Mengambang, System Tray & Nada Notifikasi

<div align="center">
  <img src="docs/screenshots/mini-window-detected.png" width="31%" alt="DropDock Mini Window Detected" />
  <img src="docs/screenshots/mini-window-segments.png" width="31%" alt="DropDock Mini Window Progress with 6 Visible Scrollable Segments" />
  <img src="docs/screenshots/mini-window-completed.png" width="31%" alt="DropDock Mini Window Completed Dialog" />
</div>

- **Mini Window On-Demand 3 Mode (`Terdeteksi`, `Mengunduh`, `Selesai`):** Muncul di tengah layar dengan transisi buka, tutup, dan ubah ukuran yang halus pada main thread dan kompositor CSS (`cubic-bezier(0.22, 1, 0.36, 1)`), tetap terbuka saat klik kiri di luar jendela maupun pindah aplikasi di taskbar (minimize ke taskbar berjalan mulus tanpa menutup dialog), drag penuh dari logo dan teks judul `DropDock`, serta menghormati *reduced motion* Windows:
  - **File Terdeteksi:** Menampilkan info hasil probe, pilihan lokasi & kategori, checkbox `Remember this path`, tombol ikon **Jam (`Unduh Nanti` / Terjadwal)**, dan `Mulai Unduh` dalam tinggi ringkas `384px`.
  - **Progres Langsung (6 Segmen Terlihat + Scrollable):** Menampilkan kecepatan, sisa waktu, koneksi aktif (`32 / 32`), bar **Simpan ke · Telusuri (`Browse`) · Kategori** tepat di bawah monitor kecepatan, `SegmentBar`, daftar **Koneksi Segmen (`#01..#32`)** dengan 6 baris terlihat dan ruang napas bawah, serta tombol footer (`Batalkan`, batas kecepatan, ikon **Jam Terjadwal**, ikon **Enter (`Tampilkan DropDock`)**, dan `Jeda`/`Lanjutkan`).
  - **Dialog Selesai & Nada WAV:** Dialog ringkas `264px` menampilkan ukuran, durasi unduh, badge `SHA-256 Verified`, ikon **Enter (`Tampilkan DropDock`)** di sebelah kiri `Buka Folder` (langsung menyorot file di File Explorer) dan `Buka File` — keduanya otomatis menutup Mini Window secara halus setelah dijalankan — serta nada notifikasi PCM WAV. Jika jendela utama DropDock sedang aktif atau fullscreen, popup Mini Window ditahan sehingga hanya nada selesai yang berbunyi.
- **Integrasi System Tray & Taskbar Windows:** Tooltip kecepatan aktif, progress bar di ikon taskbar, membuka **Mini Window** otomatis saat tray diklik sementara jendela utama ditutup saat antrean/unduhan aktif, serta memulihkan Mini Window yang diminimize dari taskbar. Supports autostart senyap `--minimized`.

---

### 9. Integrasi Ekstensi Browser (MV3 & Native Messaging)

![DropDock Automatic Browser Extension Installer](docs/screenshots/settings-extensions-dark.png)

- **Host Native Biner Tunggal (`dropdock.exe --native-messaging`):** Berkomunikasi melalui Windows Named Pipe terautentikasi token per-pengguna tanpa membebani RAM dengan WebView2 tambahan.
- **Deteksi Otomatis 7 Browser di `Pengaturan -> Ekstensi`:** Memindai lokasi **Google Chrome**, **Mozilla Firefox**, **Microsoft Edge**, **Brave Browser**, **Chromium**, **Vivaldi**, dan **Opera** dengan ikon logo masing-masing, status host HKCU, tombol `Daftarkan Ulang`, `Buka Folder`, dan `Buka Browser & Salin Path`.
- **Ekstensi MV3 Lengkap (`extension/`):** Menangkap unduhan di atas ambang KB tertentu secara otomatis (`onDeterminingFilename`), bypass sementara saat menahan tombol `Alt`, pengelolaan pengecualian domain dari popup ekstensi, serta menu klik kanan `"Download with DropDock"` pada tautan dan URL terseleksi.

---

### 10. Antarmuka Modern, Tampilan Detail & Pintasan Keyboard

![DropDock Detail Files Split Inspector](docs/screenshots/detail-files-dark.png)

![DropDock General Settings & Language Flag Selector](docs/screenshots/settings-general-light.png)

![DropDock Application Updates & About Card](docs/screenshots/settings-about-light.png)

- **Tema Terang, Gelap & Sistem:** Didesain minimalis memakai React Aria Components dan Tailwind CSS v4 dengan font `Instrument Sans` & `Spline Sans Mono`.
- **Grafik Kecepatan Halus (`SpeedChart`):** Sejajar kiri dengan judulnya, kurva *monotone cubic Hermite spline* dengan titik historis tetap stabil tanpa bergetar dan hanya titik ujung kanan bulat sempurna (`<circle>`) yang beranimasi halus.
- **Tampilan Lengkap & Virtualisasi 5.000+ Baris:** Halaman `Semua Unduhan`, `Aktif`, `Dijeda`, `Selesai`, `Terjadwal`, tab **Detail Files** (split inspector dengan filter & paginasi untuk koleksi file besar), serta halaman per kategori dengan animasi hover baris & kolom aksi yang serempak tanpa kedip.
- **Dwibahasa & Portabilitas:** Bahasa `English (Default)` & `Bahasa Indonesia` lengkap dengan ikon bendera, **Tentang Aplikasi** dengan ikon & metadata rilis, Ekspor/Impor/Reset Pengaturan JSON, Log diagnostik terkelola, serta **Pembaruan Aplikasi Ed25519**.

---

### 15. Downloader YouTube Multi-Segmen, Pilihan Resolusi & Mini Window Presisi (`v1.4.1`)

![DropDock Mini Window Multi-Segment YouTube Progress](docs/screenshots/15-mini-progress-8seg.png)

![DropDock Video Quality & Format Selector](docs/screenshots/16-mini-detected-video-quality.png)

- **Unduhan YouTube Multi-Segmen Nyata:** Mengambil stream langsung via `yt-dlp -j`, memverifikasi `206 Partial Content`, mengunduh banyak segmen paralel (`8 / 8`), lalu menggabungkannya dengan `FFmpeg` (dengan fallback otomatis ke `yt-dlp`).
- **Pilihan Resolusi & Audio Live:** Pilih **Best**, **1080p**, **720p**, **480p**, **360p**, atau **Audio Only (MP3)** langsung di `File Detected` — ukuran file, ikon (`Video` / `Audio`), ekstensi (`.mp4` / `.mp3`), dan folder tujuan ikut berubah otomatis.
- **Mini Window Presisi & Tombol Video:** Tinggi Mini Window menyesuaikan konten secara dinamis tanpa ruang kosong, tidak lagi memaksa *always-on-top*, serta tombol **Download** menempel rapi di sudut kanan atas video (tidak sticky saat scroll).

---

### 16. Penerusan Cookie Browser Universal & Proteksi Halaman Web Tersamar (`v1.4.2`)

- **Probe Terautentikasi untuk Semua Website:** Mini window DropDock kini meneruskan `Cookie`, `Referer`, dan `User-Agent` dari browser saat melakukan background probe (bukan request kosong), sehingga host file berbasis sesi tidak lagi melakukan redirect ke halaman HTML kecil (`3 KB`) menggantikan file asli berukuran besar (mis. `4+ GB`).
- **Cakupan Cookie Satu Situs & Incognito:** Ekstensi browser (`v1.4.2`) dan engine Rust menggabungkan cookie antar subdomain satu situs (termasuk ccTLD 2 bagian seperti `.co.uk`/`.co.id`) serta membaca store **Incognito/Private**, sambil tetap mengisolasi suffix multi-tenant (`github.io`, `cloudfront.net`, `amazonaws.com`, dll.) dan domain tiruan.
- **Deteksi HTML Tersamar & Fallback `Range GET`:** Saat `HEAD` mengembalikan peringatan HTML atau status `400/401/403/405/406/415/501`, DropDock otomatis mencoba `GET Range: bytes=0-0` (dan mendukung `416 Content-Range`). Sniffing magic-byte HTML juga menolak halaman login/WAF/error yang disamarkan sebagai `application/octet-stream` pada semua ekstensi biner maupun saat re-probe `RestartFromZero`.
- **Mempertahankan URL Asli & Ukuran Browser:** Saat probe mendeteksi redirect halaman web atau penurunan ukuran drastis (`>= 1 MB` menjadi `< 64 KB` pada redirect/MIME teks), DropDock mempertahankan URL asli, ukuran awal dari browser, dan header sesi hingga `Start Download`.

---

### 17. Perbaikan Tooltip Mini Window & Intersepsi Browser Lebih Andal (`v1.4.3`)

- **Tooltip `"Close window"` Tidak Muncul Otomatis:** Tooltip kini hanya terbuka saat fokus berasal dari navigasi keyboard (`:focus-visible`), otomatis tertutup saat window kehilangan fokus/disembunyikan, dan Mini Window membersihkan fokus lama saat dibuka/ditutup.
- **Intersepsi Download Browser Lebih Andal:** Mengganti dedupe `downloadId` angka permanen (yang bisa melewatkan ID yang dipakai ulang Chrome) dengan map `${id}:${url}` ber-TTL 30 detik, menambahkan retry otomatis 150 ms untuk native messaging yang sibuk sesaat, timeout 1 detik pada pembacaan cookie, serta fallback URL HTTP jika `finalUrl` non-HTTP (mis. `blob:`).

---

### 18. Penyesuaian Tinggi Mini Window Presisi & Perbaikan Context Menu (`v1.4.4`)

- **Tanpa Ruang Kosong Berlebih di Mini Window:** Menyimpan tinggi DOM terukur per mode dengan resize epoch terpisah, menyinkronkan status `Completed` ke dimensi `Completed` (`448 px`), mengukur `offsetHeight` (kebal terhadap animasi `scale`), dan memverifikasi ulang terhadap `window.innerHeight` agar `Download Complete` selalu pas dengan isinya.
- **Startup Ekstensi Bersih:** Menserialisasi `contextMenus.removeAll()` → `contextMenus.create()` dan membaca `runtime.lastError` pada callback untuk menghilangkan error `Cannot create item with duplicate id download-with-dropdock`.

---

### 19. Desain Ulang Shell, Sistem Warna Aksen, Paginasi Adaptif & Perbaikan YouTube (`v1.5.0`)

- **Komposisi Shell & Palet Aksen Baru:** Latar shell lembut (`--dd-shell`) dengan panel utama putih bersih mengambang, 7 preset warna aksen (`Indigo` bawaan, `Cobalt`, `Emerald`, `Teal`, `Amber`, `Rose`, `Graphite`), tab sidebar aktif berwarna aksen solid, garis tray logo (`var(--dd-primary)`), serta tombol toolbar `+ New URL` bergaya `primary` di seluruh halaman antrean, kategori, dan detail file.
- **Pengaturan Modern & Lebar Penuh:** Ikon dan gaya tab aktif modern pada seluruh 6 tab Pengaturan (`General`, `Speed & Connection`, `File Routing & Rules`, `Schedule`, `Advanced`, `Extensions`), lebar kartu Pengaturan penuh mengikuti ruang layar, dan radius konsentris yang rapi pada kontrol tema `Light / Dark / System` (`12 px` luar / `4 px` padding / `8 px` dalam).
- **Paginasi Adaptif & Grafik Kecepatan Sidebar:** Daftar unduhan, kategori, detail file, dan Link Grabber otomatis membatasi item sesuai tinggi layar dengan tombol paginasi kotak `32×32` transparan, kotak pencarian lebih bersih (tanpa hint `Ctrl+K`), ikon tipe file berwarna tanpa border & badge kategori teks berwarna tanpa border, grafik `MiniSpeedChart` di kartu `Speed & Storage` sidebar, timestamp satu baris, badge integritas `Completed` hijau konsisten, serta padding seragam.
- **Perbaikan Tombol Download YouTube:** Hit-testing `pointermove` tahan overlay, anchor `position: fixed` ramah fullscreen, menghentikan propagasi klik ke pemutar YouTube, normalisasi URL kartu beranda & `/embed/`, serta pengecekan respons native messaging dengan status error/retry.

---

### 20. Cakupan Accent Color Penuh di Mini Window & Seluruh Halaman (`v1.5.1`)

- **Mini Window Mengikuti Accent & Sinkron Live:** Menambahkan varian `Badge` `accent` (`bg-dd-primary/12 text-dd-primary`), memperbarui badge `Downloading`, ikon folder `Save As` / `Save to`, label segmen aktif `Receiving`, dan tombol `Pause` agar mengikuti `--dd-primary`, serta menyinkronkan tema dan accent secara live lintas jendela (`main` ↔ `mini`) melalui event `storage` dan IPC Tauri.
- **Sorotan Aktif Konsisten di Semua Layar:** Memperbarui badge `Downloading` (`DownloadQueueTable`), badge segmen `Receiving` dan tombol `Pause Transfer` (`DownloadDetailPage`), baris terpilih di panel kiri `Detail Files` (tint aksen + garis indikator kiri), serta sisa ikon folder (`GrabberPage`, `AddNewDownloadDialog`, `GalleryPage`) dari warna neutral hardcoded ke `--dd-primary`.
- **Screenshot Mini Window Terbaru:** Memperbarui `mini-window-detected.png`, `mini-window-segments.png` (dengan 32 segmen aktif), `mini-window-completed.png`, dan screenshot utama agar sesuai v1.5.1.

---

### 21. Penyempurnaan Item Aktif `Detail Files` & Ruang Scrollbar (`v1.5.2`)

- **Baris Terpilih Lebih Bersih di `Detail Files`:** Menghapus border kiri (`border-l-0`) dan border bawah (`border-b-0`) pada item yang sedang dipilih sehingga hanya tampil dengan latar aksen lembut yang bersih.
- **Padding Scrollbar Lebih Lega:** Memindahkan `scrollbar-width: thin` ke fallback `@supports not selector(::-webkit-scrollbar)` agar WebView2/Chromium menerapkan inset `::-webkit-scrollbar` (track `14 px`, thumb `6 px` dengan padding transparan `4 px`, serta margin atas/bawah `6 px`) sehingga scrollbar tidak mepet ke tepi kartu.

---

### 22. Penyesuaian Instan Tinggi Mini Window `Completed` (`v1.5.3`)

- **Tanpa Jeda Saat Berubah ke `Completed`:** Menghapus lockout retry terlalu dini selama animasi transisi `Progress -> Completed` (menambahkan jadwal settle `60 ms` / `210 ms` / `420 ms` + debounce `resize` `50 ms` dengan batas `8`), memicu ulang `syncHeight` saat event `opening` / perubahan visibilitas, serta melengkapi dependency `useEffect` (`filename`, `savePath`, `completedAt`, `integrityStatus`).
- **Verifikasi Ukuran Live di Main Thread & Tanpa Emit Ganda:** Memindahkan pengecekan `scale_factor()` / `inner_size()` ke dalam `run_on_main_thread` pada `resize_mini_window_to_content_height` agar tidak membaca ukuran lama dari thread IPC, serta menghilangkan emit `"opening"` kedua di akhir `spawn_resize_animation`.

---

### 23. 32 Palette Warna Aksen Baru (`v1.5.4`)

- **39 Preset Warna Aksen Terkurasi:** Menambahkan 32 palette baru yang lolos uji kontras WCAG AA (`>= 4.5:1`) bersama 7 palette bawaan (`Navy`, `Sapphire`, `Azure`, `Cerulean`, `Sky`, `Cyan`, `Lagoon`, `Jade`, `Mint`, `Pine`, `Forest`, `Sage`, `Olive`, `Moss`, `Ochre`, `Gold`, `Copper`, `Terracotta`, `Rust`, `Crimson`, `Ruby`, `Coral`, `Cherry`, `Magenta`, `Blush`, `Plum`, `Berry`, `Violet`, `Amethyst`, `Slate`, `Espresso`, dan `Bronze`) lengkap untuk mode Light dan Dark dari satu sumber di `src/app/theme.ts`.
- **Grid Palette Responsif & Sejajar:** Memperbarui pemilih **Accent color** di **Pengaturan → General** menjadi grid responsif penuh (`32 px` tinggi seragam, titik warna sejajar, warna centang otomatis sesuai kontras, serta penghitung mono kecil di kanan).
- **Perbaikan Tombol Download YouTube & Diagnostik Error:** Menambahkan dukungan preview beranda `<ytd-video-preview>` dengan cache `activeTarget`, memperpanjang timeout pesan ke `12 dtk` untuk auto-launch / probe `yt-dlp`, meneruskan store cookie Incognito & referer tab asli, mengamankan respons sukses dari error badge/storage sekunder, retry error pipe sementara, serta menampilkan pesan error asli / `"Reload tab"` alih-alih sekadar `"Failed"`.

---

### 24. Retry Mid-Stream & Resume Berbasis Progres (`v1.5.5`)

- **Perbaikan `io error: error decoding response body`:** Memperbarui `classify_reqwest_error` di `crates/engine/src/probe.rs` agar error stream `Kind::Decode` pada `reqwest 0.13` (EOF prematur, reset koneksi, HTTP/2 `RST_STREAM`, pemutusan proxy, dan `read_timeout`) otomatis di-retry, tetap mempertahankan rantai penyebab asli dari `source()`, dan menjaga error sertifikat TLS tetap fatal.
- **Resume Segmen Berbasis Progres:** Mengganti batas 5 total retry per segmen dengan loop retry berbasis progres di `crates/engine/src/manager.rs` yang mereset hitungan gagal berturut-turut setiap kali ada byte baru (hingga `256` reconnect per segmen dengan jitter), sehingga unduhan besar multi-segmen tetap selesai meskipun proxy/server memutus koneksi berulang kali.
- **Keamanan Offset & Perbaikan Test Versi:** Memicu `RestartFromZero` jika server mengembalikan `200 OK` pada `current_offset > 0`, serta mengganti assertion `"1.4.1"` pada `engine_info_reports_workspace_version` menjadi `env!("CARGO_PKG_VERSION")`.

---

### 25. Sinkronisasi Warna Logo DropDock & 40 Ikon Objek Accent Color (`v1.5.6`)

- **Logo DropDock Mengikuti Accent Color:** Memperbarui `DropDockMark` di `src/ui/Logo.tsx` sehingga bingkai luar, panah bawah, dan tray seluruhnya memakai `var(--dd-primary)` di title bar, mini window, kartu Tentang Aplikasi, dan state kosong/error. Kotak badge logo di kartu Tentang Aplikasi juga memakai `bg-dd-accent-soft border-dd-accent-border`.
- **Accent Color ke-40 (`Steel` / `Baja`):** Menambahkan palet WCAG AA baru (`#365975` di Light / `#84b3d6` di Dark) di `src/app/theme.ts` serta file lokalisasi sehingga grid di Pengaturan menjadi simetris **5 × 8**.
- **40 Ikon Objek Unik pada Accent Color:** Menambahkan `src/features/settings/accentIcons.ts` yang memetakan setiap accent color ke ikon `material-symbols` yang sesuai objeknya dan berwarna sesuai aksen (mis. `Forest` → pepohonan, `Pine` → pohon cemara, `Sky` → awan, `Emerald` → berlian, `Gold` → mahkota, `Espresso` → kopi, `Steel` → perkakas), dengan ikon kiri tetap tampil saat terpilih disertai centang halus di sisi kanan.

---

### 26. Peningkatan P0–P3: Streaming Native, Hugging Face, LocalSend v2, 10 Bahasa & Docker (`v1.6.0`)

- **Ketahanan HTTP Engine (`P0`):** Menambahkan `HostLimits` per host (`crates/engine/src/host_limits.rs`) dan `detect_early_body_poison()` untuk menolak respons `200`/`206` palsu berisi pesan limit/HTML/error sebelum menulis byte ke file.
- **Bundel CLI & 12 Tool MCP (`P0`):** Membundel `dropdock-cli.exe` ke dalam installer, menyamakan path database ke `dropdock.db`, memperluas `crates/engine/src/mcp.rs` dari 7 ke **12 tool**, serta menambahkan tab **Pengaturan -> MCP & CLI**.
- **HLS/DASH Native, Multiple Named Queues, HTML Drop & Software Rendering (`P1`):** Menambahkan downloader `.m3u8` (AES-128-CBC + PKCS7) dan `.mpd` native (`crates/engine/src/streaming.rs`), fallback `--software-rendering`, modularisasi `manager.rs`, migrasi SQLite v4 untuk antrian bernama, *drag & drop* HTML multi-tautan, ekspor URL `.txt`, `bench_server`, dan paket Windows portabel `.zip`.
- **Hugging Face, SponsorBlock, Convert/Make Smaller, Digest/NTLM, BEP 19 & LocalSend v2 (`P2`):** Menambahkan pencarian/inspeksi/antrian GGUF Hugging Face (`crates/engine/src/huggingface.rs`, deteksi LM Studio, mirror & token gated), SponsorBlock + chapter + dialog FFmpeg **Convert** / **Make Smaller** target MB, autentikasi HTTP **Digest** & **NTLM** (`crates/engine/src/http_auth.rs`), **BEP 19 Web Seeds**, serta kompatibilitas **LocalSend v2** (`/api/localsend/v2/*`).
- **Layer OS Lintas Platform, Webhooks, OpenAPI 3.1, Docker, 10 Bahasa (termasuk RTL) & Daftar Virtualized (`P3`):** Menambahkan dukungan daya Linux/macOS & path cache POSIX, webhook HMAC-SHA256 (`crates/engine/src/webhooks.rs`), `GET /api/v1/openapi.json`, `Dockerfile` + `docker-compose.yml` headless, **10 bahasa UI** (EN, ID, ES, DE, FR, PT-BR, RU, JA, ZH-CN, dan Arab **RTL**), serta toggle **Daftar unduhan tervirtualisasi**.
- **Perapian UI:** Mengganti ikon *Applications* 9-titik menjadi `install-desktop-outline`, menghapus tab/route dev *UI Gallery*, dan merapikan baris **Remote & JSON-RPC Server** menjadi satu baris horizontal.

---

## Arsitektur & Stack Teknologi

| Lapisan | Teknologi & Tugas |
| :--- | :--- |
| **Inti Unduhan (`crates/engine`)** | Rust 2024, Tokio (`rt-multi-thread`), Reqwest (`native-tls`, `http2`, `socks`), `librqbit` (BitTorrent), `rusqlite` (SQLite WAL + migrasi), `backon`, `zip`, `sha2`, `sha1`, `md-5`, `crc32fast`, `regex`, `trash`, Win32 (`Power`, `WASAPI`, `Shutdown`, `Registry`, `Zone.Identifier`) |
| **Host Desktop (`src-tauri`)** | Tauri 2 (`wry`, `tray-icon`, `image-png`), `tauri-specta`, `tauri-plugin-updater` (Ed25519), `tauri-plugin-notification`, `tauri-plugin-autostart`, `tauri-plugin-dialog`, `tauri-plugin-single-instance`, `winreg`, `windows`, `tracing-appender` |
| **Antarmuka (`src/`)** | React 19, TypeScript (strict + `noUncheckedIndexedAccess`), Tailwind CSS v4, React Aria Components, Zustand 5, Wouter, `@number-flow/react`, `i18next`, `fuse.js`, `motion` (`LazyMotion`), Vite 8, font `Instrument Sans` & `Spline Sans Mono` |
| **Ekstensi Browser (`extension/`)** | Ekstensi Manifest V3 TypeScript untuk Chromium (`dropdock-chromium.zip`, `dropdock-chrome-store.zip`) & Mozilla Firefox (`dropdock@dropdock.app.xpi`) |

---

## Instalasi & Mulai Cepat

### Pengguna (Windows 10/11 x64)
1. Unduh **`DropDock_1.6.0_x64-setup.exe`** (atau **`DropDock_1.6.0_windows-x64-portable.zip`**) dari **[GitHub Releases](https://github.com/zypherianastrid/DropDock/releases)**.
2. Jalankan installer NSIS (otomatis mendaftarkan entri Native Messaging host lokal).
3. Buka **DropDock**, masuk ke **Pengaturan -> Ekstensi** untuk menghubungkan Chrome, Edge, atau Firefox.

### Pengembang (Build dari Source)

**Prasyarat:** Rust (`stable`), Node.js `20+`, `pnpm`, dan Visual Studio C++ Build Tools (MSVC).

```bat
pnpm install
scripts\dev.bat
```

Membangun installer NSIS x64 lokal (`thin LTO`):

```bat
scripts\build-installer.bat
```

Membangun installer final ukuran optimal (`fat LTO`):

```bat
scripts\build-final.bat
```

Membersihkan artefak build Rust/Tauri (`target/`), cache sementara, atau global Cargo/pnpm store secara interaktif maupun via CLI:

```bat
clean.bat                 :: Menu interaktif lengkap dengan laporan ukuran disk
clean.bat --standard      :: Hapus target/, src-tauri/gen/, dan cache build
clean.bat --quick         :: Hapus cache incremental/Vite/test saja
```

Menjalankan seluruh verifikasi:

```bat
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
pnpm lint
pnpm typecheck
pnpm test
```

Lihat dokumentasi teknik di [docs/DEV-SETUP.md](docs/DEV-SETUP.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), dan [docs/RELEASE.md](docs/RELEASE.md).

---

## Pintasan Keyboard

| Pintasan | Fungsi |
| :--- | :--- |
| `Ctrl + K` atau `/` | Fokus ke bilah pencarian |
| `Ctrl + N` | Buka dialog Tambah Unduhan Baru |
| `Ctrl + ,` | Buka halaman Pengaturan |
| `Alt + 1` .. `Alt + 5` | Pindah cepat antar tab Semua / Aktif / Dijeda / Selesai / Terjadwal |
| `Space` | Jeda atau lanjutkan unduhan yang dipilih |
| `Enter` | Buka halaman Detail untuk baris yang aktif |
| `Delete` | Hapus atau pindahkan item terpilih ke Recycle Bin |
| `Escape` | Bersihkan pencarian / tutup dialog / batal memilih |
