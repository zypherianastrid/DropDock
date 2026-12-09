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

## Apa itu DropDock?

**DropDock** adalah aplikasi pengelola unduhan desktop sumber terbuka (open-source) berkecepatan tinggi khusus untuk **Windows 64-bit (`x86_64`)**. Tanpa beban memori Electron maupun antarmuka klasik usang, DropDock menggabungkan mesin transfer asinkron murni berbasis **Rust** (`tokio` + `reqwest` + `librqbit` + `rusqlite`) dengan antarmuka **Tauri 2 + React 19** yang bersih, responsif, dan mendukung mode Terang, Gelap, serta Sistem.

Mulai dari file tunggal, video, batch URL wildcard, pembaruan tautan kedaluwarsa tanpa mengulang dari nol, hingga unduhan **BitTorrent & Magnet**, DropDock menampung, mengelompokkan, memverifikasi, dan menjaga integritas setiap file di basis data SQLite WAL lokal.

---

## Kelebihan DropDock Dibandingkan Aplikasi Lain

| Fitur & Kemampuan | **DropDock** | Internet Download Manager (IDM) | Free Download Manager (FDM) | JDownloader 2 | Motrix |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Rust Engine + Tauri 2 (Installer ~8 MB)** | ✅ Ya | ❌ MFC Klasik | ❌ C++ / Qt | ❌ Berat (JVM) | ❌ Berat (Electron) |
| **HTTP Multi-Segmen (`1–32` koneksi + segment stealing)** | ✅ Ya | ✅ Ya | ✅ Ya | ✅ Ya | ⚠️ aria2 Statis |
| **Dukungan BitTorrent / Magnet + Checklist File** | ✅ Bawaan (`librqbit`) | ❌ Tidak Ada | ✅ Ya | ❌ Tidak Ada | ✅ Lewat aria2 |
| **Throttle Otomatis Saat Panggilan / Mikrofon Aktif** | ✅ Otomatis (WASAPI) | ❌ Tidak Ada | ❌ Tidak Ada | ❌ Tidak Ada | ❌ Tidak Ada |
| **Aturan Routing File Otomatis (`ext`, `domain`, `regex`, `MIME`, `size`)** | ✅ Prioritas + Ekspor/Impor | ⚠️ Hanya Ekstensi | ⚠️ Dasar | ⚠️ Packagizer | ❌ Tidak Ada |
| **Verifikasi Multi-Hash (`SHA-256/1`, `MD5`, `CRC32`) & Uji ZIP** | ✅ Bawaan | ❌ Tidak Ada | ❌ Tidak Ada | ⚠️ CRC Dasar | ❌ Tidak Ada |
| **Auto-Ekstrak Aman (Anti Zip-Slip) & Scan Windows Defender** | ✅ Bawaan | ❌ Tidak Ada | ❌ Tidak Ada | ✅ Ekstrak Saja | ❌ Tidak Ada |
| **NTFS `Zone.Identifier` (MOTW) & Perbarui URL Kedaluwarsa** | ✅ Bawaan | ✅ Ya | ⚠️ Sebagian | ❌ Tidak Ada | ❌ Tidak Ada |
| **Mini Window dengan 32 Segmen Live Scrollable & Tray 2× Klik** | ✅ Ya | ⚠️ Klasik | ❌ Tidak Ada | ❌ Tidak Ada | ❌ Tidak Ada |
| **Lisensi & Privasi** | ✅ Gratis & Lokal Penuh | ❌ Berbayar / Trial | ⚠️ Inti Tertutup | ⚠️ Adware Installer | ✅ Open Source |

### Keunggulan Utama

