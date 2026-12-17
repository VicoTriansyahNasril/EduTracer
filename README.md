# EduTracer

Jembatan digital antara sekolah dan orang tua: presensi realtime, nilai dan
rapot, tugas, jadwal, serta surat izin. Satu sistem melayani **banyak sekolah**
sekaligus.

> Versi 2 (dibangun ulang). Versi 1 lolos pendanaan PKM-KI 2024 dan memiliki
> Sertifikat Hak Cipta.

## Arsitektur

```
Flutter (orang tua / guru / siswa) ──REST + WebSocket──► services/api (Rust, Axum)
                                                              │
Admin sekolah (browser) ──► apps/admin (Laravel 13 + Filament 5)
                                                              │
                              PostgreSQL 18 ◄─────────────────┤ Redis 8
                                   ▲  outbox_jobs
                                   └── services/worker (Rust): push FCM, PDF rapot, rekap
```

| Folder | Isi |
|---|---|
| `apps/mobile` | Aplikasi Flutter (bloc, go_router, dio) |
| `apps/admin` | Panel admin Laravel + Filament; **pemilik migrasi database** |
| `services/api` | API mobile (Rust, Axum, SQLx) |
| `services/worker` | Pemroses job latar belakang (Rust) |
| `services/domain` | Tipe bersama api dan worker |
| `contracts/openapi.json` | Kontrak API, diekspor dari kode Rust |
| `infra/` | Docker Compose untuk lokal |
| `docs/` | Dokumen desain dan keputusan |

Desain lengkap: [docs/superpowers/specs/2026-12-17-edutracer-design.md](docs/superpowers/specs/2026-12-17-edutracer-design.md).

## Menjalankan secara lokal

