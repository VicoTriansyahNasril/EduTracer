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
just up-full             # Postgres, Redis, S3, Mailpit, admin, api, worker
```

| Layanan | Alamat |
|---|---|
| API | http://localhost:8100 (`/health`, `/ready`, `/v1`, `/openapi.json`) |
| Admin | http://localhost:8101/admin (login dengan `ADMIN_EMAIL` / `ADMIN_PASSWORD`) |
| Mailpit | http://localhost:8125 |
| Konsol S3 (RustFS) | http://localhost:9101 |
| PostgreSQL | `localhost:55432` |

Perintah lain: `just test`, `just lint`, `just fmt`, `just gen-api`,
`just dev-api` (API tanpa container), `just dev-mobile`, `just down`.
