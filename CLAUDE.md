# CLAUDE.md

Project context for AI agents and contributors.

## Overview
EduTracer v2: a multi-school (multi-tenant) platform connecting schools and
parents — attendance (manual/QR, realtime), grades and report cards,
assignments, schedules, leave requests. Mobile app for parents, teachers and
students; web admin for school admins and the platform admin. Rebuilt from a
Laravel 11 v1 that had no tenancy and many unauthenticated endpoints.
Design doc (source of truth for scope and milestones):
`docs/superpowers/specs/2026-12-17-edutracer-design.md`.

Milestones: **M1 Tenancy & akun done** (DB roles + RLS, JWT auth with
refresh rotation, platform and school panels, CSV member import, mobile login /
school picker / role homes; plan `docs/superpowers/plans/2026-12-17-m1-tenancy-auth.md`).
**M2 Struktur akademik done** (academic
years/terms, classes, enrollments, subjects, pengampu, weekly schedules;
plan `docs/superpowers/plans/2026-12-17-m2-academic-structure.md`; Pest and
Rust integration suites green against Postgres + Redis, E2E smoke test
passed). **M3 Presensi done** (attendance sessions manual/QR, rotating QR
tokens, recaps, in-app notifications, WebSocket realtime, push jobs through a
pluggable sender — FCM not wired yet; plan
`docs/superpowers/plans/2026-12-17-m3-attendance.md`). **M4 Tugas done**
(assignments with due date and attachments, student submissions, grading,
S3 presigned uploads/downloads, read-only Filament views, safe-area and
responsive audit of the M1/M2 mobile screens; plan
`docs/superpowers/plans/2026-12-17-m4-assignments.md`). **M5 Nilai & rapot
done** (grade items with weights, bulk score entry, import from assignments,
student averages, report card drafts/publish in Filament, PDF rendered by the
worker to S3, mobile Nilai / Nilai saya / Rapot; plan
`docs/superpowers/plans/2026-12-17-m5-grades-report-cards.md`). **M6 Izin,
pengumuman & orang tua done** (invite codes, guardianships, parent read
access via `student_id`, leave requests with review, announcements; plan
`docs/superpowers/plans/2026-12-17-m6-leave-announcements-guardians.md`).
**M7 Hardening done** (S3 orphan cleanup and retention purges in a worker
maintenance loop, due-date reminders, Redis schedule cache versioned by
Postgres triggers, `/metrics`, security headers, JSON body limit, write
limiter, admin security headers, k6 load test; plan
`docs/superpowers/plans/2026-12-17-m7-hardening.md`).

## Architecture
- `apps/mobile` — Flutter 3.47, flutter_bloc + go_router + dio. Feature-first:
  `lib/features/<feature>/{data,presentation}`; `lib/core` for config/network.
  Talks **only** to `services/api`. `ApiClient.dio` carries `AuthInterceptor`
  (bearer + single-flight refresh on 401); `ApiClient.plain` has no
  interceptors and is used by `AuthApi` and for retries. `AuthCubit` state
  drives go_router redirects (`app/router.dart::redirectFor`). Tokens live in
  `SecureTokenStore` (flutter_secure_storage).