1. **Mesin Transfer Rust Berkecepatan Maksimal**: Hingga `32` segmen paralel per file (`128` koneksi global), penulisan acak presisi teralokasi (`PositionalWriter`), perlindungan `If-Range` / `ETag`, pencurian segmen lambat otomatis (*segment stealing*), dan dukungan proxy `System` / `HTTP` / `SOCKS5`.
2. **Satu Antrean Terpadu untuk HTTP & BitTorrent**: Pratinjau file di dalam magnet atau `.torrent`, pilih hanya file yang diperlukan, batasi kecepatan *upload/seeding*, serta pantau jumlah *peer* dan *seeder* secara langsung.
3. **Cerdas Saat Rapat atau Panggilan Suara**: Memantau penggunaan mikrofon Windows (`WASAPI`) dan menurunkan kecepatan unduh sementara agar suara panggilan video tetap jernih tanpa putus-putus.
4. **Mini Window & System Tray Praktis**: Muncul otomatis di tengah layar saat tautan terdeteksi atau selesai, menampilkan 6 segmen aktif sekaligus (dapat di-scroll hingga `#32`), memutar nada selesai WAV terpadu, dan dapat dibuka kembali kapan saja cukup dengan **klik 2× pada ikon DropDock di system tray**.
5. **Keamanan & Pengelolaan File Menyeluruh**: Menyematkan penanda `Zone.Identifier` NTFS, memeriksa checksum dan arsip ZIP tanpa mengekstrak, memindai dengan Windows Defender, serta merutekan file secara otomatis berdasarkan ratusan ekstensi dan kategori bawaan.
6. **Bebas Iklan & Transparan**: Tidak ada akun wajib, pelacakan telemetri, atau pop-up lisensi; mendukung pembaruan bertanda tangan kriptografi `Ed25519`.

---

## Tangkapan Layar Terbaru

### Unduhan Aktif, Grafik Kecepatan Halus & Koneksi (`32 / 32`)
![DropDock Active Transfers Light](docs/screenshots/active-transfers-light.png)

### Mini Window dengan Koneksi Segmen Scrollable (6 Baris Terlihat)
<p align="center">
  <img src="docs/screenshots/mini-window-segments.png" width="440" alt="DropDock Mini Window 6 Visible Segments" />
</p>

### Pustaka Selesai & Tab Detail Files (Mode Terang & Gelap)
![DropDock Completed Queue Light](docs/screenshots/completed-queue-light.png)

![DropDock Detail Files Dark](docs/screenshots/detail-files-dark.png)

### Telemetri Peer BitTorrent & Pemilihan File Selektif
![DropDock Torrent Checklist Dark](docs/screenshots/torrent-detail-dark.png)

### Pengaturan, Tentang Aplikasi, Pilihan Bahasa & Ekstensi Browser
![DropDock Settings General Light](docs/screenshots/settings-general-light.png)

![DropDock Settings About Light](docs/screenshots/settings-about-light.png)

![DropDock Browser Extensions Dark](docs/screenshots/settings-extensions-dark.png)

---

## Rincian Stack Teknologi

| Lapisan | Teknologi |
| :--- | :--- |
| **Inti Unduhan (`crates/engine`)** | Rust, Tokio (`rt-multi-thread`), Reqwest (`native-tls`, `http2`, `socks`), `librqbit`, `rusqlite` (SQLite WAL), `zip`, `sha2`, `sha1`, `md-5`, `crc32fast`, Windows Win32 (`Power`, `WASAPI`, `Registry`, `MOTW`) |
| **Host Desktop (`src-tauri`)** | Tauri 2, `tauri-specta` (IPC aman tipe), `tauri-plugin-updater` (Ed25519), `tauri-plugin-notification`, `tauri-plugin-autostart`, System Tray & Named Pipe `--native-messaging` |
| **Antarmuka (`src`)** | React 19, TypeScript (strict), Tailwind CSS v4, React Aria Components, Zustand 5, Wouter, i18next (`en-US` default & `id-ID`), Vite 8, `Instrument Sans` & `Spline Sans Mono` |
| **Ekstensi Browser (`extension`)** | Ekstensi Manifest V3 untuk Chrome, Microsoft Edge, Firefox, Brave, dan browser Chromium melalui Windows Native Messaging |

---

## Instalasi & Mulai Cepat

### Pengguna (Windows 10/11 x64)
Unduh installer terbaru (`DropDock_1.0.0_x64-setup.exe`) melalui halaman **[GitHub Releases](https://github.com/zypherianastrid/DropDock/releases)**.

### Pengembang (Build dari Source)

```bat
pnpm install
scripts\dev.bat
```

Membangun installer NSIS x64:

```bat
scripts\build-installer.bat
```

Hasil installer: `target\release\bundle\nsis\DropDock_1.0.0_x64-setup.exe`.

Lihat juga [docs/DEV-SETUP.md](docs/DEV-SETUP.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), dan [docs/RELEASE.md](docs/RELEASE.md).
