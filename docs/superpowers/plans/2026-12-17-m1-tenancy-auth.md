# M1 Tenancy & Akun — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Multi-school tenancy enforced by PostgreSQL RLS, mobile authentication (login/refresh/logout/switch-school/me) in the Rust API, platform + school admin panels with member import in Filament, and the Flutter login/session flow.

**Architecture:** Laravel migrations create a fixed NOLOGIN group role `app_api` that owns no tables; every grant and RLS policy targets it. The Rust API connects as a login role that is a member of `app_api` and runs every tenant query inside a transaction that sets `app.user_id` / `app.school_id` with `set_config(..., true)`. Lookups that must happen before the user is known (login by email) go through a `SECURITY DEFINER` function. Laravel connects as the table owner (RLS not forced, so it bypasses), and scopes the school panel with Filament tenancy.

**Tech Stack:** PostgreSQL 18, Rust (Axum 0.8, SQLx 0.9, jsonwebtoken 12 + `aws_lc_rs`, argon2 0.5/0.6, redis 1.8), Laravel 13 + Filament 5 (Pest), Flutter 3.47.8 (flutter_bloc, go_router, dio, flutter_secure_storage).

**Spec:** `docs/superpowers/specs/2026-12-17-edutracer-design.md` (§5.2, §5.3, §6.2 admin, §8 M1)

## Global Constraints

- Migrations are owned by Laravel; Rust never migrates. New tables get no grant to `app_api` unless a task says so.
- RLS: `ENABLE ROW LEVEL SECURITY` on `schools`, `school_memberships`, `outbox_jobs`, `audit_logs`; not `FORCE` (the owner must bypass). Helper functions `app_current_user()` / `app_current_school()` return `NULL` when unset or empty.
- Passwords: Argon2id PHC strings. Emails are compared on `lower(trim(email))`.
- Access JWT: ES256, 15 minutes, `iss = "edutracer-api"`, `aud = "edutracer-mobile"`, claims `sub` (user uuid), `sid` (school uuid or absent), `roles` (array of role strings in `sid`), `iat`, `exp`. (Decision: `roles` array instead of single `role`, because the schema allows several roles per school, e.g. teacher + parent.)
- Refresh token: 32 random bytes, base64url without padding, stored as SHA-256; 30-day expiry; rotated on every use; reusing a rotated token revokes its whole `family_id`.
- Login rate limit: 5 failed attempts per `(client ip, email)` per 15 minutes → `429` with `Retry-After`; success clears the counter.
- Errors: RFC 9457 `application/problem+json`. Credential errors never reveal whether the email exists.
- API login role name `edutracer_api`; password from `API_DB_PASSWORD`. Worker keeps the owner connection (it must cross schools).
- Ports and compose project name unchanged (CLAUDE.md). Flutter stays 3.47.8.
- Commits: conventional English, no Co-Authored-By/AI trailers; push after each stage; never force-push.
- UI copy in Indonesian.

## Review Focus

1. Email typed with spaces/uppercase (`" Guru@Sekolah.id "`) must log in to `guru@sekolah.id` → Task 4 test `login_normalizes_email`.
2. Two refreshes fired at once with the same token (app resumed, two requests 401) → the app must issue only one refresh → Task 10 test `concurrent 401s trigger a single refresh`.
3. User whose only membership is suspended (or whose school is inactive) → login returns `403` `no-active-membership`, not a token → Task 4 test `login_rejects_user_without_active_membership`.
4. User deactivated after logging in → next refresh fails `401` and the family is revoked → Task 4 test `refresh_rejects_deactivated_user`.
5. CSV import row whose email already belongs to a user in another school → only a membership is added; name/password of the existing account are not changed → Task 9 test `import attaches existing users without overwriting them`.

---

### Task 1: Database roles, RLS and audit log table

**Files:**
- Create: `apps/admin/database/migrations/2026_12_17_000005_create_app_api_role_and_rls.php`
- Create: `apps/admin/database/migrations/2026_12_17_000006_create_audit_logs_table.php`
- Create: `infra/postgres/init/02-api-role.sh`
- Modify: `infra/postgres/init/01-databases.sql` (add `CREATE DATABASE edutracer_rust_test;`)
- Modify: `infra/docker-compose.yml` (postgres gets `API_DB_PASSWORD`; `api` uses `edutracer_api` URL; worker keeps owner URL)
- Modify: `.env.example` (append `API_DB_PASSWORD`, JWT key vars), `justfile` (`db-roles`, `migrate-rust-test`)
- Test: `apps/admin/tests/Feature/RowLevelSecurityTest.php`