- `services/` — Cargo workspace (Rust 1.100, edition 2024):
  - `api`: Axum 0.8, SQLx 0.9 (Postgres), redis, utoipa, tower-http.
    `lib.rs::app()` builds the router (used by `main` and tests).
    `/health` (liveness), `/ready` (DB + Redis), `/v1/*`, `/openapi.json`.
    Academic reads (`routes/academic.rs`): `GET /v1/academic-years/active`,
    `/v1/classes` (cursor), `/v1/classes/{id}`, `/v1/classes/{id}/schedule`,
    `/v1/schedule?as=teacher|student` (active year, whole week). Class
    visibility: school_admin all, teacher homeroom/teaches, student enrolled,
    parent none (403 on the list, 404 on a class).
    Attendance (`routes/attendance.rs`, M3), notifications
    (`routes/notifications.rs`), WebSocket `GET /v1/ws` (`routes/ws.rs`,
    `realtime.rs`) — see "Attendance (M3)" below. Assignments
    (`routes/assignments.rs`, `assignments/`) and uploads
    (`routes/uploads.rs`, `storage/`) — see "Assignments (M4)" below.
    Auth: `POST /v1/auth/{login,refresh,switch-school,logout}`, `GET /v1/me`;
    ES256 access JWT (15 min; claims `sub`, `sid`, `roles`), opaque refresh
    token (30 days, SHA-256 stored, rotated per family; reuse revokes the
    family). Login rate limit in Redis per IP+email (fails open).
    Handlers get `AuthUser` / `SchoolUser` extractors and run queries through
    `db::scoped(pool, user, school)`, which opens a transaction and sets
    `app.user_id` / `app.school_id` (`set_config(..., true)` = SET LOCAL).
  - `worker`: drains `outbox_jobs` (`FOR UPDATE SKIP LOCKED`, LISTEN/NOTIFY on
    channel `outbox_jobs`, exponential backoff, `dead` after max attempts).
    Job handlers are registered in `worker/src/outbox.rs::handle`.
    `push.notify` goes through the `PushSender` trait (`worker/src/push.rs`);
    `PUSH_PROVIDER=log` (default) only logs.
  - `domain`: shared enums/constants mirroring DB CHECK constraints.
- `apps/admin` — Laravel 13 + Filament 5 on FrankenPHP (PHP 8.5). Serves only
  the admin panels; never mobile traffic. `/platform` (users with
  `is_platform_admin`): schools CRUD + first school admin. `/admin/{school}`
  (Filament tenancy, tenant = School by slug; active school_admin members):
  members, deactivate/activate, CSV import (`MemberImporter`); group
  "Akademik": academic years (+ terms, "Jadikan aktif"), subjects, classes
  (+ enrollments, class subjects/pengampu), schedules. Select options and
  server-side checks come from `Filament/School/Support/TenantOptions`
  (tenant-scoped options, `existsInSchool`, `check()` wrapping
  `App\Academic\AcademicRules`). Member
  creation goes through `App\Actions\UpsertMember` (never modifies an
  existing account). `AuditObserver` writes `audit_logs` for authenticated
  changes to schools, memberships and users.
- Data: PostgreSQL 18 (UUIDv7 PKs via `uuidv7()`, `timestamptz`), Redis 8
  (cache, sessions, rate limit, WS pub/sub), S3-compatible storage (RustFS
  locally). Files are uploaded via presigned URLs, never stored on API servers.
- Cross-language background work goes through the **transactional outbox**
  table, never through Laravel queues.

## Conventions
- **Migrations are owned by Laravel** (`apps/admin/database/migrations`). Rust
  never runs migrations. When adding a CHECK-constrained value, update
  `services/domain` and the PHP enum (`app/Enums`) in the same change.
- Passwords: Argon2id PHC strings (PHP `argon2id` driver ⇄ Rust `argon2`).
- DB roles: the owner role (Laravel, worker, migrations) bypasses RLS because
  RLS is enabled but not FORCEd. The API connects as `edutracer_api`
  (`NOBYPASSRLS`, member of the NOLOGIN group `app_api` that holds all grants
  and policies). New tenant tables: add `school_id`, ENABLE RLS, grant to
  `app_api` and add a policy on `app_current_school()` in the same migration.
  `app_api` cannot read `users.password`; login uses the SECURITY DEFINER
  `auth_find_user()`.
- API: versioned under `/v1`; errors are RFC 9457 `application/problem+json`;
  every handler documented with `#[utoipa::path]`; regenerate
  `contracts/openapi.json` with `just gen-api` (a test fails if stale).
- Migrations must be additive/backward compatible (old mobile versions stay in
  the wild).
- SQLx: SQL 0.9 requires `'static`/`AssertSqlSafe` for dynamic SQL; prefer
  bound parameters always.
- Rust: `cargo fmt`, `clippy -D warnings`. PHP: Pint. Dart: `dart format`,
  `flutter analyze`.
- Commits: conventional English messages, **no Co-Authored-By / AI
  attribution trailers**.

