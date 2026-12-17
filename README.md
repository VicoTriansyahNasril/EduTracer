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