**Interfaces:**
- Produces: role `app_api`; SQL functions `app_current_user() returns uuid`, `app_current_school() returns uuid`, `auth_find_user(p_email text) returns table(id uuid, password text, is_active boolean)` (SECURITY DEFINER, `search_path = public`), `auth_touch_login(p_user uuid) returns void` (SECURITY DEFINER, sets `last_login_at = now()`).
- Grants to `app_api`: `SELECT` on `schools`, `school_memberships`, `users (id, name, email, phone, is_active, created_at)`; `SELECT, INSERT, UPDATE` on `refresh_tokens`; `EXECUTE` on both auth functions.
- Policies (all `TO app_api`, `FOR SELECT`):
  - `school_memberships`: `school_id = app_current_school() OR user_id = app_current_user()`
  - `schools`: `id = app_current_school() OR id IN (SELECT school_id FROM school_memberships WHERE user_id = app_current_user())`
  - `users`: `id = app_current_user() OR EXISTS (SELECT 1 FROM school_memberships m WHERE m.user_id = users.id AND m.school_id = app_current_school())`
- `audit_logs`: `id uuid pk uuidv7()`, `school_id uuid null fk`, `actor_id uuid null fk users`, `action varchar(64)`, `subject_type varchar(128)`, `subject_id uuid null`, `changes jsonb default '{}'`, `ip inet null`, `created_at timestamptz default now()`; index `(school_id, created_at desc)`.

- [ ] **Step 1: Write the failing Pest tests** in `RowLevelSecurityTest.php`. Each test seeds as owner, then `DB::statement('SET LOCAL ROLE app_api')` inside `DB::transaction` with `set_config('app.school_id', ?, true)` / `set_config('app.user_id', ?, true)`:
  - `it('hides other schools memberships from the api role')` → memberships of school B queried with `where school_id = B` while `app.school_id = A` → count `0`; school A rows → count `2`.
  - `it('lets a user see their own memberships across schools')` → `app.user_id = U`, no school → returns U's memberships in A and B (count `2`).
  - `it('only exposes users who share the current school')` → `users` where id = user of B → `0` rows; same-school user → `1`.
  - `it('denies api role writes to memberships')` → insert throws `QueryException` (permission denied).
  - `it('finds users by email case-insensitively through auth_find_user')` → `select * from auth_find_user(' Guru@X.id ')` returns the user's id.
  - `it('returns nothing when the tenant setting is empty')` → `app.school_id = ''` → memberships count `0`.
- [ ] **Step 2: Run** `just test-admin` (inside container: `php artisan test --filter=RowLevelSecurity`). Expected: FAIL (role `app_api` does not exist).
- [ ] **Step 3: Implement the migrations.** Role creation is idempotent (`DO $$ ... IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname='app_api') THEN CREATE ROLE app_api NOLOGIN; ...`). `down()` drops policies, functions and revokes; it does not drop the role (shared across databases). `auth_find_user` matches `lower(email) = lower(trim(p_email))`.
- [ ] **Step 4: Implement infra.** `02-api-role.sh` creates `app_api` (NOLOGIN) and `edutracer_api` (LOGIN, `IN ROLE app_api`, password from `API_DB_PASSWORD`), idempotent, using `psql -v ON_ERROR_STOP=1`. `just db-roles` runs the same script against an existing volume via `docker compose exec postgres`. `just migrate-rust-test` runs `php artisan migrate:fresh --force` with `DB_DATABASE=edutracer_rust_test`.
- [ ] **Step 5: Run** the RLS tests and the full Pest suite. Expected: PASS.
- [ ] **Step 6: Commit** `feat(db): add app_api role, row-level security and audit log table`.

### Task 2: Rust auth primitives (config, JWT, passwords, refresh tokens)