Butuh: Docker, [just](https://just.systems), Rust (stable), Flutter.
PHP tidak perlu dipasang; Laravel berjalan di container.

```bash
cp .env.example .env     # isi password; APP_KEY dari `just gen-key`
just gen-jwt-keys        # salin JWT_PRIVATE_KEY / JWT_PUBLIC_KEY ke .env
just up-full             # Postgres, Redis, S3, Mailpit, admin, api, worker
```

Volume Postgres yang dibuat sebelum M1 belum punya role `edutracer_api`;
jalankan `just db-roles` sekali (idempoten).

| Layanan | Alamat |
|---|---|
| API | http://localhost:8100 (`/health`, `/ready`, `/v1`, `/openapi.json`) |
| Panel platform | http://localhost:8101/platform (admin platform dari `ADMIN_EMAIL` / `ADMIN_PASSWORD`) |
| Panel sekolah | http://localhost:8101/admin (admin sekolah; `/admin/{slug-sekolah}`) |
| Mailpit | http://localhost:8125 |
| Konsol S3 (RustFS) | http://localhost:9101 |
| PostgreSQL | `localhost:55432` |

Perintah lain: `just test`, `just lint`, `just fmt`, `just gen-api`,
`just dev-api` (API tanpa container), `just dev-mobile`, `just down`.

## Akun dan sekolah

1. Admin platform masuk ke `/platform`, membuat sekolah, lalu menambahkan
   admin sekolah pertama (aksi **Tambah admin sekolah**).
2. Admin sekolah masuk ke `/admin`, mengelola anggota (guru, siswa, orang
   tua) dan bisa menonaktifkannya. Impor massal lewat **Impor CSV**; unduh
   contoh file dari dialog impor. Dari Excel: *Simpan sebagai CSV*.

   | Kolom | Wajib | Keterangan |
   |---|---|---|
   | `name` | untuk akun baru | |
   | `email` | ya | kunci akun; akun yang sudah ada tidak diubah |
   | `phone` | tidak | |
   | `role` | ya | `guru`/`teacher`, `siswa`/`student`, `orang_tua`/`parent`, `admin_sekolah` |
   | `password` | untuk akun baru | minimal 8 karakter |

3. Pengguna masuk di aplikasi mobile. Jika terdaftar di beberapa sekolah,
   aplikasi meminta memilih sekolah; berandanya mengikuti peran.

Satu akun bisa menjadi anggota beberapa sekolah dengan peran berbeda. Data
antarsekolah dipisahkan oleh Row-Level Security PostgreSQL.

## Struktur akademik

Admin sekolah mengelola struktur akademik di grup menu **Akademik** panel
`/admin`, dengan urutan:

1. **Tahun Ajaran** — buat tahun ajaran (mis. `2026/2027`), tambahkan
   semester di dalamnya (tanggal semester harus di dalam tahun ajaran), lalu
   **Jadikan aktif**. Hanya satu tahun ajaran aktif per sekolah; mengaktifkan
   yang baru menonaktifkan yang lama.
2. **Mapel** — kode (otomatis huruf besar, unik per sekolah) dan nama.
3. **Kelas** — nama, tingkat (1–12), wali kelas (guru aktif sekolah ini).
   Di halaman kelas: tab **Siswa** (satu siswa hanya di satu kelas per tahun
   ajaran) dan **Mapel & pengampu** (mapel + guru pengampu).
4. **Jadwal** — slot mingguan per mapel kelas: hari, jam mulai–selesai
   (jam dinding zona waktu sekolah), ruang. Slot yang bentrok untuk kelas
   yang sama atau guru yang sama (dalam satu tahun ajaran) ditolak;
   07.00–08.00 lalu 08.00–09.00 tidak dianggap bentrok.

Di aplikasi mobile, guru membuka **Jadwal mengajar** dan siswa **Jadwal
pelajaran** dari beranda (tahun ajaran aktif). Jadwal anak untuk orang tua
menyusul setelah fitur tautan orang tua–anak.

Endpoint API (hanya baca): `GET /v1/academic-years/active`,
`GET /v1/classes`, `GET /v1/classes/{id}`, `GET /v1/classes/{id}/schedule`,
`GET /v1/schedule?as=teacher|student`. Rincian di `contracts/openapi.json`.

## Presensi

Guru membuka **Jadwal mengajar**, mengetuk slot hari ini, lalu memilih
**Manual** (daftar siswa dengan status Hadir/Terlambat/Sakit/Izin/Alpa) atau
**Kode QR**. Kode QR di layar guru berganti tiap 30 detik; siswa memindainya
dari **Pindai QR presensi** di beranda. Pindaian setelah batas terlambat
(jam mulai slot + `ATTENDANCE_LATE_MINUTES`, bawaan 15 menit) tercatat
Terlambat. Saat sesi ditutup, siswa yang belum tercatat menjadi Alpa.
Status manual dari guru tidak pernah ditimpa pindaian.

Siswa melihat riwayat dan rekap di **Kehadiran saya**, dan menerima
notifikasi di aplikasi (ikon lonceng, realtime lewat WebSocket `/v1/ws`).
Admin sekolah melihat **Sesi Presensi** dan **Rekap Presensi** per kelas
di panel `/admin` (hanya baca).

Push notification: worker memakai `PUSH_PROVIDER=log` (bawaan; hanya
mencatat ke log). Pengiriman FCM sungguhan menunggu project Firebase
(`FCM_PROJECT_ID`, service account lewat `GOOGLE_APPLICATION_CREDENTIALS`,
dan konfigurasi Firebase di aplikasi).

## Tugas

Guru membuka **Tugas** dari beranda, memilih mata pelajaran yang diampu,
lalu membuat tugas dengan tenggat, nilai maksimal dan lampiran (PDF,
dokumen Office, gambar, teks, ZIP; maks. `UPLOAD_MAX_BYTES`, bawaan 20 MB).
Siswa melihat tugasnya di **Tugas saya**, mengunduh lampiran, dan
mengumpulkan jawaban berupa catatan dan/atau file. Pengumpulan boleh diulang
sampai dinilai; setelah tenggat ditandai **Terlambat** (atau ditolak jika
guru mematikan "boleh terlambat"). Guru melihat daftar pengumpulan per siswa
dan memberi nilai (bilangan bulat 0 sampai nilai maksimal) serta umpan balik.
Siswa mendapat notifikasi saat ada tugas baru dan saat tugas dinilai.
Admin sekolah melihat **Tugas** dan pengumpulannya di panel `/admin`
(hanya baca). Akses orang tua menyusul bersama tautan orang tua–anak.

File tidak melewati API: aplikasi meminta URL unggah bertanda tangan
(`POST /v1/uploads`), mengunggah langsung ke S3, lalu melampirkan id file ke
tugas atau pengumpulan. Unduhan memakai URL bertanda tangan
(`GET /v1/attachments/{id}/download`). Lokal memakai RustFS: isi
`S3_SECRET_KEY` di `.env`, jalankan `just s3-bucket` sekali. Tanpa
`S3_ENDPOINT` fitur lampiran menjawab `503 storage-not-configured`.
Aplikasi di emulator/perangkat butuh `S3_PUBLIC_ENDPOINT` yang bisa
dijangkau perangkat (bawaan `http://localhost:9100`).

Endpoint: `GET /v1/me/class-subjects`, `GET|POST /v1/assignments`,
`GET|PUT|DELETE /v1/assignments/{id}`, `PUT /v1/assignments/{id}/submission`,
`GET /v1/assignments/{id}/submissions`, `GET /v1/submissions/{id}`,
`PUT /v1/submissions/{id}/grade`. Rincian di `contracts/openapi.json`.

## Nilai dan rapot

Guru membuka **Nilai** dari beranda, memilih mapel & kelas serta semester,
lalu membuat item nilai (Tugas, Kuis, UTS, UAS) dengan bobot (1–100) dan
nilai maksimum (1–1000). Item bisa diambil dari tugas mapel yang sama: nilai
pengumpulan yang sudah dinilai disalin otomatis dan bisa diambil ulang
(tombol sinkron). Nilai dimasukkan per siswa sekaligus; siswa yang nilainya
berubah mendapat notifikasi. Wali kelas bisa melihat (tidak mengubah) nilai
kelasnya.

Siswa melihat **Nilai saya** per semester: rata-rata tiap mapel dan
rata-rata keseluruhan. Rata-rata mapel = Σ(bobot × nilai/maks) / Σ bobot ×
100 atas item yang sudah dinilai, dibulatkan 2 desimal; rata-rata
keseluruhan = rata-rata dari rata-rata mapel.

Rapot dikelola admin sekolah di panel `/admin` (menu **Nilai → Rapot**):
"Buat draf rapot" per kelas dan semester, isi catatan wali kelas, terbitkan
(satu per satu atau massal), kembalikan ke draf untuk koreksi, render ulang,
dan unduh PDF. Worker menghitung isi rapot (nilai per mapel, rata-rata,
rekap kehadiran) dan membuat PDF A4 ke S3. Draf selalu dihitung ulang;
rapot terbit dibekukan (dihitung ulang hanya saat diterbitkan). Siswa
mendapat notifikasi setelah PDF rapot terbit siap, lalu membuka **Rapot**
di aplikasi dan mengunduh PDF.

Worker butuh akses S3 untuk menulis PDF: `S3_INTERNAL_ENDPOINT` (alamat yang
dijangkau worker, di compose `http://s3:9000`; jika kosong memakai
`S3_ENDPOINT`), `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY`, `S3_SECRET_KEY`.
Panel admin memakai nama yang sama dengan `S3_PUBLIC_ENDPOINT` (alamat yang
dibuka browser) untuk tautan unduh. Tanpa S3 rapot tetap dibuat, tetapi
render gagal dengan pesan jelas dan unduhan menjawab `409 pdf-not-ready`.

Endpoint: `GET|POST /v1/grade-items`, `GET|PUT|DELETE /v1/grade-items/{id}`,
`PUT /v1/grade-items/{id}/grades`, `POST /v1/grade-items/{id}/sync`,
`GET /v1/me/grades`, `GET /v1/report-cards`, `GET /v1/report-cards/{id}`,
`GET /v1/report-cards/{id}/download`. Orang tua membuka nilai dan rapot anak
lewat beranda orang tua (lihat bagian berikut).

## Orang tua, surat izin dan pengumuman

Admin sekolah menerbitkan **kode undangan** per siswa di panel `/admin`
(menu **Orang tua**): 8 karakter seperti `ABCD-2345`, berlaku 7 hari, sekali
pakai, ditampilkan sekali saja (yang disimpan hanya hash SHA-256). Orang tua
memasukkan kode di aplikasi (**Tautkan anak**); kode salah, kedaluwarsa atau
sudah dipakai selalu dijawab sama, dan percobaan dibatasi per akun. Admin
bisa mencabut kode yang belum dipakai dan mencabut tautan orang tua.

Beranda orang tua menampilkan anak yang tertaut sebagai pilihan; untuk anak
terpilih tersedia jadwal, kehadiran, tugas (tanpa unduh berkas), nilai, rapot
dan surat izin. Endpoint siswa yang sama dipakai dengan parameter
`student_id`; orang tua tanpa tautan aktif mendapat `404`. Notifikasi
presensi, tugas, nilai, rapot dan surat izin dikirim ke siswa dan orang tua
yang tertaut.

**Surat izin**: siswa (untuk dirinya) atau orang tua (untuk anak) memilih
jenis Sakit/Izin/Lainnya, rentang tanggal (paling lama 30 hari, mulai paling
lambat 30 hari lalu), alasan, dan maksimal 5 lampiran. Wali kelas mendapat
notifikasi lalu menyetujui atau menolak (admin sekolah juga bisa); persetujuan
mengubah presensi **alpa** pada rentang itu menjadi sakit/izin. Pengaju bisa
membatalkan selama masih menunggu. Panel admin menampilkan surat izin (baca
saja).

**Pengumuman** ditulis dan diterbitkan admin di panel untuk audiens Semua,
Orang tua, Siswa atau Guru; penerbitan memberi notifikasi ke audiens itu.
Aplikasi menampilkan menu **Pengumuman** di beranda semua peran.

Endpoint: `POST /v1/guardianships`, `GET /v1/me/children`,
`GET|POST /v1/leave-requests`, `GET /v1/leave-requests/{id}`,
`POST /v1/leave-requests/{id}/cancel`, `POST /v1/leave-requests/{id}/review`,
`GET /v1/announcements`, `GET /v1/announcements/{id}`.

Semua layar mobile (login, pilih sekolah, beranda, jadwal, presensi, tugas,
nilai, rapot, tautkan anak, surat izin, pengumuman) diuji pada ponsel kecil 320x568, ponsel berponi 390x844 (tegak
dan mendatar), tablet 1024x768 dan skala teks 2.0; layar nilai dan rapot
memakai dua kolom mulai lebar 700 px.

## Perawatan dan keamanan

**Worker** menjalankan perawatan setiap 5 menit (satu instance saja lewat
advisory lock Postgres): menghapus berkas S3 yang tidak lagi dipakai (lampiran
yang dihapus, unggahan yang tidak pernah dilampirkan dalam 24 jam, PDF rapot
versi lama), membersihkan job outbox lama, refresh token kedaluwarsa dan
notifikasi lama yang sudah dibaca, lalu mengirim **pengingat tenggat**: siswa
yang belum mengumpulkan dan orang tuanya mendapat notifikasi "Tenggat tugas"
sekali, 24 jam sebelum tenggat (lagi bila tenggat diubah guru).

**Jadwal** disimpan di cache Redis selama 10 menit; setiap perubahan data
akademik di panel admin langsung membuat cache lama tidak terpakai (versi per
sekolah yang dinaikkan trigger Postgres). Bila Redis mati, API membaca
database.

**API**: `GET /metrics` (format Prometheus, butuh `METRICS_TOKEN` sebagai
bearer; tanpa variabel itu `404`), header keamanan di semua respons,
`Cache-Control: no-store` di `/v1`, body JSON maksimal 64 KiB (`413`), dan
batas tulis per pengguna (unggah 60, surat izin 20, tugas/nilai 300 per 10
menit; `429` dengan `Retry-After`). Panel admin mengirim header keamanan
(HSTS bila lewat HTTPS).

Variabel lingkungan baru (semua opsional): worker `WORKER_MAINTENANCE_SECS`,
`UNATTACHED_UPLOAD_HOURS`, `RETAIN_DONE_JOBS_DAYS`, `RETAIN_DEAD_JOBS_DAYS`,
`RETAIN_REFRESH_TOKENS_DAYS`, `RETAIN_READ_NOTIFICATIONS_DAYS`,
`MAINTENANCE_BATCH`, `REMINDER_LEAD_HOURS`; API `METRICS_TOKEN`,
`WRITE_LIMIT_UPLOADS`, `WRITE_LIMIT_LEAVE_REQUESTS`, `WRITE_LIMIT_COURSEWORK`,
`WRITE_LIMIT_WINDOW_SECS`.

## Uji beban

Skenario k6 `loadtest/pagi.js` meniru jam sibuk pagi satu sekolah: 30 guru membuka sesi presensi dan menyimpan daftar hadir, sementara 300 siswa dan 300 orang tua membaca jadwal, presensi dan notifikasi (naik bertahap selama 2 menit). Ambang: p95 baca < 300 ms, p95 tulis < 500 ms, error < 1 %.

```sh
just seed-load '<kata-sandi>'                 # sekolah uji-beban (bukan production)
just load-test '<kata-sandi>'                 # API di http://host.docker.internal:8100
just load-test '<kata-sandi>' http://host.docker.internal:58200 uji-beban
```

Seeder `php artisan edutracer:seed-load` membuat 30 kelas × 10 siswa, satu guru per kelas, satu orang tua per siswa dan jadwal hari ini; akun `guru{n}@{slug}.test`, `siswa{n}@{slug}.test`, `ortu{n}@{slug}.test` memakai kata sandi dari baris perintah (tidak disimpan di repo). Perintah ini menolak berjalan di production dan aman dijalankan ulang untuk slug yang sama. Jangan arahkan k6 ke production.

