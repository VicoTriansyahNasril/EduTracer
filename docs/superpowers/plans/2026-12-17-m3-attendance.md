# M3 Presensi — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Teachers take attendance from the mobile app for a class subject — manually (roster with status chips) or with a rotating QR code that students scan — and close the session (unrecorded students become `alpa`). Students see their own attendance history and recap; school admins see sessions and a per-class recap in the Filament panel. Every recorded status creates an in-app notification for the student, is pushed realtime over WebSocket (`/v1/ws`, Redis pub/sub across API instances) and is queued as an FCM push job (`push.notify`) in the transactional outbox, which the worker delivers through a pluggable `PushSender`.

**Architecture:** Laravel migrations add `attendance_sessions`, `attendance_records`, `user_notifications` and `device_tokens`, and give `app_api` the first **write** grants (attendance, notifications, outbox inserts) — each with RLS policies that pin `school_id = app_current_school()` in both `USING` and `WITH CHECK`. Sessions reference `class_subjects` and (optionally) `schedules` through composite keys that include `school_id`. The Rust API does every write inside `db::scoped`: data change + `user_notifications` rows + one `outbox_jobs` row in the same transaction; after commit it publishes realtime events to Redis (`edutracer:user:{user_id}`), best effort. Each API instance runs one Redis `PSUBSCRIBE` (lazily started hub) and fans events out to its local WebSocket connections, filtered by the connection's school. QR tokens are stateless: `base64url(session_id ‖ window ‖ HMAC-SHA256(session secret, session_id ‖ window)[..16])` with a 30 s window; the secret never leaves the server. The worker resolves recipients' `device_tokens` and calls a `PushSender` (`log` in dev/tests; FCM documented, needs credentials).

**Tech Stack:** unchanged — PostgreSQL 18, Rust (Axum 0.8 + `ws`, SQLx 0.9, redis 1.x, aws-lc-rs HMAC, utoipa 6), Laravel 13 + Filament 5 (Pest), Flutter 3.47 (flutter_bloc, go_router, dio) + `qr_flutter`, `mobile_scanner`, `web_socket_channel`.

**Spec:** `docs/superpowers/specs/2026-12-17-edutracer-design.md` (§5.4, §5.5, §6.1 `attendance_*`, §6.2, §7, §8 M3)

## Global Constraints

- Migrations owned by Laravel, additive. New tenant tables: `school_id`, `ENABLE ROW LEVEL SECURITY` (not FORCE), grants to `app_api`, policies on `app_current_school()` — same migration. Writable tables use `FOR ALL ... USING (...) WITH CHECK (...)` so `app_api` can never write a row for another school; no `DELETE` grant on attendance.
- Composite FKs: `(class_subject_id, school_id) → class_subjects (id, school_id)`, `(schedule_id, school_id) → schedules (id, school_id)` (adds `UNIQUE (id, school_id)` on `schedules`), `(session_id, school_id) → attendance_sessions (id, school_id)`.
- CHECK-constrained values mirrored in `services/domain` and PHP enums in the same change:
  - session `method`: `manual`, `qr`; session `status`: `open`, `closed`
  - record `status`: `present` (Hadir), `late` (Terlambat), `sick` (Sakit), `excused` (Izin), `absent` (Alpa)
  - record `source`: `manual` (guru), `qr` (pindai siswa), `system` (ditutup tanpa catatan)
- Dates of a session are `date` in the school's timezone; "today" is `(now() AT TIME ZONE schools.timezone)::date`. A session for a schedule slot must fall on that slot's ISO weekday.
- Index every FK and filter column. Lists use cursor pagination (`limit` 1–100, default 50; newest first for sessions/records/notifications: `id < cursor ORDER BY id DESC`, UUIDv7 is time ordered).
- Roles re-read from the database (`current_roles`). Who may do what:
  - open a session: school admin, or the class subject's teacher (`class_subjects.teacher_id`);
  - manage (edit records, close, QR token): school admin, the class subject's teacher, or the session's opener;
  - view a session/roster: managers + the class's homeroom teacher;
  - scan: an active `student` enrolled in the session's class;
  - class recap: school admin, homeroom teacher, teachers of the class; student-only/parent → 404/403.