## Build, run, test
```bash
cp .env.example .env      # agents: never create/read .env; ask the user
just up | up-full | down | logs [svc]
just dev-api | dev-worker | dev-admin | dev-mobile
just test                 # rust + admin (Pest, needs `just up`) + flutter
just lint | fmt | gen-api
```
- Rust DB-backed tests run only when `TEST_DATABASE_URL`,
  `TEST_API_DATABASE_URL` and `TEST_REDIS_URL` are set (otherwise they print
  "skipped"). `just test-rust` migrates `edutracer_rust_test` first
  (`just migrate-rust-test`) and sets them. Tests generate their JWT keys
  at runtime (`api::auth::jwt::generate_pem_pair`); never commit `.pem` files.
- `just db-roles` creates `app_api` / `edutracer_api` on an existing volume;
  `just gen-jwt-keys` prints a fresh ES256 pair for `.env`.
- Admin tests use Postgres database `edutracer_test` (created by
  `infra/postgres/init`), forced in `phpunit.xml`.
- Local PHP may be old: run PHP/composer/artisan only inside the admin
  container.
- Ports: Postgres 55432, Redis 56379, API 8100, admin 8101, S3 9100/9101,
  Mailpit 8125/1125 (offset to avoid other local stacks).

### Academic structure (M2)
- Tables `academic_years`, `terms`, `classes`, `class_enrollments`,
  `subjects`, `class_subjects`, `schedules`; references between them use
  **composite FKs that include `school_id`** (`UNIQUE (id, school_id)` on the
  parent), so a row cannot point at another school's row. `app_api` has
  SELECT only.
- One active year per school (partial unique index; `AcademicYear::activate`
  switches in one transaction). Terms must lie inside their year (trigger).
  A student is in one class per year (`UNIQUE (academic_year_id, student_id)`).
- Slots: ISO weekday 1–7, wall-clock `time` in `schools.timezone`, half-open
  `[starts_at, ends_at)`. Overlap per class and per teacher, within one
  academic year, is checked by `AcademicRules` in the panel (not in the DB).
- Child models fill `school_id` from their parent on save. Schedule reads are
  cached in Redis since M7 (see Hardening).

### Attendance (M3)
- Tables `attendance_sessions` (per class subject and date, `method`
  manual/qr, `status` open/closed, `late_after`, server-only `qr_secret`),
  `attendance_records` (one per session and student; `status`
  present/late/sick/excused/absent, `source` manual/qr/system),
  `user_notifications` (per school and user), `device_tokens` (user-owned,
  written via SECURITY DEFINER `register_device_token`). First tables where
  `app_api` may write: RLS policies use `USING` + `WITH CHECK` on
  `app_current_school()`; no DELETE grant on attendance.
- API: `POST /v1/attendance/sessions` (idempotent per slot and day),
  `GET /v1/attendance/sessions`, `GET .../{id}` (session + roster),
  `PUT .../{id}/records`, `POST .../{id}/close?mark_absent=`, `GET .../{id}/qr`,
  `POST /v1/attendance/scan`, `GET /v1/attendance/me/{records,recap}`,
  `GET /v1/classes/{id}/attendance-recap`; notifications `GET /v1/notifications`,
  `POST /v1/notifications/{id}/read`, `/read-all`; devices `POST /v1/devices`,
  `/v1/devices/unregister`. Open = school admin or the subject teacher;
  manage = those + the opener; view = managers + homeroom teacher; scan =
  enrolled active student.
- QR token = base64url(session id ‖ 30 s window ‖ truncated HMAC-SHA256 with
  the session secret); current + previous window accepted; bad token is
  always `400 invalid-qr`. Late after `late_after` (slot start +
  `ATTENDANCE_LATE_MINUTES`, default 15).
- Every status change writes `user_notifications` + one `outbox_jobs`
  (`push.notify`) row in the same transaction, then publishes to Redis
  `edutracer:user:{user_id}` after commit (best effort). Each API instance
  runs one `PSUBSCRIBE` hub and forwards frames to that user's sockets whose
  school matches. `/v1/ws` accepts only the `Authorization: Bearer` header.
  Recipients are the student and active guardians (`attendance::notify::recipients`).