**Files:**
- Modify: `services/api/Cargo.toml` (add `jsonwebtoken = { version = "12", default-features = false, features = ["use_pem", "aws_lc_rs"] }`, `argon2`, `sha2`, `rand`, `base64`, `uuid` (v7, serde), `chrono` (serde), `domain` with feature `openapi`)
- Modify: `services/domain/Cargo.toml`, `domain/src/lib.rs` (optional `utoipa` dependency behind feature `openapi`; `SchoolRole` derives `ToSchema` when enabled)
- Modify: `services/api/src/config.rs`
- Create: `services/api/src/auth/mod.rs`, `auth/jwt.rs`, `auth/password.rs`, `auth/refresh.rs`
- Modify: `justfile` (`gen-jwt-keys`)

**Interfaces:**
- `Config` gains: `jwt_private_key_pem: String` (`JWT_PRIVATE_KEY`), `jwt_public_key_pem: String` (`JWT_PUBLIC_KEY`), `access_ttl: Duration` (`ACCESS_TOKEN_TTL_SECS`, default 900), `refresh_ttl: Duration` (`REFRESH_TOKEN_TTL_DAYS`, default 30), `proxy_hops: usize` (`PROXY_HOPS`, default 0), `login_max_failures: u32` (default 5), `login_window: Duration` (default 900 s). PEM vars accept literal `\n` sequences.
- `auth::jwt::JwtKeys::from_pem(private: &str, public: &str) -> anyhow::Result<JwtKeys>`
- `auth::jwt::Claims { sub: Uuid, sid: Option<Uuid>, roles: Vec<SchoolRole>, iat: i64, exp: i64, iss: String, aud: String }`
- `JwtKeys::issue(&self, user: Uuid, school: Option<Uuid>, roles: Vec<SchoolRole>, ttl: Duration) -> anyhow::Result<String>`
- `JwtKeys::verify(&self, token: &str) -> Result<Claims, ApiError>` (`ApiError::Unauthorized` on any failure)
- `auth::password::verify(hash: Option<String>, password: String) -> bool` (async, `spawn_blocking`; `None` verifies against a fixed dummy Argon2id hash to equalize timing)
- `auth::refresh::generate() -> (String /*token*/, Vec<u8> /*sha256*/)`, `auth::refresh::hash(token: &str) -> Vec<u8>`
- `ApiError` gains `Unauthorized(&'static str)`, `Forbidden(&'static str)`, `TooManyRequests { retry_after: u64 }`, `BadRequest(String)`; the slug becomes problem `type` `https://edutracer.app/problems/<slug>` (`Unauthorized` default slug `unauthorized`, login uses `invalid-credentials`).

- [ ] **Step 1: Write failing unit tests** (in each module, `#[cfg(test)]`): `issued_token_round_trips` (claims equal, `exp - iat == 900`), `expired_token_is_rejected` (ttl 0, leeway 0 → `Unauthorized`), `token_signed_by_other_key_is_rejected`, `verify_accepts_php_argon2id_hash` (use a PHC string produced by PHP `password_hash('secret-password', PASSWORD_ARGON2ID)`, captured once from the admin container and pasted as a constant), `verify_rejects_wrong_password`, `verify_with_missing_user_is_false`, `refresh_tokens_are_unique_and_hash_matches` (`hash(&t) == h`, length 32, token length 43).
- [ ] **Step 2: Run** `cargo test -p api auth::` → FAIL (modules missing).
- [ ] **Step 3: Implement.** Test keys: generate a P-256 pair once with `openssl ecparam -name prime256v1 -genkey -noout | openssl pkcs8 -topk8 -nocrypt` and commit them under `services/api/tests/fixtures/jwt-test-{private,public}.pem` (test-only, documented as such). `just gen-jwt-keys` prints both PEMs with newlines escaped as `\n`, ready for `.env`.
- [ ] **Step 4: Run** tests → PASS; `cargo clippy --all-targets -- -D warnings` clean.
- [ ] **Step 5: Commit** `feat(api): add jwt, password and refresh token primitives`.

### Task 3: Tenant context, scoped transactions and DB test harness