- Notifications: recipients in M3 are the **student** of each record (parents follow in M6 when `guardianships` exist; the recipient resolver is one function to extend). Only *changes* notify (re-saving the same status is silent).
- Realtime is best effort (published after commit); `user_notifications` is the durable history the app reloads on (re)connect. WebSocket auth uses the `Authorization: Bearer` header (mobile clients can set it; tokens never in query strings). Server ignores client messages except close/ping.
- Push: `PUSH_PROVIDER=log` (default) logs and succeeds; `fcm` is not implemented in M3 and fails fast at worker start with the config it needs. No credentials in the repo; never read `.env`.
- API: `/v1`, RFC 9457 problems (new `409 conflict` slugs), `#[utoipa::path]` everywhere, `contracts/openapi.json` regenerated (staleness test).
- UI copy Indonesian. Commits: conventional English, **no Co-Authored-By/AI trailers**; commit per task, push once at the end; never force-push.

## Out of scope (M4+)

Parent recipients and parent attendance views (M6 guardianships); attendance writes from the admin panel (would need cross-language realtime publishing); leave requests auto-marking `izin` (M6); geofencing/device binding against QR photo sharing (rotation + enrollment check only); the real FCM HTTP v1 sender and `firebase_messaging` in the app (need a Firebase project: `google-services.json`, `GoogleService-Info.plist`, service account); per-subject attendance percentages/thresholds, exports (worker "rekap/ekspor" jobs) and holidays/calendar.

## Decisions