- Admin panel (school): read-only "Sesi Presensi" + "Rekap Presensi" page
  (`App\Attendance\AttendanceRecap`). Attendance writes from the panel are
  deferred (they would need cross-language realtime publishing).
- Real FCM needs: a Firebase project, `FCM_PROJECT_ID` and a service account
  (`GOOGLE_APPLICATION_CREDENTIALS`, from a secret store) for an FCM HTTP v1
  `PushSender` in the worker (`PUSH_PROVIDER=fcm` currently fails fast), plus
  `firebase_messaging` + `google-services.json` / `GoogleService-Info.plist`
  and APNs key in the app, replacing `NoopPushTokenSource`.
- Mobile: all screens (M1–M5) use `ResponsiveBody`
  (`lib/core/ui/responsive.dart`) and are tested on small phone, notched
  phone (portrait and landscape), tablet and 2.0 text scale with
  `test/support/layout.dart` (`expectAboveHomeIndicator`, `withKeyboard`);
  use the same for new screens. Bottom actions go outside the scroll view
  inside `SafeArea`; forms scroll with the keyboard open.

### Assignments (M4)
- Tables `assignments` (per class subject, `due_at`, `max_score` 1–1000,
  `allow_late`), `submissions` (one per assignment and student; `status`
  submitted/graded, whole-number `score`, CHECK ties graded to score +
  `graded_at`), `attachments` (`purpose` assignment/submission, unique
  server-generated `object_key`, at most one parent matching its purpose).
  Composite FKs include `school_id`; RLS `USING` + `WITH CHECK`; no DELETE
  grant on submissions.
- Storage: `api::storage::ObjectStore` (`S3Presigner` = hand-written SigV4
  query presigning, path-style; `DisabledStore` when `S3_ENDPOINT` is unset →
  `503 storage-not-configured`). Env: `S3_ENDPOINT` (the endpoint *clients*
  reach; the API never calls S3), `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY`,
  `S3_SECRET_KEY`, `UPLOAD_MAX_BYTES` (20 MiB), `UPLOAD_URL_TTL_SECS` (900).
  Local bucket: `just s3-bucket`.
- Flow: `POST /v1/uploads` (purpose, filename, content type from an
  allowlist, size) → attachment row + presigned PUT signing
  `content-length`/`content-type`/`host` (S3 rejects other sizes/types) →
  client PUTs bytes without the bearer token → attachment ids passed to
  create/update/submit (replace semantics, max 10, `400 invalid-attachment`
  for foreign/attached/wrong-purpose ids). `GET /v1/attachments/{id}/download`
  → presigned GET with `Content-Disposition` (404 when not visible).
- API: `GET /v1/me/class-subjects`, `GET|POST /v1/assignments`,
  `GET|PUT|DELETE /v1/assignments/{id}`, `PUT /v1/assignments/{id}/submission`,
  `GET /v1/assignments/{id}/submissions`, `GET /v1/submissions/{id}`,
  `PUT /v1/submissions/{id}/grade`. Manage = school admin or the subject
  teacher; submit = enrolled active student (resubmit until graded; late
  flagged or `409 past-due` without `allow_late`); delete only without
  submissions. Creating notifies enrolled students (`assignment.created`),
  grading notifies the student (`assignment.graded`) — same outbox + realtime
  path as M3. Parents read a linked child's assignments (M6).
- Admin panel (school): read-only "Tugas" with submissions relation manager;
  file names and sizes only (no S3 client in PHP; `object_key` hidden).
- Orphaned S3 objects (deleted rows, never-attached uploads) are removed by
  the worker's maintenance loop (M7).

### Grades and report cards (M5)
- Tables `grade_items` (per class subject and term; `kind`
  assignment/quiz/midterm/final, `weight` 1–100, `max_score` 1–1000,
  optional unique `assignment_id` with `ON DELETE SET NULL (assignment_id)`),
  `grades` (one per item and student, whole-number score), `report_cards`
  (one per student and term; `status` draft/published tied to
  `published_at` by CHECK; `data` jsonb snapshot; `version`, `pdf_key`,
  `render_error`, `notified_at`). `app_api` can write grade tables but only
  SELECT report cards.