**Files:**
- Create: `services/api/src/auth/extract.rs` (extractors), `services/api/src/db.rs`
- Modify: `services/api/src/state.rs` (`AppState { db, redis, jwt: Arc<JwtKeys>, config: Arc<Config> }`), `main.rs` (serve with `into_make_service_with_connect_info::<SocketAddr>()`), `tests/http.rs` (build state through a shared helper)
- Create: `services/api/tests/common/mod.rs`

**Interfaces:**
- `auth::extract::AuthUser { user_id: Uuid, school_id: Option<Uuid>, roles: Vec<SchoolRole> }` — `FromRequestParts<AppState>`, reads `Authorization: Bearer`, `401` otherwise.
- `auth::extract::SchoolUser { user_id: Uuid, school_id: Uuid, roles: Vec<SchoolRole> }` — like `AuthUser` but `403 school-not-selected` when `sid` is absent.
- `SchoolUser::require_any(&self, roles: &[SchoolRole]) -> Result<(), ApiError>` (`403 insufficient-role`).
- `auth::extract::client_ip(parts: &Parts, proxy_hops: usize) -> Option<IpAddr>` — `proxy_hops == 0` uses `ConnectInfo`; otherwise the `proxy_hops`-th address from the right of `X-Forwarded-For`.
- `db::scoped(pool: &PgPool, user: Option<Uuid>, school: Option<Uuid>) -> Result<Transaction<'static, Postgres>, sqlx::Error>` — `BEGIN` then `SELECT set_config('app.user_id', $1, true), set_config('app.school_id', $2, true)` (empty string for `None`).
- Test harness `common::TestEnv::new().await -> Option<TestEnv>` (returns `None` and prints `skipped` unless `TEST_DATABASE_URL`, `TEST_API_DATABASE_URL`, `TEST_REDIS_URL` are set); fields `owner: PgPool`, `app: Router`; helpers `seed_school(&self, name) -> Uuid`, `seed_user(&self, email, password, active: bool) -> Uuid` (Argon2id via `argon2` crate with low cost params), `add_membership(&self, school, user, role, status)`, `request(&self, method, uri, token: Option<&str>, body: Option<Value>) -> (StatusCode, HeaderMap, Value)`. Emails/slugs get a random suffix so tests share one migrated database (`edutracer_rust_test`) and run in parallel.

- [ ] **Step 1: Failing tests** in `tests/tenancy.rs`: `scoped_transaction_hides_other_schools` (via `db::scoped` on the api pool, school A → selecting memberships of B returns 0), `missing_bearer_is_unauthorized` (`GET /v1/me` → 401 problem json), `garbage_bearer_is_unauthorized`.
- [ ] **Step 2: Run** with env vars set → FAIL.
- [ ] **Step 3: Implement** extractors, `db::scoped`, state wiring.
- [ ] **Step 4: Run** → PASS (the `/v1/me` tests pass once Task 4 adds the route; keep them in Task 4 if ordering requires).
- [ ] **Step 5: Commit** `feat(api): add auth extractors and tenant-scoped transactions`.

### Task 4: Auth endpoints

**Files:**
- Create: `services/api/src/routes/auth.rs`, `services/api/src/routes/me.rs`, `services/api/src/rate_limit.rs`
- Modify: `routes/v1.rs`, `openapi.rs`, `contracts/openapi.json` (regenerated)
- Test: `services/api/tests/auth.rs`

**Interfaces (all under `/v1`, JSON):**
- `POST /auth/login` `{email, password}` → `200 TokenResponse` | `401 invalid-credentials` | `403 account-disabled` | `403 no-active-membership` | `429` (`Retry-After`).
- `POST /auth/refresh` `{refresh_token}` → `200 TokenResponse` | `401`.
- `POST /auth/switch-school` (Bearer) `{school_id, refresh_token}` → `200 TokenResponse` | `403 not-a-member` | `401`.
- `POST /auth/logout` `{refresh_token}` → `204` always (revokes the family if found).
- `GET /me` (Bearer) → `200 Me`.
- `TokenResponse { access_token, token_type: "Bearer", expires_in: u64, refresh_token, active_school_id: Option<Uuid>, roles: Vec<SchoolRole>, memberships: Vec<Membership> }`, `Membership { school_id, school_name, roles: Vec<SchoolRole> }`, `Me { id, name, email, phone: Option<String>, active_school_id: Option<Uuid>, roles, memberships }`.
- Only `status = 'active'` memberships in `is_active` schools count. Exactly one school → `active_school_id` set; several → `None`.
- Refresh keeps the token row's `school_id` if the user is still an active member there, else drops it (`None`).
- `rate_limit::LoginLimiter::check(&self, ip: Option<IpAddr>, email: &str) -> Result<(), ApiError>`, `record_failure(..)`, `clear(..)`; Redis key `rl:login:{ip|unknown}:{sha256(email) hex}` with `INCR` + `EXPIRE NX`.

