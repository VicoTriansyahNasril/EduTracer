# EduTracer v2 — Dokumen Desain

Tanggal: 2026-12-17 · Status: disetujui untuk mulai dibangun (fondasi)

## 1. Maksud dan alasan

EduTracer menjembatani sekolah dan orang tua: presensi, nilai, tugas, jadwal,
dan surat izin dalam satu aplikasi mobile. Versi 1 (Flutter + Laravel 11, lolos
pendanaan PKM-KI 2024, bersertifikat Hak Cipta) dibangun ulang dari nol karena:

- harus dipakai **banyak sekolah sekaligus** dalam satu sistem, dengan banyak
  pengguna serentak (puncak presensi pagi, musim rapot);
- versi lama punya celah keamanan serius (banyak endpoint tanpa autentikasi,
  misalnya `/guru/tugas`, `/view-child/{parent_id}`), tidak punya konsep
  sekolah, dan pengelolaan dilakukan dari mobile saja;
- teknologi dipilih ulang ke versi stabil terbaru demi keamanan, kecepatan,
  stabilitas, dan ketahanan — tidak terikat pada pilihan versi lama.

Proyek ini juga menjadi portofolio pemiliknya, jadi kualitas kode, dokumentasi,
dan arsitektur harus layak ditunjukkan.

## 2. Tujuan, non-tujuan, anti-tujuan

**Tujuan**
- Multi-sekolah (multi-tenant) sejak hari pertama; data sekolah A tidak pernah
  bocor ke sekolah B.
- Paritas fitur dengan v1 (lihat §6) ditambah peran Admin Sekolah dan web admin.
- Jalur trafik mobile cepat dan stabil saat beban puncak.
- Notifikasi realtime (aplikasi terbuka) dan push (aplikasi tertutup).

**Non-tujuan (untuk v2 awal)**
- Migrasi data dari database v1.
- Chat orang tua–guru, pembayaran SPP, LMS/materi pelajaran.
- Deploy produksi dan load test skala penuh (tahap lanjutan).

**Anti-tujuan** — dianggap gagal walau "jalan":
- Ada endpoint yang bisa membaca data tanpa autentikasi/otorisasi sekolah.
- Laravel ikut melayani trafik mobile.
- Proses berat (PDF rapot, notifikasi massal) memblokir request API.

## 3. Batasan

- Mobile: Flutter (stabil terbaru, saat ini 3.47). Satu aplikasi untuk Orang
  Tua, Guru/Wali Kelas, dan Siswa.
- API utama dan worker: Rust. Web admin: Laravel + Filament.
- Satu monorepo; tiap service tetap bisa di-deploy terpisah.
- Pengembangan lokal dengan Docker Compose; tidak bergantung pada layanan
  berbayar.
- Commit tanpa trailer co-author/atribusi AI.

## 4. Pendekatan yang dipertimbangkan

| Pendekatan | Kelebihan | Kekurangan |
|---|---|---|
| A. Laravel melayani semuanya, Rust hanya realtime | Paling cepat dibangun | Jalur sibuk (presensi, nilai) tetap di PHP |
| **B. Rust melayani semua trafik mobile, Laravel + Filament khusus admin** ✅ | Jalur sibuk di Rust; admin tetap produktif dengan Filament | Dua backend berbagi satu database |
| C. Murni Rust (admin web terpisah, misalnya React) | Satu bahasa backend | Panel admin jauh lebih lama dibangun |

Dipilih **B** (keputusan pemilik setelah diskusi performa): pengguna mobile
yang jumlahnya ribuan dilayani Rust, sedangkan admin sekolah yang jumlahnya
sedikit memakai Laravel + Filament, di mana kecepatan PHP tidak berpengaruh.

## 5. Arsitektur

```
Flutter (orang tua / guru / siswa)
   ├─ HTTPS REST ─────► api-rust (Axum) ─┐
   └─ WebSocket ──────► api-rust /ws     │
                                         ├─► PostgreSQL 18
Admin sekolah (browser)                  │      ▲  tabel outbox_jobs
   └─ HTTPS ──────────► admin-laravel ───┘      │
                        (Laravel 13 + Filament 5)│
                                                 │ SELECT … FOR UPDATE SKIP LOCKED
                        worker-rust ─────────────┘
                          ├─ FCM (push notifikasi)
                          ├─ PDF rapot → object storage (S3-compatible)
                          └─ rekap / ekspor
   Redis 8: cache, rate limit, pub/sub antar instance api-rust untuk WebSocket
```

### 5.1 Komponen

| Folder | Teknologi | Tanggung jawab |
|---|---|---|
| `apps/mobile` | Flutter, flutter_bloc, go_router, dio, freezed, flutter_secure_storage, firebase_messaging | Semua fitur pengguna akhir |
| `apps/admin` | Laravel 13, Filament 5, PHP 8.5, FrankenPHP/Octane | Platform admin & admin sekolah; **pemilik migrasi database** |
| `services/api` | Rust, Axum 0.8, Tokio, SQLx (Postgres), tower-http, utoipa, jsonwebtoken, argon2, tracing | REST + WebSocket untuk mobile |
| `services/worker` | Rust, Tokio, SQLx | Memproses `outbox_jobs`: push FCM, PDF rapot, ekspor |
| `contracts/` | OpenAPI 3.1 hasil ekspor utoipa | Sumber pembuatan client Dart |
| `infra/` | Docker Compose, konfigurasi lokal | Postgres, Redis, object storage S3-compatible, Mailpit |

