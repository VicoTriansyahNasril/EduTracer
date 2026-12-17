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

Current milestone: **M0 Fondasi done** (scaffold, compose, health, CI). Next: M1
(tenancy, auth, RLS, school panel, user import).

## Architecture
- `apps/mobile` — Flutter 3.47, flutter_bloc + go_router + dio. Feature-first:
  `lib/features/<feature>/{data,presentation}`; `lib/core` for config/network.
  Talks **only** to `services/api`.
- `services/` — Cargo workspace (Rust 1.100, edition 2024):
  - `api`: Axum 0.8, SQLx 0.9 (Postgres), redis, utoipa, tower-http.
    `lib.rs::app()` builds the router (used by `main` and tests).
    `/health` (liveness), `/ready` (DB + Redis), `/v1/*`, `/openapi.json`.
  - `worker`: drains `outbox_jobs` (`FOR UPDATE SKIP LOCKED`, LISTEN/NOTIFY on
    channel `outbox_jobs`, exponential backoff, `dead` after max attempts).
    Job handlers are registered in `worker/src/outbox.rs::handle`.
  - `domain`: shared enums/constants mirroring DB CHECK constraints.
- `apps/admin` — Laravel 13 + Filament 5 on FrankenPHP (PHP 8.5). Serves only
  the admin panels (`/admin`). Never serves mobile traffic.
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
- Rust DB-backed tests run only when `TEST_DATABASE_URL` / `TEST_REDIS_URL`
  are set (otherwise they print "skipped").
- Admin tests use Postgres database `edutracer_test` (created by
  `infra/postgres/init`), forced in `phpunit.xml`.
- Local PHP may be old: run PHP/composer/artisan only inside the admin
  container.
- Ports: Postgres 55432, Redis 56379, API 8100, admin 8101, S3 9100/9101,
  Mailpit 8125/1125 (offset to avoid other local stacks).

## Risky / sensitive areas
- **Tenancy**: every school-owned table has `school_id`. From M1 the API sets
  `SET LOCAL app.school_id` per transaction and Postgres Row-Level Security
  enforces isolation; the API must connect as a non-owner role so RLS applies.
  Any query that can cross schools is a security bug.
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