- Formula in `domain::grading` (shared by API and worker): subject average =
  Σ(weight·score/max)/Σweight·100 over scored items, 2 decimals; overall =
  mean of subject averages. Snapshot type `domain::report_card::Snapshot`.
- API `routes/grades.rs`: manage = school admin or subject teacher; read =
  managers + homeroom teacher; `400 term-mismatch` / `inactive-academic-year`
  / `score-out-of-range` / `not-enrolled`, `409 assignment-already-linked` /
  `not-linked` / `score-above-max`. Changed scores notify (`grade.recorded`).
  `grades_of(tx, student, term)` is reusable for parents (M6).
  `routes/report_cards.rs`: students read their published cards
  (`readable_students`, includes guardians); download → presigned
  GET (`409 pdf-not-ready`).
- Laravel `App\ReportCards\ReportCardService` writes `report_card.render`
  outbox jobs (`{report_card_id, refresh}`) when creating drafts, publishing,
  reverting or re-rendering. `App\Storage\S3Presigner` is a PHP SigV4 GET
  presigner sharing a test vector with `objstore`.
- Worker `report_card.rs`: loads the card (owner role, uses the card's own
  `school_id`), recomputes the snapshot for drafts/refresh, renders with the
  minimal `pdf.rs` writer (Helvetica, WinAnsi), uploads to
  `{school}/report_card/{card}/v{n}.pdf` through `storage::S3Writer`
  (`S3_INTERNAL_ENDPOINT` or `S3_ENDPOINT`), then bumps `version` with an
  optimistic check. Published cards notify the student once
  (`report_card.published`, guarded by `notified_at`). Replaced/deleted PDFs
  are queued by a trigger and deleted by the worker (M7).
- `services/objstore`: shared SigV4 presigner (API re-exports it as
  `api::storage`).
- Mobile `lib/features/grades`: Nilai (teacher), Nilai saya, Rapot; wide
  layouts use `AdaptiveGrid` (two columns from 700 px).

### Parents, leave requests and announcements (M6)
- Tables `guardian_invites` (only `code_hash` = sha256 of the normalized
  code; `App\Guardians\InviteCodes` ⇄ `api::guardians::hash_code`),
  `guardianships` (unique parent+student, `active`/`revoked`),
  `leave_requests` (`kind` sick/excused/other, `status`
  pending/approved/rejected/cancelled, CHECK ties reviewed statuses to
  `reviewed_at`), `announcements` (audience all/parents/students/teachers,
  `published_at`); `attachments` gained purpose `leave_request` +
  `leave_request_id`. `app_api` may only mark invites used and only reads
  announcements.
- Child access: `guardians::effective_student(tx, me, student_id)` is the
  single gate for every student read endpoint (`404` for anything but an
  active guardianship of an active student while holding `parent`).
  Recipients of student notifications = `student_and_guardians`.
- `routes/leave_requests.rs`: visible to the student, active guardians, the
  homeroom teacher of the student's class in the active year and school
  admins (one SQL predicate, `load_visible`); review = admin or that homeroom
  teacher; approval turns `absent` records in the range into sick/excused
  (source `system`, note "Surat izin disetujui"); `409 not-pending`,
  `403 not-requester`. Attachment downloads of leave files follow visibility.
- `routes/announcements.rs`: published only, audience by the caller's roles
  (admins see all), cursor = id with `(published_at, id)` ordering.
  Laravel `AnnouncementPublisher` writes notifications + one `push.notify`.
- Mobile: `lib/features/{guardians,leave,announcements}`; student pages take
  `studentId` (route query `?anak=`), parent home = `ParentHome` chips.

### Hardening (M7)
- `storage_deletions` (owner-only queue): `SECURITY DEFINER` triggers queue
  `attachments.object_key` on delete and a report card's old `pdf_key` on
  change/delete. Object keys only ever come from these rows.