Kedua crate Rust berada dalam satu Cargo workspace (`services/`), berbagi crate
`domain` untuk tipe dan query bersama.

### 5.2 Multi-tenancy

- Setiap tabel milik sekolah memiliki kolom `school_id`.
- Seorang pengguna bisa menjadi anggota beberapa sekolah (misalnya orang tua
  dengan anak di dua sekolah) lewat tabel `school_memberships` (peran per
  sekolah). Aplikasi mobile punya pemilih sekolah aktif.
- **API Rust**: JWT memuat `sub` (user) dan `sid` (sekolah aktif). Setiap
  request divalidasi terhadap keanggotaan. Seluruh query berjalan di dalam
  transaksi yang men-set `SET LOCAL app.school_id`, dan **Row-Level Security
  PostgreSQL** menolak baris dari sekolah lain sebagai lapisan pertahanan kedua.
- **Laravel/Filament**: memakai fitur tenancy bawaan Filament (tenant =
  `School`), ditambah global scope `school_id`. Platform admin (pemilik
  sistem) mengelola daftar sekolah dari panel terpisah.

### 5.3 Autentikasi dan otorisasi

- Satu tabel `users` dipakai bersama. Password di-hash dengan **Argon2id**
  (format PHC). Rust (`argon2`) dan PHP (`password_hash`/driver `argon2id`
  Laravel) saling kompatibel.
- Mobile: access token JWT berumur pendek (15 menit, ES256) dan refresh token
  acak yang dirotasi setiap dipakai. Refresh token disimpan dalam bentuk hash
  di tabel `refresh_tokens`, sehingga logout dan pencabutan sesi bisa langsung
  berlaku. Token di perangkat disimpan di `flutter_secure_storage`.
- Admin web: sesi Laravel (cookie httpOnly, CSRF), dengan 2FA Filament untuk
  platform admin.
- Otorisasi berbasis peran per sekolah: `school_admin`, `teacher`, `student`,
  `parent`, ditambah pemeriksaan kepemilikan (misalnya guru hanya bisa menilai
  kelas yang diajarnya, orang tua hanya melihat anak yang terhubung).
- Rate limit login dan endpoint sensitif (Redis).

### 5.4 Pekerjaan latar belakang: outbox transaksional

API dan Laravel menulis baris `outbox_jobs` (`kind`, `payload` jsonb,
`run_after`, `attempts`, `status`) **di transaksi yang sama** dengan perubahan
datanya, sehingga tidak ada job yang hilang. Worker mengambil job dengan
`FOR UPDATE SKIP LOCKED` (aman dijalankan banyak instance), memakai retry
dengan backoff, dan memindahkan job yang gagal permanen ke status `dead`.
`LISTEN/NOTIFY` dipakai untuk membangunkan worker lebih cepat. Laravel tidak
memakai queue PHP untuk job lintas bahasa.

### 5.5 Realtime dan notifikasi

- `GET /ws` (JWT): klien berlangganan kanal miliknya. Event dipublikasikan
  lewat Redis pub/sub agar semua instance API menerimanya.
- Setiap event penting juga dibuat sebagai baris `notifications` (riwayat di
  aplikasi) dan job push FCM untuk perangkat di `device_tokens`.

### 5.6 File

Lampiran (surat izin, tugas, PDF rapot) disimpan di object storage
S3-compatible. API memberikan **presigned URL** untuk upload/unduh, dengan
validasi tipe dan ukuran, dan menyimpan kunci objeknya di database. Server API
tidak menyimpan file.

## 6. Domain dan fitur

### 6.1 Model data inti

Semua primary key memakai UUIDv7 (`uuidv7()` bawaan PostgreSQL 18). Semua
waktu disimpan dalam `timestamptz`, dan zona waktu ditentukan per sekolah.

- `schools` (nama, slug, zona waktu, alamat, logo)
- `users` (nama, email unik, telepon, hash password, `is_platform_admin`)
- `school_memberships` (user, sekolah, peran, status)
- `academic_years`, `terms` (semester)
- `classes` (sekolah, tahun ajaran, nama, tingkat, wali kelas)
- `class_enrollments` (kelas, siswa)
- `subjects` (sekolah, kode, nama)
- `class_subjects` (kelas, mapel, guru pengampu)
- `schedules` (class_subject, hari, jam mulai/selesai, ruang)
- `guardianships` (orang tua, siswa, hubungan, status). Dihubungkan lewat
  **kode undangan** yang diterbitkan admin sekolah, menggantikan fitur v1 yang
  membolehkan orang tua mencari siswa mana pun.