- [ ] **Step 1: Failing integration tests** in `tests/auth.rs`:
  - `login_with_single_school_selects_it` → 200, `active_school_id == A`, `roles == ["teacher"]`, JWT `sid == A`.
  - `login_with_two_schools_requires_choice` → `active_school_id` null, `memberships.len() == 2`.
  - `login_normalizes_email` → `" Guru@X.id "` logs in.
  - `login_wrong_password_is_401_and_does_not_reveal_email` → unknown email and wrong password both return identical body `type` `.../invalid-credentials`.
  - `login_rejects_user_without_active_membership` → 403 `no-active-membership`.
  - `login_rejects_disabled_user` → 403 `account-disabled`.
  - `login_is_rate_limited_after_five_failures` → 6th attempt 429 with `retry-after` header; correct password also 429 while limited.
  - `refresh_rotates_tokens` → new refresh differs; old one now rejected.
  - `refresh_reuse_revokes_family` → use R1 → R2; reuse R1 → 401; then R2 → 401.
  - `refresh_rejects_deactivated_user` → set `is_active=false` → 401, family revoked.
  - `switch_school_to_member_school` → JWT `sid == B`, roles from B.
  - `switch_school_to_foreign_school_is_403`.
  - `logout_revokes_refresh_token` → 204, then refresh → 401.
  - `me_returns_profile_and_memberships`.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement.** Login: limiter check → `auth_find_user` (via `db::scoped(None, None)`) → `password::verify` → failure path records + 401 → disabled 403 → set `app.user_id` and load memberships (+ school names) → none → 403 → issue tokens, insert refresh row (`family_id = uuidv7`), `auth_touch_login`, clear limiter. Refresh: `SELECT ... FOR UPDATE` by hash; revoked or replaced → revoke family, 401; expired → 401; user inactive → revoke family, 401; insert successor, mark old `revoked_at = now(), replaced_by = new`.
- [ ] **Step 4: Run** all api tests + `just gen-api`; the OpenAPI freshness test passes.
- [ ] **Step 5: Commit** `feat(api): add login, refresh rotation, switch-school, logout and me`.

### Task 5: Tenant-scoped read endpoints and isolation tests

**Files:**
- Create: `services/api/src/routes/school.rs`
- Test: `services/api/tests/isolation.rs`

**Interfaces:**
- `GET /v1/schools/{id}` (Bearer) → `200 School { id, name, slug, timezone }` when visible under RLS, else `404`.
- `GET /v1/school/members?role=teacher&limit=50&cursor=<uuid>` (`SchoolUser`, requires `school_admin` or `teacher`) → `200 { items: [Member { user_id, name, email, roles }], next_cursor }`, ordered by `user_id`, limit max 100.