- Worker `maintenance.rs` runs every `WORKER_MAINTENANCE_SECS` (300) under
  `pg_try_advisory_lock(hashtext('edutracer.maintenance'))`: drain deletions
  (S3 `DELETE`, 404 = done, failures retried with backoff), expire uploads
  never attached after `UNATTACHED_UPLOAD_HOURS` (24), purge done/dead outbox
  jobs (14/60 days), old refresh tokens (30), read notifications (180), then
  `reminders::send_due` (`REMINDER_LEAD_HOURS` 24, `MAINTENANCE_BATCH` 500).
- Reminders: `assignments.reminded_at` marks the one reminder per due date;
  students without a submission + active guardians get `assignment.due_soon`.
  The API clears `reminded_at` when `due_at` changes.
- Schedule cache (`api/src/cache.rs`): `cache_versions.schedule` is bumped by
  row triggers on academic_years, terms, classes, class_enrollments,
  subjects, class_subjects and schedules (also Laravel writes); keys
  `edutracer:schedule:{school}:{version}:{class:id|teacher:user:year|student:id:year}`,
  TTL 10 min, cached only after the visibility check, Redis errors/timeouts
  (250 ms) fall back to the database. Teacher renames may lag up to the TTL.
- API hardening: `/metrics` (Prometheus text, `METRICS_TOKEN` bearer, 404
  without it; labels = route templates, unknown paths `unmatched`);
  `nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer` on every
  response and `Cache-Control: no-store` on `/v1`; JSON bodies over 64 KiB →
  `413 payload-too-large`; write limiter per user and group
  (`WRITE_LIMIT_UPLOADS` 60, `WRITE_LIMIT_LEAVE_REQUESTS` 20,
  `WRITE_LIMIT_COURSEWORK` 300 per `WRITE_LIMIT_WINDOW_SECS` 600) → `429`
  with `Retry-After`, fails open.
- Admin: global `SecurityHeaders` middleware (nosniff, SAMEORIGIN,
  strict-origin-when-cross-origin, Permissions-Policy, HSTS over HTTPS). No
  CSP yet (Filament/Livewire inline scripts).
- Load test: `php artisan edutracer:seed-load` (refuses production) +
  `loadtest/pagi.js` via `just seed-load` / `just load-test` (Docker k6).

## Risky / sensitive areas
- **Tenancy**: every school-owned table has `school_id`. From M1 the API sets
  `SET LOCAL app.school_id` per transaction and Postgres Row-Level Security
  enforces isolation; the API must connect as a non-owner role so RLS applies.
  Any query that can cross schools is a security bug. Role checks re-read
  memberships from the DB (JWT `roles` is a hint), so deactivation applies
  immediately. `tests/isolation.rs` and `tests/Feature/RowLevelSecurityTest.php`
  guard this.
- Auth: refresh-token reuse detection, the login limiter and `PROXY_HOPS`
  (how many trusted proxies precede the API for X-Forwarded-For).
- Object storage: object keys are server-generated (`{school}/{purpose}/{id}`,
  never user input); `S3_SECRET_KEY` must never be serialized or logged
  (`S3Config` has a redacting `Debug`); presigned upload URLs must not get the
  API bearer token attached (mobile uses a separate Dio).
- Attendance writes by `app_api`: keep `WITH CHECK` school policies on every
  writable table; the QR secret must never be serialized (hidden in the
  model, not selected by API reads).
- Shared `users` table between Laravel and Rust — keep hashing and column
  semantics in sync.
- `outbox_jobs` trigger/function (`outbox_jobs_notify`) — the worker relies on
  it; changing status values requires updating the CHECK constraint, worker
  SQL and `domain::OutboxStatus`.
- Secrets live only in `.env` / platform secret stores. `.env*` (except
  `.env.example`) is git-ignored.

## How agents should work here
- Discovery-first: read the design doc and relevant code before changing it.
- Keep changes within the current milestone; state what is out of scope.
- Smallest viable change; verify end-to-end (`just up-full`, curl, tests).
- Do not edit generated files by hand (`contracts/openapi.json`,
  `services/Cargo.lock` beyond cargo, Flutter platform folders unless needed).