1. Table `user_notifications` (not `notifications`: Laravel's database-notifications table already uses that name for the admin panel).
2. `device_tokens` are user-owned (no `school_id`): one device receives pushes of every school the user belongs to; the payload carries `school_id`. Registration goes through SECURITY DEFINER `register_device_token(token, platform)` so a token that moves to another account is re-assigned without `app_api` seeing other users' rows.
3. `POST /v1/attendance/sessions` is idempotent per slot and day: an existing session for `(schedule_id, date)` (or an open ad hoc session of the class subject) is returned with `200`; a new one `201`. At most one **open** session per class subject (partial unique index).
4. `late_after` is fixed when the session opens: slot start (wall clock in school tz) + 15 min, or `opened_at + 15 min` for ad hoc sessions. QR scans after it are `late`.
5. Scanning when a record already exists returns the existing record (`200`, `created: false`) — a teacher's manual status is never overwritten by a scan.
6. Closing marks every enrolled student without a record `absent` (source `system`) by default (`mark_absent: false` opts out). Closed sessions stay editable by managers (corrections), but no longer accept scans or QR tokens.
7. QR window 30 s; the current and the previous window are accepted (scan latency). Token is 16-byte-truncated HMAC (128-bit), compared in constant time.
8. Worker push retries only when **every** send failed transiently (provider outage); per-token transient failures are logged, invalid tokens are deleted. This avoids duplicate pushes to devices that already received one.
9. Mobile push: `PushTokenSource` abstraction with a no-op implementation until Firebase config exists; device registration API is ready and tested.

10. Mobile UI is safe-area-correct and responsive (added during M3 on request): every new screen uses `ResponsiveBody` (`lib/core/ui/responsive.dart`: `SafeArea` + 720 px max content width, centered on tablets), sheets use `useSafeArea` + scroll, the session action bar stacks vertically below 420 px or at text scale > 1.3, and the QR size follows the available width (120–320 px). Widget tests pump the M3 screens on a 320x568 phone, a notched 390x844 phone (top 47 / bottom 34 padding), a 1024x768 tablet and text scale 2.0 and assert no overflow (`test/support/layout.dart`). M1/M2 screens are audited in a later milestone.

### Implementation notes (interfaces that changed from the task text below)

- `POST /v1/attendance/sessions/{id}/close` takes `?mark_absent=false` as a **query** parameter (no body).
- A QR token that does not verify — forged, expired, unknown or another school's session — is `400 invalid-qr` (never `404`, so tokens cannot probe session ids); a student not enrolled in the class gets `403 not-enrolled`.
- Opening a session can fail with `400` `inactive-academic-year`, `future-date`, `invalid-schedule`, `weekday-mismatch`; a second open ad hoc session of the same class subject races to `409 session-already-open`.
- The outbox payload is `domain::PushNotify { items: [PushItem { user_id, title, body, data }] }` (one job per transaction, one item per recipient) instead of a flat `user_ids` list, so each student gets their own text.
- `ScheduleSlot` (`/v1/schedule`, `/v1/classes/{id}/schedule`) gained `class_subject_id` so the mobile schedule can open a session from a slot.
- Attendance-specific `ApiError::Rejected(slug)` (400) and `ApiError::Conflict(slug)` (409) problem types.
- `.env.example` was not changed (agents may not read `.env*` files here); the new variables are documented in `CLAUDE.md` / `README.md`: `ATTENDANCE_LATE_MINUTES` (api, default 15) and `PUSH_PROVIDER` (worker, `log` default).

## Review Focus

1. Teacher of school A opens a session for a class subject of school B / a class subject they do not teach → `404` / `403` → Task 3 tests `open_session_for_other_school_class_subject_is_not_found`, `teacher_cannot_open_session_for_untaught_subject`.
2. `app_api` inserting/updating attendance rows or outbox jobs for another school → rejected by RLS `WITH CHECK` → Task 1 tests `rejects api role writes for another school`.
3. Forged/expired QR token, token of another session, scan by a student not enrolled, scan after close → `400 invalid-qr` / `404` / `409 session-closed` → Task 3 tests.
4. Bulk record update with a student not in the class → `400`, nothing written (single transaction) → Task 3 `records_for_unenrolled_students_are_rejected`.
5. Every recorded change writes `user_notifications` + exactly one `outbox_jobs` row in the **same** transaction (rollback = neither) → Task 3 `recording_queues_one_push_job_and_notifications`.
6. WebSocket: no/invalid token → `401` before upgrade; events for another school's sid or another user are never delivered → Task 4 tests `ws_requires_token`, `ws_delivers_only_own_school_events`.
7. Worker: invalid tokens deleted, all-transient failure → retry, partial failure → done → Task 5 tests.

---

### Task 1: Attendance, notification and device schema with RLS

**Files:**
- Create: `apps/admin/database/migrations/2026_12_17_000011_create_attendance_tables.php`
- Create: `apps/admin/database/migrations/2026_12_17_000012_create_user_notifications_and_device_tokens_tables.php`
- Test: `apps/admin/tests/Feature/AttendanceSchemaTest.php`, `apps/admin/tests/Feature/AttendanceRowLevelSecurityTest.php`

**Interfaces (all `id uuid pk default uuidv7()`, `timestampsTz`):**
- `schedules`: add `UNIQUE (id, school_id)`.
- `attendance_sessions`: `school_id`, `class_subject_id`, `schedule_id null`, `session_date date`, `method varchar(16)`, `status varchar(16) default 'open'`, `opened_by uuid null fk users nullOnDelete`, `opened_at timestamptz default now()`, `late_after timestamptz`, `closed_at null`, `qr_secret bytea`; FKs `(class_subject_id, school_id) → class_subjects CASCADE`, `(schedule_id, school_id) → schedules` (restrict); CHECKs on method/status, `closed_at` set iff closed; unique partial `(schedule_id, session_date) WHERE schedule_id IS NOT NULL`; unique partial `(class_subject_id) WHERE status = 'open'`; `UNIQUE (id, school_id)`; indexes `school_id`, `(class_subject_id, session_date)`, `schedule_id`, `opened_by`.
- `attendance_records`: `school_id`, `session_id`, `student_id fk users cascade`, `status varchar(16)`, `source varchar(16)`, `recorded_by uuid null fk users nullOnDelete`, `recorded_at timestamptz`, `note varchar(255) null`; FK `(session_id, school_id) → attendance_sessions CASCADE`; CHECKs status/source; `UNIQUE (session_id, student_id)`; indexes `school_id`, `(student_id, recorded_at)`, `recorded_by`.
- `user_notifications`: `school_id`, `user_id fk users cascade`, `kind varchar(64)`, `title varchar(160)`, `body text`, `data jsonb default '{}'`, `read_at null`, `created_at`; index `(user_id, school_id, id)`, `school_id`.
- `device_tokens`: `user_id fk users cascade`, `token varchar(4096) unique`, `platform varchar(16) CHECK android|ios|web`, `last_seen_at`; index `user_id`. Function `register_device_token(p_token text, p_platform text) RETURNS void SECURITY DEFINER` (upsert for `app_current_user()`, raises when no user).
- RLS/grants: sessions + records `SELECT, INSERT, UPDATE` with `FOR ALL` policy on the school; `user_notifications` `SELECT, INSERT`, `UPDATE (read_at)`, policies select/update own `(school, user)`, insert any user of the current school; `device_tokens` `SELECT, DELETE` own rows; `outbox_jobs` `INSERT` with `WITH CHECK (school_id = app_current_school())`.

- [x] **Step 1: Failing Pest tests.** Schema: `rejects invalid attendance statuses and methods`, `allows one session per slot and day`, `allows only one open session per class subject`, `composite keys block cross-school sessions and records`, `requires closed_at exactly when closed`, `registers device tokens for the current user and reassigns moved tokens`. RLS (dataset over sessions, records, user_notifications): `hides other schools rows`, `nothing without a tenant`; `rejects api role writes for another school` (session/record/outbox insert with B's school_id while scoped to A → `QueryException`); `api role may write attendance and outbox rows for its school`; `api role sees only its own notifications and device tokens`; `api role cannot delete attendance`.
- [x] **Step 2: Run** `php artisan test --filter=Attendance` → FAIL.
- [x] **Step 3: Implement** both migrations.
- [x] **Step 4: Run** full Pest → PASS.
- [x] **Step 5: Commit** `feat(db): add attendance, notification and device token tables with rls`.

### Task 2: Admin — attendance models, recap and Filament pages

**Files:**
- Create: `app/Enums/{AttendanceStatus,AttendanceMethod,AttendanceSessionStatus,AttendanceSource}.php`, `app/Models/{AttendanceSession,AttendanceRecord}.php`, `app/Attendance/AttendanceRecap.php`
- Create: `app/Filament/School/Resources/AttendanceSessions/*` (read-only list + view, records relation manager), `app/Filament/School/Pages/AttendanceRecapPage.php` + `resources/views/filament/school/pages/attendance-recap.blade.php`
- Modify: `app/Models/School.php`, `app/Models/ClassSubject.php` (`attendanceSessions`)
- Test: `tests/Feature/AttendanceRecapTest.php`, `tests/Feature/AttendancePanelTest.php`

**Interfaces:**
- `AttendanceRecap::forClass(SchoolClass $class, string $from, string $to): Collection<object{student_id, name, present, late, sick, excused, absent, total}>` — every enrolled student (zeros included), counted over sessions of the class's subjects with `session_date` in `[from, to]`, ordered by name.
- Navigation group "Presensi": **Sesi Presensi** (filters class, date range, status; columns date, class, subject, teacher, method, status, per-status counts; view page lists records) and **Rekap Kehadiran** (class select scoped to tenant + date range, default current month; table per student). No create/edit/delete (attendance is taken in the mobile app).

- [x] **Step 1: Failing tests:** recap counts per status, includes students without records, ignores other classes and dates outside range, ignores other schools; panel: sessions index 200 for own tenant / 404 other tenant, lists only own school's sessions, view shows records, recap page renders counts for a selected class and rejects a class of another school, no create route.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** full Pest + `pint --test` → PASS.
- [x] **Step 5: Commit** `feat(admin): show attendance sessions and class attendance recap`.

### Task 3: API — attendance sessions, records, QR and recaps

**Files:**
- Modify: `services/domain/src/lib.rs` (`AttendanceStatus`, `AttendanceMethod`, `SessionStatus`, `RecordSource`, `job_kind::PUSH_NOTIFY` payload type `PushNotify`)
- Create: `services/api/src/routes/attendance.rs`, `services/api/src/attendance/{mod.rs,qr.rs,notify.rs}`
- Modify: `error.rs` (`Conflict(&'static str)` → 409), `routes/{mod,v1}.rs`, `openapi.rs`, `contracts/openapi.json`, `tests/common/mod.rs`
- Test: `services/api/tests/attendance.rs`; unit tests in `qr.rs`

**Interfaces:**
- `POST /v1/attendance/sessions {class_subject_id, schedule_id?, date?, method}` → `201|200 SessionDetail` | `400` (slot of another class subject, weekday mismatch, inactive year) | `403 insufficient-role` | `404`.
- `GET /v1/attendance/sessions?date&class_subject_id&status&limit&cursor` → `SessionPage` (manager/viewer scope; admin all).
- `GET /v1/attendance/sessions/{id}` → `SessionDetail { session: Session, roster: [RosterEntry { student: PersonRef, record: Option<Record> }] }`.
- `PUT /v1/attendance/sessions/{id}/records {records: [{student_id, status, note?}]}` (1–200) → `SessionDetail` | `400 not-enrolled`.
- `POST /v1/attendance/sessions/{id}/close {mark_absent?: bool}` → `SessionDetail` (idempotent).
- `GET /v1/attendance/sessions/{id}/qr` → `QrToken { token, expires_at, refresh_after_secs }` | `409 session-closed` | `409 not-qr-session`.
- `POST /v1/attendance/scan {token}` → `ScanResult { created, record: Record, session: Session }` | `400 invalid-qr` | `404` | `409 session-closed` | `403 insufficient-role`.
- `GET /v1/attendance/me/records?limit&cursor` (student) → `MyRecordPage`; `GET /v1/attendance/me/recap` → `Recap { academic_year_id, counts: StatusCounts }` (active year).
- `GET /v1/classes/{id}/attendance-recap?from&to` → `[StudentRecap { student, counts }]` (default: current month in school tz).
- Writes insert `user_notifications` (kind `attendance.recorded`) and one `push.notify` outbox job per request; return realtime events to publish after commit.

- [x] **Step 1: Failing tests:** `teacher_opens_manual_session_for_today_slot`, `opening_twice_returns_same_session`, `open_session_for_other_school_class_subject_is_not_found`, `teacher_cannot_open_session_for_untaught_subject`, `slot_weekday_must_match_date`, `teacher_records_statuses_and_roster_shows_them`, `records_for_unenrolled_students_are_rejected`, `recording_queues_one_push_job_and_notifications`, `unchanged_status_does_not_notify`, `close_marks_unrecorded_students_absent`, `qr_scan_records_present_then_is_idempotent`, `qr_scan_after_late_after_is_late`, `forged_or_other_session_qr_is_rejected`, `qr_scan_by_unenrolled_student_is_not_found`, `qr_on_closed_session_is_conflict`, `student_sees_own_records_and_recap`, `class_recap_scoped_to_teachers_and_admin`, `homeroom_can_view_but_not_edit`; unit: token round-trip, window tolerance, tamper rejection.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace` with DB env → PASS; `just gen-api`; fmt/clippy clean.
- [x] **Step 5: Commit** `feat(api): add attendance sessions, qr scanning and recaps`.

### Task 4: API — realtime WebSocket, notifications and devices

**Files:**
- Create: `services/api/src/realtime.rs` (publisher + hub), `services/api/src/routes/{ws,notifications,devices}.rs`
- Modify: `Cargo.toml` (`axum` feature `ws`, `futures-util`; dev `tokio-tungstenite`), `state.rs` (`realtime: Realtime`), attendance handlers (publish after commit)
- Test: `services/api/tests/realtime.rs`, `services/api/tests/notifications.rs`

**Interfaces:**
- `Realtime::publish(&self, event: &Event)` → `PUBLISH edutracer:user:{user_id} <json>` (errors logged). `Realtime::subscribe(user_id) → broadcast::Receiver<Arc<str>>`; one lazily started `PSUBSCRIBE edutracer:user:*` task per process with reconnect/backoff.
- `Event { type, school_id, user_id, data }`; types `attendance.recorded` (to the student and to the session's teacher/opener), `notification.created` (to the recipient).
- `GET /v1/ws` (Bearer + selected school; roles re-read before upgrade) → `101`; frames are event JSON for this user and this school only; server pings every 30 s.
- `GET /v1/notifications?limit&cursor&unread` → `NotificationPage { items, next_cursor, unread_count }`; `POST /v1/notifications/{id}/read` → `204`; `POST /v1/notifications/read-all` → `204`.
- `POST /v1/devices {token, platform}` → `204`; `POST /v1/devices/unregister {token}` → `204`.

- [x] **Step 1: Failing tests:** `ws_requires_token` (401 problem before upgrade), `ws_delivers_own_attendance_events` (student connects, teacher records → frame within 5 s), `ws_delivers_only_own_school_events`, notifications list/unread/read/read-all scoped to user+school, device register/reassign/unregister.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS; gen-api; fmt/clippy.
- [x] **Step 5: Commit** `feat(api): stream attendance events over websocket and add notifications and devices`.

### Task 5: Worker — push delivery behind `PushSender`

**Files:**
- Create: `services/worker/src/push.rs` (`PushMessage`, `SendOutcome`, `PushSender` trait, `LogSender`, `RecordingSender` for tests, `deliver()`)
- Modify: `worker/src/outbox.rs` (`handle(ctx, job)` with `Ctx { db, push }`), `worker/src/main.rs` (`PUSH_PROVIDER`), `worker/Cargo.toml`
- Test: `services/worker/tests/push.rs`; update `tests/outbox.rs`

**Interfaces:**
- Payload (`domain::PushNotify`): `{ user_ids: [uuid], title, body, data: {..} }`; job `school_id` set.
- `deliver(db, sender, school_id, payload) -> Outcome`: loads `device_tokens` of `user_ids`; no tokens → `Done`; `InvalidToken` → delete row; all transient → `Retry`; malformed payload → `Dead`.
- `PUSH_PROVIDER`: `log` (default) | `fcm` → startup error listing `FCM_PROJECT_ID` + `GOOGLE_APPLICATION_CREDENTIALS` (service account JSON) as required for the not-yet-implemented HTTP v1 sender.

- [x] **Step 1: Failing tests:** push job sends one message per device token; invalid tokens are deleted; all-transient → retry with backoff; partial → done; no devices → done; malformed payload → dead; `noop` still works.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [x] **Step 5: Commit** `feat(worker): deliver push notifications through a pluggable sender`.

### Task 6: Mobile — attendance, scan, recap, notifications, realtime

**Files:**
- Create: `lib/features/attendance/data/{attendance_models,attendance_api}.dart`, `presentation/{session_cubit,session_page,open_session_sheet,scan_page,my_attendance_cubit,my_attendance_page}.dart`
- Create: `lib/features/notifications/data/{notification_models,notifications_api,device_api,push_token_source}.dart`, `presentation/{notifications_cubit,notifications_page}.dart`
- Create: `lib/core/realtime/realtime_client.dart`
- Modify: `pubspec.yaml` (`qr_flutter`, `mobile_scanner`, `web_socket_channel`), `ios/Runner/Info.plist` (camera usage), `app/app.dart`, `app/router.dart`, `home_page.dart`, `schedule_page.dart` (teacher slot → "Mulai presensi")
- Test: `test/features/attendance/*`, `test/features/notifications/*`, `test/core/realtime/*`, update home/router/schedule tests

**Interfaces:**
- `AttendanceStatus` (wire + label Hadir/Terlambat/Sakit/Izin/Alpa), `Session`, `SessionDetail`, `RosterEntry`, `QrToken`, `ScanResult`, `MyRecord`, `StatusCounts`.
- `AttendanceApi`: `openSession`, `session`, `saveRecords`, `close`, `qrToken`, `scan`, `myRecords`, `myRecap`; failures → `AttendanceFailure { forbidden, notFound, closed, invalidQr, notEnrolled, network, unknown }`.
- `SessionCubit`: load, set local status per student, save (only changed), close, QR token refresh timer (cancelled on close/dispose), applies realtime `attendance.recorded` events for its session.
- `SessionPage`: roster with status chips, "Tandai semua hadir", Simpan, Tutup sesi (confirm), QR card when method is QR.
- Teacher: schedule slot tap → sheet "Mulai presensi" (Manual / QR) → session page. Student home: "Pindai QR presensi" + "Kehadiran saya" (recap + history). Home app bar: notifications bell with unread badge → list (mark read).
- `RealtimeClient(Uri, TokenStore)`: connects with bearer header, exposes `Stream<RealtimeEvent>`, reconnects with backoff; started when authenticated, stopped on logout/school change.
- `PushTokenSource` with `NoopPushTokenSource` (Firebase not configured); `DeviceApi.register/unregister`.

- [x] **Step 1: Failing tests:** models parse; api sends correct paths/bodies and maps errors; session cubit save sends only changed records, close, QR refresh, applies realtime events; session page renders roster and chips; scan page posts the scanned token (scanner injected); my attendance shows counts; notifications cubit/page; realtime client parses frames and reconnects; home shows new entries per role; router builds new routes.
- [x] **Step 2: Run** `flutter test` → FAIL. **Step 3: Implement.** **Step 4: Run** `flutter analyze && flutter test` → PASS; `dart format`.
- [x] **Step 5: Commit** `feat(mobile): take attendance manually or by qr and show notifications`.

### Task 7: Docs, end-to-end verification, push

**Files:** `README.md`, `CLAUDE.md`, `.env.example` (`PUSH_PROVIDER`, `ATTENDANCE_*`), `infra/docker-compose.yml` (worker `PUSH_PROVIDER`), this plan

- [x] **Step 1:** Document the attendance model, permissions, QR scheme, realtime, push config (what real FCM needs), new endpoints; milestone status M3 done.
- [x] **Step 2: E2E:** containers up, migrate, seed school/year/class/subject/slot/teacher/student via SQL, run the API + worker natively; curl: teacher login → open QR session → QR token → student scan → teacher roster shows `present` → close → absent marked; notifications listed; outbox `push.notify` job processed by the worker (`done`, logged); WebSocket frame received. All suites green. Stop the containers.
- [x] **Step 3: Commit** `docs: document attendance for M3`; push once; check CI.