- `attendance_sessions` (class_subject, jadwal, tanggal, metode manual/QR,
  rahasia QR berotasi, dibuka/ditutup) dan `attendance_records` (sesi, siswa,
  status hadir/terlambat/sakit/izin/alpa, sumber, waktu)
- `assignments` (class_subject, judul, deskripsi, tenggat, nilai maksimum,
  lampiran) dan `submissions` (tugas, siswa, file, waktu, nilai, umpan balik,
  status)
- `grade_items` (class_subject, semester, jenis: tugas/kuis/UTS/UAS, bobot) dan
  `grades` (item, siswa, nilai)
- `report_cards` (siswa, kelas, semester, status draft/terbit, kunci PDF)
- `leave_requests` (siswa, pengaju, rentang tanggal, jenis sakit/izin/lainnya,
  alasan, lampiran, status menunggu/disetujui/ditolak, peninjau)
- `announcements` (sekolah, audiens, judul, isi)
- `notifications`, `device_tokens`, `refresh_tokens`, `outbox_jobs`,
  `audit_logs`

### 6.2 Fitur per peran (paritas v1 + peningkatan)

**Admin sekolah (web, Filament)**: profil sekolah, tahun ajaran dan semester,
kelas, mapel, penugasan guru, jadwal, impor siswa/guru/orang tua dari Excel,
penerbitan kode undangan orang tua, pengumuman, rekap kehadiran per kelas,
penerbitan rapot, dan audit log.

**Guru / wali kelas (mobile)**: jadwal mengajar, presensi manual atau QR
(peningkatan), tugas beserta lampiran, menilai pengumpulan, input nilai, serta
meninjau surat izin. Wali kelas juga melihat rekap kelasnya.

**Orang tua (mobile)**: menghubungkan anak lewat kode undangan, notifikasi
presensi realtime dan push, nilai dan rapot, tugas dan tenggatnya, mengajukan
surat izin dengan lampiran, jadwal, dan pengumuman.

**Siswa (mobile)**: jadwal, tugas dan pengumpulan, nilai pribadi, rekap
kehadiran, presensi dengan memindai QR (peningkatan), dan pengumuman.

Peningkatan setelah inti stabil (belum dijadwalkan): grafik perkembangan
nilai, kalender akademik, chat.

## 7. Kualitas dan non-fungsional

- **Performa**: index pada setiap foreign key dan kolom filter, paginasi
  berbasis cursor, tanpa query N+1, cache Redis untuk data yang sering dibaca
  dan jarang berubah (jadwal, profil sekolah), connection pool SQLx, dan
  payload ringkas.
- **Keamanan**: semua endpoint terautentikasi kecuali login/refresh/health,
  RLS, validasi input, header keamanan, CORS ketat, rahasia hanya di
  environment, audit log untuk aksi admin, dan `cargo audit`/`composer audit`
  di CI.
- **Ketahanan**: graceful shutdown, health dan readiness endpoint, retry
  dengan backoff di worker, timeout di semua panggilan keluar, dan migrasi
  aditif (kompatibel dengan aplikasi mobile versi lama).
- **Observabilitas**: `tracing` dengan log JSON terstruktur, request id, dan
  OpenTelemetry (opsional).
- **API**: berversi (`/v1`), error konsisten (RFC 9457 problem+json), dan
  OpenAPI dari utoipa diekspor ke `contracts/openapi.json` serta dicek di CI.
- **Pengujian**: test integrasi Rust dengan database sungguhan (`sqlx::test`),
  Pest untuk Laravel, unit dan widget test Flutter, serta k6 di tahap lanjutan.

## 8. Tahapan

| Tahap | Isi |
|---|---|
| M0 Fondasi | Monorepo, Docker Compose, scaffold keempat komponen, health check, CI |
| M1 Tenancy & akun | Sekolah, keanggotaan, login/refresh/logout, RLS, panel platform & sekolah, impor pengguna |
| M2 Struktur akademik | Tahun ajaran, semester, kelas, mapel, pengampu, jadwal (admin + API baca mobile) |
| M3 Presensi | Sesi manual/QR, rekap, realtime WS, push FCM lewat worker |
| M4 Tugas | Tugas, lampiran presigned, pengumpulan, penilaian |
| M5 Nilai & rapot | Item nilai, input nilai, rapot PDF oleh worker |
| M6 Izin & pengumuman | Surat izin end-to-end, pengumuman, kode undangan orang tua |
| M7 Pengerasan | Load test k6, observabilitas, review keamanan |

## 9. Diserahkan ke pembangun

- Struktur folder internal tiap komponen mengikuti konvensi idiomatis masing-masing.
- Pilihan crate kecil (misalnya `validator`, `tower_governor`, `aws-sdk-s3`)
  dan library pembuat PDF di worker.
- Image object storage S3-compatible untuk lokal: pilih yang masih aktif
  dipelihara (image komunitas MinIO sudah tidak didistribusikan).
- Detail desain UI mobile (Material 3, tema, lokalisasi id/en).
