# M7 Pengerasan — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the platform ready for real load and real operations: orphaned S3 objects are cleaned up, old operational rows are purged, students and parents get a reminder before an assignment is due, the weekly schedule is served from a Redis cache that Laravel changes invalidate, the API exposes metrics and security headers and limits request bodies and write bursts, the admin panel sends security headers, and a k6 load test describes the morning attendance peak.

**Architecture:** One Laravel migration adds `storage_deletions` (queue of object keys to delete, filled by `SECURITY DEFINER` triggers when attachments are deleted or a report card's PDF key changes), `assignments.reminded_at`, and `cache_versions` (per school counter bumped by triggers on the academic tables). The worker gains `S3Writer::delete` and a **maintenance loop** (one instance at a time through a Postgres advisory lock) that drains `storage_deletions`, expires never-attached uploads, purges old outbox jobs/refresh tokens/read notifications and sends due-date reminders. The API caches `GET /v1/schedule` and `GET /v1/classes/{id}/schedule` in Redis under the school's cache version, adds `/metrics` (Prometheus text, bearer token), security headers, a JSON body limit and a per-user write limiter. Laravel adds a security-headers middleware. `loadtest/` holds k6 scenarios and an artisan seeder.

**Tech Stack:** unchanged — PostgreSQL 18, Rust (Axum 0.8, SQLx 0.9, tower-http), Laravel 13 + Filament 5 (Pest), Flutter 3.47. k6 (Docker image `grafana/k6`) for load tests.

**Spec:** `docs/superpowers/specs/2026-12-17-edutracer-design.md` (§5.4, §5.6, §7 performance/security/resilience/observability, §8 M7)

---

## Global Constraints

- Migrations owned by Laravel, additive. `storage_deletions` is owner-only (RLS enabled, no `app_api` grant); `cache_versions` is readable by `app_api` for its own school only; triggers that write them are `SECURITY DEFINER` with `SET search_path = public`.
- Object keys are only ever taken from database rows (never from payloads or requests). Deleting a missing object counts as success (S3 `DELETE` is idempotent, `404` = done).
- Maintenance runs in at most one worker at a time (`pg_try_advisory_lock`), every `WORKER_MAINTENANCE_SECS` (default 300); each step is bounded (batch size) and logged with counts. Retention defaults (env-overridable): never-attached uploads 24 h, `done` outbox jobs 14 days, `dead` 60 days, expired/revoked refresh tokens 30 days after expiry/revocation, read notifications 180 days.
- Reminders: one per assignment (`assignments.reminded_at`), sent when `due_at` is within `REMINDER_LEAD_HOURS` (default 24) and in the future, to enrolled active students without a submission and their active guardians (`assignment.due_soon`), plus one `push.notify` job — same transaction as `reminded_at`.
- Schedule cache: key `edutracer:schedule:{school}:{version}:{variant}`; TTL 10 minutes; Redis failures fall back to the database (never fail the request). Cache only data that is the same for everyone allowed to read it (class schedule) or keyed by user (personal schedule).
- `/metrics` is disabled unless `METRICS_TOKEN` is set; it needs `Authorization: Bearer <METRICS_TOKEN>` (constant-time compare) and never exposes user ids, emails or paths with ids (route templates only).
- Security headers on every API response: `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Cache-Control: no-store` on `/v1/*`; JSON bodies limited to 64 KiB (`413`).
- Write limiter: per user and route group in Redis (uploads 60/10 min, leave requests 20/10 min, assignment/grade writes 300/10 min), `429 too-many-requests` with `Retry-After`, fails open like the login limiter.
- No real external services, no paid APIs. k6 runs from the official Docker image only on request (`just load-test`); never against production.
- Commits: conventional English, **no Co-Authored-By/AI trailers**; commit per task, push once at the end; never force-push. Scan staged diffs for key material before every commit.

## Out of scope (after M7)

Real FCM sender and Firebase app config; production S3 and bucket lifecycle policies; OpenTelemetry export (logs stay JSON with request ids); WAF/CDN; notification deep links in the app; parent self-service unlink and invite delivery by email/SMS; virus scanning of uploads; HEAD verification of uploads; distributed tracing of the worker; dashboards/alerts (metrics are exposed, not scraped); load tests against a production-sized dataset (the seeder makes a representative school).

## Decisions

1. **Deletion queue filled by triggers.** Every path that removes a file row (API `set_attachments`, assignment/leave cascades, panel deletes, report card re-render) is covered by an `AFTER DELETE` trigger on `attachments` and an `AFTER UPDATE OF pdf_key / AFTER DELETE` trigger on `report_cards` that insert the old key into `storage_deletions`. No producer code has to remember it.
2. **Never-attached uploads expire** after 24 h: the worker deletes the row (the trigger queues the object). Attached files are never touched by the sweep.
3. **Maintenance in the worker, not cron.** The worker already runs everywhere it needs to; an advisory lock (`hashtext('edutracer.maintenance')`) keeps it single-instance. Each step is its own function with an integration test.
4. **Reminders stored on the assignment** (`reminded_at`): changing `due_at` to a later time in the panel/API resets it (API update sets `reminded_at = NULL` when `due_at` changes) so a moved deadline is reminded again.
5. **Cache versions in Postgres, cache in Redis.** Triggers on `schedules`, `class_subjects`, `classes`, `class_enrollments`, `subjects`, `academic_years` and `terms` bump `cache_versions.schedule` for the school (statement-level, one bump per statement). The API reads the version in its request transaction (one indexed row) and uses it in the key, so Laravel writes invalidate without a Redis client in PHP. Teacher name changes may lag up to the TTL.
6. **Metrics hand-written** (`api::metrics`): counters by method, route template and status class, a latency histogram (fixed buckets), in-flight gauge, DB pool size/idle, outbox depth by status (queried on scrape). No new crates.
7. **Admin headers** via a Laravel middleware on the web group: `X-Content-Type-Options`, `X-Frame-Options: SAMEORIGIN`, `Referrer-Policy: strict-origin-when-cross-origin`, `Permissions-Policy` (camera/microphone/geolocation off), HSTS when the request is secure. No CSP yet (Filament/Livewire inline scripts; noted as a leftover).
8. **k6 scenario "pagi"**: 30 teachers open sessions and save records while 300 students read their schedule/attendance and 300 parents read a child's data, ramping over 2 minutes; thresholds p95 < 300 ms for reads, < 500 ms for writes, error rate < 1 %. `php artisan edutracer:seed-load` creates the dataset (one school, 30 classes × 10 students, parents linked, slots for today) with a password given on the command line (never stored in the repo).

## Review Focus

1. A trigger or sweep deletes an object that is still referenced (attached file, current PDF) → Tasks 1–2 tests.
2. Maintenance runs twice concurrently or deletes another school's rows unexpectedly → Task 2 tests (advisory lock, bounded batches).
3. Reminders sent twice, to students who submitted, to revoked guardians or for past/other-school assignments → Task 3 tests.
4. Cached schedule served after a change in the panel, or one user's personal schedule served to another → Task 4 tests.
5. `/metrics` reachable without the token or leaking ids; body limit and write limiter bypassable → Task 5 tests.

---

### Task 1: Schema for deletion queue, reminders and cache versions

**Files:**
- Create: `apps/admin/database/migrations/2026_12_17_000016_create_maintenance_tables.php`
- Test: `apps/admin/tests/Feature/MaintenanceSchemaTest.php`

- [x] **Step 1: Failing Pest tests**: deleting an attachment (as owner and as `app_api` through RLS) queues its key; report card `pdf_key` change queues the old key, delete queues the current key; `app_api` cannot read `storage_deletions`/`cache_versions`; inserting/updating/deleting schedules, class subjects, classes, enrollments, subjects, years and terms bumps only that school's version; `assignments.reminded_at` exists.
- [x] **Step 2: Implement.** **Step 3: Pest + Pint → PASS.**
- [x] **Step 4: Commit** `feat(db): queue deleted objects and version cached academic data`.

### Task 2: Worker — S3 delete and maintenance sweeps

**Files:** `services/worker/src/storage.rs` (`delete`), `services/worker/src/maintenance.rs`, `services/worker/src/main.rs` (loop + env), `services/worker/tests/maintenance.rs`.

- [x] **Step 1: Failing tests**: queue drained with `MemoryWriter` (missing object = success, transient failure keeps the row with `attempts`/`last_error`), unattached upload older than the limit removed and its object deleted while attached/new uploads stay, retention purges only old rows, advisory lock lets one runner win.
- [x] **Step 2: Implement.** **Step 3: cargo test (DB) + clippy.** **Step 4: Commit** `feat(worker): clean up orphaned objects and purge old rows`.

### Task 3: Worker — due-date reminders

**Files:** `services/worker/src/reminders.rs`, `services/api/src/routes/assignments.rs` (reset `reminded_at`), `services/api/src/realtime.rs` (kind), tests.

- [x] **Step 1: Failing tests**: due within lead → students without submission + active guardians notified once with one push job; submitted students, revoked guardians, past or far assignments skipped; rerun sends nothing; moving `due_at` via API resets and reminds again.
- [x] **Step 2–4:** implement → run → commit `feat(worker): remind students and parents before assignments are due`.

### Task 4: API — cached schedules

**Files:** `services/api/src/cache.rs`, `routes/academic.rs`; tests `tests/schedule_cache.rs`.

- [x] **Step 1: Failing tests**: second read served from Redis (DB row changed behind the cache's back without a version bump is not visible), a bump (insert slot as owner) shows the change, personal schedules are keyed per user/student, Redis down → still 200.
- [x] **Step 2–4:** implement → run → commit `perf(api): cache weekly schedules in Redis`.

### Task 5: API — metrics, security headers, body limit, write limiter

**Files:** `services/api/src/metrics.rs`, `lib.rs`, `rate_limit.rs`, `config.rs`, route groups; tests `tests/hardening.rs`.

- [x] **Step 1: Failing tests**: headers present on `/health`, `/v1/*` (and `no-store`), 64 KiB+1 JSON → `413`, 61st upload ticket in the window → `429` with `Retry-After`, `/metrics` 404 without config, 401 with a wrong token, 200 with counters using route templates and no ids.
- [x] **Step 2–4:** implement → run → commit `feat(api): metrics, security headers and write limits`.

### Task 6: Admin — security headers

**Files:** `apps/admin/app/Http/Middleware/SecurityHeaders.php`, `bootstrap/app.php`; test `tests/Feature/SecurityHeadersTest.php`.

- [x] Failing test (login page and a panel page carry the headers; HSTS only over HTTPS) → implement → Pest + Pint → commit `feat(admin): send security headers`.

### Task 7: Load test

**Files:** `apps/admin/app/Console/Commands/SeedLoadTest.php` (+ Pest test), `loadtest/pagi.js`, `loadtest/README` section in the main README, `justfile` (`load-test`).

- [x] Seeder test (counts, idempotent per slug, refuses to run in production) → k6 script → run once against a throwaway database → record results in Implementation notes → commit `test(load): k6 morning attendance scenario`.

### Task 8: Docs, security review, E2E, push

- [x] Security review notes (endpoints without auth, RLS coverage, secrets handling, rate limits, headers, dependency audits) in Implementation notes; README/CLAUDE.md status M7 done; full test runs; E2E on a throwaway database (cleanup, reminders, cache invalidation, metrics); secret scan; commit `docs: document hardening for M7`; push once; CI.

---

## Implementation notes

- Task 1: `storage_deletions.run_after` uses microsecond precision (`timestampTz(…, 6)`); with Laravel's default precision 0 a fresh row's default was rounded up to the next second and hidden from `run_after <= now()` for up to half a second (found by the worker test).
- Task 2: maintenance tests run steps against the whole test database, so they assert only on their own rows and the lock test uses batch 0 (no rows touched).
- Task 3: reminders are one test (not two) because a concurrent `send_due` in the same binary could skip-lock the other test's rows. Students without a submission and their active guardians (active parent membership) get `assignment.due_soon` with `assignment_id`, `due_at`, `student_id`; an assignment everyone submitted is marked without notifications. The API clears `reminded_at` only when `due_at` actually changes.
- Task 4: the cached value is the slot list after the visibility check; keys `class:{id}`, `teacher:{user}:{year}`, `student:{student}:{year}` (a parent's request for a child shares the child's key). Redis calls time out after 250 ms and fall back to the database.
- Task 5: the limiter is a `route_layer` on `/v1` that reads the matched route template and the bearer token's subject (invalid/missing tokens pass through to the handler's 401). Groups: `POST /v1/uploads`, `POST /v1/leave-requests`, non-GET `/v1/assignments*`, `/v1/submissions*`, `/v1/grade-items*`; limits via `WRITE_LIMIT_UPLOADS`, `WRITE_LIMIT_LEAVE_REQUESTS`, `WRITE_LIMIT_COURSEWORK`, `WRITE_LIMIT_WINDOW_SECS`. `Cache-Control: no-store` is set by an outer middleware on every `/v1` path (also unknown ones). `/metrics` also reports the DB pool (`open`/`idle`). New problem type `payload-too-large` (413).
- Task 6: the admin middleware is global (`$middleware->append`), so Filament panels, Livewire updates and `/up` all carry the headers. HSTS depends on `Request::isSecure()`; behind a TLS-terminating proxy, trusted proxies must be configured in deployment.
- Task 7: run once (2026-12-17) against a throwaway database (`edutracer_load`, seeded with a generated password) and the **debug** build of the API (release builds are not run on this machine), Redis db 13, k6 from `grafana/k6`: 630 VUs at peak, 38,523 requests in 2 min 27 s (262 req/s), 0 failed requests, 100 % checks, p95 reads 5.2 ms, p95 writes 13.1 ms, max 421 ms (logins in `setup`). A shorter rerun after renaming checks gave p95 5.7 ms / 12.0 ms. `/metrics` showed route templates only (17,751 `GET /v1/schedule`, 526 `PUT /v1/attendance/sessions/{id}/records`). Afterwards the API was stopped, its Redis keys deleted, the database dropped and the temporary files removed.
- Security review (2026-12-17):
  - Endpoints without a user token: `/health`, `/ready`, `/openapi.json`, `/v1`, `/v1/auth/login`, `/v1/auth/refresh` (refresh token in the body), `/metrics` (own bearer token, compared in constant time over SHA-256 digests, 404 when unset). Every other `/v1` route uses `AuthUser`/`SchoolUser`; `/v1/ws` authenticates before upgrading.
  - RLS: every tenant table has RLS enabled; `app_api` has no access to `audit_logs`, `outbox_jobs`, `storage_deletions` (owner-only) and reads `users` only through column grants. `refresh_tokens` has no RLS by design (looked up by token hash before a school is chosen; the API role has no `school_id` context there). Laravel framework tables (`cache`, `jobs`, `sessions`, …) have no RLS and no `app_api` grant.
  - Secrets: none in the repo; tests generate JWT keys at runtime and use `change-me` placeholders; E2E and load runs generated passwords/keys in `/tmp` and removed them. Object keys come only from database rows. Email addresses are hashed in rate-limit keys.
  - Rate limits: failed logins and invite codes (since M1/M6), write limiter (this milestone), body limit 64 KiB, request timeout 15 s.
  - Headers: API and admin as above; admin has no CSP yet (Filament/Livewire inline scripts) — leftover.
  - Dependency audits: `composer audit` no advisories; `cargo audit` no vulnerabilities, one allowed warning (RUSTSEC-2026-0543, `chrono` unmaintained, no fixed version). Both run in CI.
- Full runs before push: Pest 290 passed (789 assertions), Pint PASS (202 files); `cargo fmt --check` ok, clippy `-D warnings` clean, `cargo test --workspace` 222 passed, 0 failed, no skipped tests; Flutter analyze clean, `dart format` unchanged, `flutter test` 348 passed.
- E2E (throwaway database `edutracer_e2e_m7` seeded with `edutracer:seed-load --classes=1 --students=1`, throwaway RustFS on tmpfs with generated credentials, API and worker run natively from debug builds, maintenance every 3 s, Redis db 12): security headers and `no-store` on `/v1`; 70 KB JSON → 413 `payload-too-large`; the student's schedule was cached in Redis (`student:{id}:{year}` key), an edit of the slot room through Eloquent in tinker bumped the school's cache version (7 → 8) and the student and the parent (via `student_id`) saw the new room at once; an assignment due in 5 h produced `assignment.due_soon` for the student and the parent ("Tenggat tugas Matematika / Latihan E2E · Tenggat Jumat, 18 Desember 2026 01.24"), the next run sent nothing, moving the due date reminded both again, all push jobs done with the log sender; two uploads were stored in RustFS, the one backdated 25 h was expired and its object deleted (HEAD 404) while the fresh one stayed, attaching it to an assignment and deleting the assignment deleted its object too, deletion queue empty; `/metrics` 401 without/with a wrong token, 200 with route templates and no ids. No ERROR lines in API or worker logs. Afterwards processes stopped, RustFS container removed (tmpfs, no volume), Redis db 12 keys deleted, database dropped, temporary files removed.
- Leftovers: admin CSP; trusted proxies for HSTS behind TLS termination; `.env.example` not updated by the agent (the new optional variables are listed in README and CLAUDE.md); notification deep links in the app; real FCM sender; production S3 lifecycle; dashboards/alerts for `/metrics`; the "maintenance done" log line is INFO on every run.