- [ ] **Step 1: Failing tests:** `school_from_other_tenant_is_not_found` (token for A, `GET /v1/schools/{B}` → 404), `member_list_contains_only_current_school` (B's users absent), `student_cannot_list_members` (403 `insufficient-role`), `members_endpoint_requires_selected_school` (token without sid → 403 `school-not-selected`), `member_list_paginates` (3 members, limit 2 → `next_cursor` present; second page 1 item).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** (queries run only inside `db::scoped`; never filter by `school_id` from the request). **Step 4: Run** → PASS; regenerate OpenAPI.
- [ ] **Step 5: Commit** `feat(api): add tenant-scoped school and member endpoints`.

### Task 6: CI and compose wiring for the API role

**Files:** `.github/workflows/rust.yml`, `infra/docker-compose.yml`, `services/Dockerfile` (unchanged unless needed)

- [ ] **Step 1:** Rust CI job: set up PHP 8.5 + composer (cache), create `app_api` / `edutracer_api` with the same SQL as `02-api-role.sh` (via `psql` against the service container), run `php artisan migrate --force` against `edutracer_test` from `apps/admin`, then `cargo test` with `TEST_DATABASE_URL` (owner), `TEST_API_DATABASE_URL` (`edutracer_api`), `TEST_REDIS_URL`. Add `apps/admin/database/**` to the workflow path filter. Admin CI job also creates the roles before Pest (RLS tests use `SET ROLE app_api`).
- [ ] **Step 2:** Push and confirm both workflows green (`gh run list`).
- [ ] **Step 3: Commit** `ci: run api tests against laravel-migrated schema with the api role`.

### Task 7: Platform panel (schools + first school admin)

**Files:**
- Rename: `app/Providers/Filament/AdminPanelProvider.php` → `PlatformPanelProvider.php` (id `platform`, path `platform`)
- Create: `app/Filament/Platform/Resources/Schools/*` (resource, form schema, table, pages), `app/Actions/UpsertMember.php`
- Modify: `app/Models/User.php`, `routes/web.php` (`/` → `/admin`), `bootstrap/providers.php`
- Test: `tests/Feature/PlatformPanelTest.php`, `tests/Feature/UpsertMemberTest.php`

**Interfaces:**
- `App\Actions\UpsertMember::handle(School $school, array $data, SchoolRole $role): SchoolMembership` — `$data` keys `name`, `email`, `phone?`, `password?`. Normalizes email (trim + lowercase). New user → requires `password` (min 8) else `ValidationException`. Existing user → never changes name/email/password; reactivates a suspended membership with the same role; creates the membership if missing. Runs in `DB::transaction`.
- `User::canAccessPanel`: `platform` → `is_active && is_platform_admin`; `school` → `is_active` and has an active `school_admin` membership in an active school.
- School resource: fields `name` (required), `slug` (required, unique, auto from name), `timezone` (select of `DateTimeZone::listIdentifiers(ASIA)` default `Asia/Jakarta`), `address`, `is_active`. Table action "Tambah admin sekolah" (modal: name, email, phone, password) → `UpsertMember` with `SchoolRole::SchoolAdmin`.

- [ ] **Step 1: Failing tests:** platform admin sees `/platform` and the schools list (Livewire `ListSchools` `assertCanSeeTableRecords`); school admin and plain user get 403 on `/platform`; creating a school via `CreateSchool` form; the "Tambah admin sekolah" action creates user + `school_admin` membership with an `$argon2id$` hash; UpsertMember tests: new user requires password, existing user keeps password/name, suspended membership reactivated, email normalized.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** (generate resource skeleton with `php artisan make:filament-resource` in the container, then edit). **Step 4: Run** full Pest → PASS; `pint --test` clean.
- [ ] **Step 5: Commit** `feat(admin): add platform panel for schools and school admins`.

### Task 8: School panel with tenancy, members and audit log

**Files:**
- Create: `app/Providers/Filament/SchoolPanelProvider.php` (id `school`, path `admin`, `->tenant(School::class, slugAttribute: 'slug')`, login page, default panel)
- Create: `app/Filament/School/Resources/Members/*` (model `SchoolMembership`, `$tenantOwnershipRelationshipName = 'school'`, `$tenantRelationshipName = 'memberships'`)
- Create: `app/Models/AuditLog.php`, `app/Observers/AuditObserver.php`
- Modify: `app/Models/User.php` (implements `HasTenants`), `AppServiceProvider` (register observer on `School`, `SchoolMembership`, `User`)
- Test: `tests/Feature/SchoolPanelTest.php`, `tests/Feature/AuditLogTest.php`

**Interfaces:**
- `User::getTenants(Panel $panel): Collection` → active schools where the user is an active `school_admin`; `User::canAccessTenant(Model $tenant): bool` → membership check.
- Members table columns: name, email, role (badge, Indonesian labels: Admin Sekolah, Guru, Siswa, Orang Tua), status, created_at; filters role/status; create form uses `UpsertMember` (role select excludes nothing; school admins may add other school admins); row actions: edit role/status, "Nonaktifkan" (status → `suspended`, confirmation), "Aktifkan".
- Audit: `AuditObserver` writes `audit_logs` on `created`/`updated`/`deleted` only when `auth()->check()`; `school_id` = model `school_id` or the model itself for `School`; `changes` = `getChanges()` minus `password`, `remember_token`, `updated_at`; `ip` = `request()->ip()`.

- [ ] **Step 1: Failing tests:** school admin of A opens `/admin/{a-slug}` (200) and `/admin/{b-slug}/members` (404); teacher-only user gets 403 on `/admin`; members list shows A's members and not B's (`assertCanNotSeeTableRecords`); creating a member through the form; "Nonaktifkan" sets `suspended`; audit row written with actor and without `password` in `changes`; no audit row for unauthenticated (seeder) changes.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(admin): add tenant school panel with member management and audit log`.

### Task 9: Member import (CSV/Excel) with template

**Files:**
- Create: migrations for Filament `imports`, `failed_import_rows` (with `foreignUuid('user_id')`), `notifications` (uuid `notifiable` morphs), `job_batches`
- Create: `app/Filament/School/Imports/MemberImporter.php`
- Modify: members list page header actions (`ImportAction::make()->importer(MemberImporter::class)->options(fn () => ['school_id' => Filament::getTenant()->getKey()])`), panel `->databaseNotifications()`
- Test: `tests/Feature/MemberImportTest.php`

**Interfaces:**
- Columns: `name` (required), `email` (required, email), `phone`, `role` (required, one of `teacher|student|parent|school_admin`, also accepts Indonesian `guru|siswa|orang_tua|admin_sekolah`), `password` (required for new users, min 8). `resolveRecord()` delegates to `UpsertMember` with `$this->options['school_id']`. Filament's downloadable example CSV is the template (`->example()` on each column).
- Excel: Filament's CSV importer reads CSV; for `.xlsx` the action accepts it only if `openspout` is available — **decision:** M1 supports CSV (Excel "Save as CSV"), documented in the import modal description; native xlsx is out of scope.

- [ ] **Step 1: Failing tests** using `MemberImporter::test(options: ['school_id' => $a->id])`: `imports new members with roles` (`guru` → teacher), `rejects unknown roles` (`assertHasRowFailure`), `requires password for new users`, `import attaches existing users without overwriting them`, `imported members belong only to the selected school`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(admin): import school members from csv`.

### Task 10: Mobile auth data layer

**Files:**
- Create: `lib/core/auth/token_store.dart`, `lib/core/auth/auth_interceptor.dart`, `lib/features/auth/data/auth_api.dart`, `lib/features/auth/data/models.dart`
- Modify: `lib/core/network/api_client.dart`
- Test: `test/core/auth/auth_interceptor_test.dart`, `test/features/auth/auth_api_test.dart`, `test/helpers/fake_adapter.dart`

**Interfaces:**
- `abstract interface class TokenStore { Future<StoredTokens?> read(); Future<void> write(StoredTokens t); Future<void> clear(); }`, `StoredTokens(accessToken, refreshToken)`, `SecureTokenStore(FlutterSecureStorage)`, `MemoryTokenStore` (tests).
- Models: `Membership(schoolId, schoolName, roles: List<SchoolRole>)`, `enum SchoolRole { schoolAdmin, teacher, student, parent }` (`fromWire`), `Session(accessToken, refreshToken, activeSchoolId, roles, memberships)`, `Me(id, name, email, activeSchoolId, roles, memberships)`.
- `AuthApi(Dio plainDio)`: `login(email, password) → Session`, `refresh(refreshToken) → Session`, `switchSchool(accessToken, schoolId, refreshToken) → Session`, `logout(refreshToken)`, `me() → Me` (through the authed dio). Maps problem `type` suffix to `AuthFailure { invalidCredentials, accountDisabled, noActiveMembership, tooManyAttempts, network, unknown }`.
- `AuthInterceptor(TokenStore, Future<Session> Function(String refresh) refresh, void Function() onSessionExpired)` extends `QueuedInterceptor`: adds `Authorization`, on `401` (excluding `/v1/auth/*`) refreshes once — concurrent 401s share one in-flight `Future` — retries the request once, and on refresh failure clears the store and calls `onSessionExpired`.

- [ ] **Step 1: Failing tests:** `adds bearer token`, `refreshes and retries on 401`, `concurrent 401s trigger a single refresh` (3 parallel requests → refresh called once, all succeed), `refresh failure clears tokens and reports session expired`, `does not refresh for auth endpoints`, `login maps 401 invalid-credentials to AuthFailure.invalidCredentials`, `login maps 429 to tooManyAttempts`.
- [ ] **Step 2: Run** `flutter test` → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS; `flutter analyze` clean.
- [ ] **Step 5: Commit** `feat(mobile): add token storage, auth api and refreshing interceptor`.

### Task 11: Mobile auth flow and screens

**Files:**
- Create: `lib/features/auth/presentation/auth_cubit.dart`, `login_page.dart`, `school_picker_page.dart`; `lib/features/home/presentation/home_page.dart` (role-based placeholders)
- Modify: `lib/app/app.dart`, `lib/app/router.dart`, `lib/main.dart`; move health status into the login page footer; delete `features/system/presentation/home_page.dart` and its test
- Test: `test/features/auth/auth_cubit_test.dart`, `test/features/auth/login_page_test.dart`, `test/features/auth/school_picker_page_test.dart`, `test/features/home/home_page_test.dart`, `test/app/router_test.dart`

**Interfaces:**
- `AuthState`: `AuthUnknown`, `Unauthenticated({bool sessionExpired = false, AuthFailure? failure, bool submitting = false})`, `SchoolSelectionRequired(List<Membership>)`, `Authenticated(Me me)`.
- `AuthCubit(AuthApi, TokenStore)`: `restore()`, `login(email, password)`, `selectSchool(schoolId)`, `logout()`, `sessionExpired()`.
- Router redirects: `Unknown` → `/splash`; `Unauthenticated` → `/login`; `SchoolSelectionRequired` → `/pilih-sekolah`; `Authenticated` → `/` (home). Home: primary role order teacher → parent → student → school_admin; `SegmentedButton` when the user has several roles; app bar menu "Ganti sekolah" (only with >1 memberships) and "Keluar".
- Copy: "Masuk", "Email", "Kata sandi", "Email atau kata sandi salah", "Akun Anda dinonaktifkan", "Anda belum terdaftar aktif di sekolah mana pun", "Terlalu banyak percobaan, coba lagi nanti", "Sesi Anda berakhir, silakan masuk lagi", "Pilih sekolah", "Keluar", "Ganti sekolah", home titles "Beranda Guru" / "Beranda Orang Tua" / "Beranda Siswa".

- [ ] **Step 1: Failing tests:** cubit: `login with one school → Authenticated`, `login with two schools → SchoolSelectionRequired`, `invalid credentials → Unauthenticated(failure)`, `restore without tokens → Unauthenticated`, `restore with tokens → Authenticated`, `logout clears tokens`, `sessionExpired → Unauthenticated(sessionExpired: true)`; widgets: login validation messages for empty fields, error text per failure, picker lists school names and selecting calls `selectSchool`, home shows "Beranda Guru" for a teacher and a role switcher for teacher+parent, session-expired snackbar on login page.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `flutter analyze && flutter test` → PASS; `dart format --set-exit-if-changed lib test` clean.
- [ ] **Step 5: Commit** `feat(mobile): add login, school picker, role-based home and logout`.

### Task 12: Docs, end-to-end verification, push

**Files:** `README.md`, `CLAUDE.md`, `.env.example`

- [ ] **Step 1:** Document roles (`app_api`, `edutracer_api`, owner), new env vars, `just gen-jwt-keys`, `just db-roles`, panels (`/platform`, `/admin/{school}`), import CSV format, milestone status (M1 done).
- [ ] **Step 2: E2E** with inline env vars: `just up-full` equivalent; seed platform admin; create a school + school admin through the panel endpoints (or tinker); create teacher; `curl -X POST :8100/v1/auth/login` → 200 with `active_school_id`; `GET /v1/me` with the token → 200; refresh rotation and reuse via curl; `/platform` and `/admin/login` → 200; `flutter test` green. Stop the containers started.
- [ ] **Step 3: Commit** `docs: document tenancy, auth and admin panels for M1`; push; confirm CI green.
