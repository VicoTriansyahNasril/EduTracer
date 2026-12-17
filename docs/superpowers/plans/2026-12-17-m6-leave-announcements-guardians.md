# M6 Izin, Pengumuman & Kode Undangan Orang Tua — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Parents link their children with a single-use **invite code** issued by the school admin, then see each child's schedule, attendance, assignments, grades and report cards and receive the child's notifications. Parents (for a child) and students (for themselves) submit **leave requests** (sakit/izin/lainnya, date range, reason, attachments); the homeroom teacher or a school admin approves or rejects them, and approval marks the student's existing absent records in that range. School admins publish **announcements** to an audience (everyone, parents, students, teachers) that appear in the app and notify the audience.

**Architecture:** One Laravel migration adds `guardian_invites`, `guardianships`, `leave_requests`, `announcements` and widens `attachments` (purpose `leave_request`, `leave_request_id`). Laravel issues invite codes (only a SHA-256 hash is stored), revokes guardianships and publishes announcements (notifications + one `push.notify` outbox job in the same transaction). The API links a parent with a code, adds an optional `student_id` parameter to the existing student read endpoints (resolved through an active guardianship), owns leave requests end to end, and lists announcements. Notification recipients for a student (attendance, assignments, grades, report cards, leave reviews) become "the student + active guardians" in API and worker.

**Tech Stack:** unchanged — PostgreSQL 18, Rust (Axum 0.8, SQLx 0.9, utoipa 6), Laravel 13 + Filament 5 (Pest), Flutter 3.47 (flutter_bloc, go_router, dio). Local S3: RustFS.

**Spec:** `docs/superpowers/specs/2026-12-17-edutracer-design.md` (§6.1 `guardianships`/`leave_requests`/`announcements`, §6.2 parent and admin roles, §8 M6)

---

## Global Constraints

- Migrations owned by Laravel, additive. New tenant tables: `school_id`, `ENABLE ROW LEVEL SECURITY` (not FORCE), grants to `app_api`, `FOR ALL` school policies with `USING` + `WITH CHECK app_current_school()` — same migration. Composite FKs include `school_id`.
- CHECK-constrained values mirrored in `services/domain` and PHP enums in the same change:
  - guardianship `relationship`: `father` (Ayah), `mother` (Ibu), `guardian` (Wali); `status`: `active`, `revoked`
  - leave `kind`: `sick` (Sakit), `excused` (Izin), `other` (Lainnya); `status`: `pending` (Menunggu), `approved` (Disetujui), `rejected` (Ditolak)
  - announcement `audience`: `all` (Semua), `parents` (Orang tua), `students` (Siswa), `teachers` (Guru)
  - attachment `purpose` gains `leave_request`.
- Invite codes: 8 characters from `ABCDEFGHJKMNPQRSTUVWXYZ23456789` shown as `XXXX-XXXX`, generated with a CSPRNG in PHP, valid 7 days, single use; stored as `sha256(normalized code)` hex (`code_hash` unique). The plain code is shown once to the admin and never stored or logged. Linking is rate-limited per user in Redis (fails open like the login limiter).
- A parent links only within the active school and must hold the `parent` role there; the invite's student must still be an active student. One guardianship per (parent, student); a revoked one is re-activated by a new code.
- "Can read child X" = the caller holds `parent` in the school and has an `active` guardianship for X. Every child read goes through one helper (`guardians::child_of`), which answers `404` for anything else (no existence leak).
- Leave requests: `starts_on <= ends_on`, at most 30 days, not earlier than 30 days ago; up to 5 attachments (uploads with purpose `leave_request`); only `pending` requests can be cancelled (by the requester) or reviewed. Reviewers: school admin or the homeroom teacher of the student's class in the active year.
- API: `/v1`, RFC 9457 problems, `#[utoipa::path]` everywhere, `contracts/openapi.json` regenerated.
- Mobile: every new screen is safe-area correct and responsive (320x568, notched 390x844 portrait and landscape, 1024x768 tablet, text scale 2.0), two columns from ~700 px where content allows, with `*_layout_test.dart` widget tests.
- UI copy Indonesian. Commits: conventional English, **no Co-Authored-By/AI trailers**; commit per task, push once at the end; never force-push. Scan staged diffs for key material before every commit.

## Out of scope (M7+)

Parent self-service unlink (admins revoke); invites delivered by email/SMS (admin hands the code over); parents downloading assignment attachments or submission files (they see titles, due dates, status and scores); leave requests for past dates beyond 30 days or longer than 30 days; automatic marking of attendance sessions opened after approval (approval updates existing `absent` records only); announcement attachments, scheduling and per-class audiences; editing a published announcement's audience (body/title edits do not re-notify); S3 cleanup of orphaned leave attachments (M7).

## Decisions

1. **Child access by parameter, not parallel routes.** Existing student endpoints (`GET /v1/schedule?as=student`, `/v1/attendance/me/records`, `/v1/attendance/me/recap`, `/v1/assignments`, `/v1/assignments/{id}`, `/v1/me/grades`, `/v1/report-cards`) accept `student_id`; without it they behave as before. The handler resolves an *effective student* (self or a linked child) and binds it where it used `app_current_user()`. Mobile reuses the student screens with a `studentId`.
2. **Codes hashed, shown once.** Laravel stores only `code_hash`; Filament shows the code in a modal right after issuing. Admin can revoke unused invites and guardianships.
3. **Linking in the API** (`POST /v1/guardianships`): the parent's transaction locks the invite row, checks expiry/use/school/student, upserts the guardianship and marks the invite used. Wrong/expired/used codes are all `400 invalid-invite-code` (no oracle), counted by the limiter (`429 too-many-attempts`).
4. **Recipients helper.** `notifications::student_and_guardians(tx, student)` (API) and the worker's equivalent return the student plus active guardians holding the parent role. Attendance, assignment created/graded, grade recorded, report card published and leave reviewed use it.
5. **Leave approval marks attendance.** Approving updates the student's `absent` records in sessions dated within the range to `sick` (kind sick) or `excused` (otherwise) with source `system` and a note "Surat izin disetujui". Other statuses are left alone.
6. **Announcements written by Laravel, read by the API.** Publishing inserts `user_notifications` for active members of the audience plus one `push.notify` job (same shape as the API's queue). `app_api` only reads announcements.
7. Mobile: the parent home lists linked children (chips) with a "Tautkan anak" action; the selected child's buttons open the existing student screens with `studentId`. New screens: link child, leave request list/form/detail (review for teachers), announcements list/detail.

## Review Focus

1. A parent without an active guardianship reads a child's data through any `student_id` endpoint → `404` → Task 4 tests.
2. Invite codes: other school, expired, used, revoked, student not active, caller not a parent → `400`/`403`, code never stored in plain text → Tasks 1–3 tests.
3. Leave requests: parent for an unlinked student, student for someone else, reviewer who is not the homeroom teacher, review of a non-pending request → `404`/`403`/`409` → Task 5 tests.
4. `app_api` writes to `announcements`, `guardian_invites` (other than marking used), or another school's rows → rejected → Task 1 tests.
5. Notifications reach guardians exactly once per event and never revoked guardians → Tasks 4–6 tests.

---

### Task 1: Schema for invites, guardianships, leave requests and announcements with RLS

**Files:**
- Create: `apps/admin/database/migrations/2026_12_17_000015_create_guardians_leave_and_announcements_tables.php`
- Create: `apps/admin/tests/Support/guardians.php`
- Test: `apps/admin/tests/Feature/GuardianSchemaTest.php`, `apps/admin/tests/Feature/GuardianRowLevelSecurityTest.php`

**Interfaces:**
- `guardian_invites`: `school_id`, `student_id` fk users cascade, `relationship varchar(16)`, `code_hash char(64) unique`, `expires_at`, `used_at`, `used_by` null fk users, `revoked_at`, `created_by` null fk users; index `school_id`, `student_id`.
- `guardianships`: `school_id`, `parent_id` fk users cascade, `student_id` fk users cascade, `relationship`, `status varchar(16) default 'active'`, `invite_id` null fk; `UNIQUE (parent_id, student_id)`; indexes `school_id`, `student_id`.
- `leave_requests`: `school_id`, `student_id`, `requested_by` null fk users, `kind`, `starts_on date`, `ends_on date` (CHECK `starts_on <= ends_on`), `reason text`, `status default 'pending'`, `reviewed_by`, `reviewed_at`, `review_note text`; CHECK status/reviewed consistency; `UNIQUE (id, school_id)`; indexes `school_id`, `student_id`, `(status)`.
- `attachments`: purpose CHECK adds `leave_request`; `leave_request_id uuid null` composite FK `(leave_request_id, school_id)` CASCADE; one-parent and parent-purpose CHECKs widened.
- `announcements`: `school_id`, `audience`, `title varchar(200)`, `body text`, `published_at`, `created_by`; index `(school_id, published_at)`.
- Grants: `guardianships` SELECT/INSERT/UPDATE; `guardian_invites` SELECT/UPDATE; `leave_requests` SELECT/INSERT/UPDATE; `announcements` SELECT.

- [x] **Step 1: Failing Pest tests** (constraints, uniqueness, RLS isolation dataset, api role write limits). **Step 2: Implement.** **Step 3: Full Pest → PASS.**
- [x] **Step 4: Commit** `feat(db): add guardian invite, guardianship, leave request and announcement tables`.

### Task 2: Admin — invite codes, guardianships, announcements, leave requests

**Files:** `app/Enums/{GuardianRelationship,LeaveKind,LeaveStatus,AnnouncementAudience}.php`, `app/Models/{GuardianInvite,Guardianship,LeaveRequest,Announcement}.php`, `app/Guardians/InviteCodes.php`, `app/Announcements/AnnouncementPublisher.php`, Filament school resources `Guardianships` (list, revoke, header action "Terbitkan kode undangan"), `Announcements` (CRUD, publish), `LeaveRequests` (read only); tests `InviteCodesTest`, `AnnouncementPublisherTest`, `GuardianPanelTest`.

- [x] **Step 1: Failing tests** (code format/normalization/hash, one-time display, revoke, publish notifies audience once with one push job, panel pages render and are scoped). **Step 2: Implement.** **Step 3: Pest + Pint → PASS.**
- [x] **Step 4: Commit** `feat(admin): issue parent invite codes and publish announcements`.

### Task 3: API — link a child, list children

**Files:** `services/domain/src/lib.rs` (enums), `services/api/src/guardians.rs` (`child_of`, `effective_student`, `children`), `services/api/src/routes/guardians.rs` (`POST /v1/guardianships`, `GET /v1/me/children`), limiter; `tests/guardians.rs`.

- [x] **Step 1: Failing tests** (valid code links once; wrong/expired/used/revoked/other-school → 400; non-parent 403; relink after revoke; limiter 429; children list). **Step 2: Implement.** **Step 3: Run.** **Step 4: Commit** `feat(api): link children with invite codes`.

### Task 4: API — parent read access and guardian notifications

**Files:** `routes/{academic,attendance,assignments,grades,report_cards}.rs` (`student_id`), `notifications.rs` (`student_and_guardians`), `attendance/notify.rs`, `assignments/notify.rs`, `routes/grades.rs`, `services/worker/src/report_card.rs`; tests `tests/parent_access.rs`, worker test.

- [x] **Step 1: Failing tests** (linked parent reads every endpoint for the child; unlinked/revoked 404; staff/student behaviour unchanged; notifications include active guardians only). **Step 2: Implement.** **Step 3: Run.** **Step 4: Commit** `feat(api): let parents follow their children`.

### Task 5: API — leave requests

**Files:** `routes/leave_requests.rs` (`GET|POST /v1/leave-requests`, `GET /v1/leave-requests/{id}`, `POST /v1/leave-requests/{id}/cancel`, `POST /v1/leave-requests/{id}/review`), `routes/uploads.rs` (purpose), attachment access; `tests/leave_requests.rs`.

- [x] **Step 1: Failing tests.** **Step 2: Implement.** **Step 3: Run.** **Step 4: Commit** `feat(api): submit and review leave requests`.

### Task 6: API — announcements

**Files:** `routes/announcements.rs` (`GET /v1/announcements` cursor, `GET /v1/announcements/{id}`); `tests/announcements.rs`.

- [x] **Step 1–4:** tests (audience filter by roles, other school invisible) → implement → run → commit `feat(api): list announcements`.

### Task 7: Mobile — parent home, link child, child views

- [x] Children API + cubit, link page, parent home with child chips, student screens accept `studentId` (schedule, attendance, assignments, grades, report cards); widget + layout tests; commit `feat(mobile): link children and follow them as a parent`.

### Task 8: Mobile — leave requests and announcements

- [x] Leave list/form (attachments)/detail with review for teachers; announcements list/detail; home entries; widget + layout tests; commit `feat(mobile): leave requests and announcements`.

### Task 9: Docs, E2E, push

- [x] README/CLAUDE.md, plan notes, full test runs, E2E (throwaway DB + RustFS, API + worker native), secret scan, commit `docs: document leave requests, announcements and parent links for M6`, push once, CI.

---

## Implementation notes

- Status `cancelled` was added to `leave_requests.status` (requester cancels while pending); `domain::LeaveStatus::Cancelled` mirrors it.
- Leave visibility is one SQL predicate (`load_visible`) used by list, detail, cancel, review and attachment downloads (`assignments::access::can_download` delegates for `leave_request_id`). Reviewer = school admin or homeroom teacher of the student's class in the active year; others who can see a request get `403`, others `404`.
- Leave limits: 30 days inclusive, start not earlier than 30 days before today in the school's timezone, reason 1–2000 characters, max 5 attachments (`too-many-attachments` checked before the database), all-or-nothing attach (`invalid-attachment`).
- Submitting notifies only the homeroom teacher (not school admins); a review notifies the student and active guardians. Approval does not emit `attendance.recorded` notifications for the records it changes (the `leave.reviewed` notification covers it).
- Announcements list: summary with a 200-character `excerpt`; detail returns the full body and author. Cursor is the last id, ordered by `(published_at, id)`.
- Mobile: student pages take `studentId` (`?anak=` query), parents' assignment view hides files and submit actions; `ParentHome` (chips + `AdaptiveGrid` shortcuts); `LeaveRequestsPage` FAB collapses to an icon at large text on narrow screens (found by the layout test); `AttachmentPurpose.leaveRequest` reuses the M4 upload flow. Notification taps do not deep-link yet (all kinds).
- E2E (throwaway database `edutracer_e2e_m6`, throwaway RustFS with generated credentials, API and worker run natively, seed + invite code + announcements through Laravel in tinker): unlinked parent 404; wrong code 400; student linking 403; parent linked with a lower-case code (201), reuse 400; children list with class; parent read schedule, attendance recap/records, assignments, grades and report cards of the child (200); leave attachment uploaded through the presigned PUT to RustFS, leave submitted (201 pending), 40-day-old start 400 `too-far-in-past`; homeroom teacher saw it with `can_review`, another teacher saw nothing and got 404 on the file; homeroom download returned the same bytes; parent review 403; homeroom approval 200; cancel afterwards 409; yesterday's absent record became `sick` / source `system`; parent got `leave.reviewed` and two `announcement.published`, homeroom got `leave.submitted`; announcements by audience (parent: all + parents, teacher: all + teachers, admin: three). Worker handled the 5 push jobs (log sender), no errors. Database dropped, RustFS container removed (its anonymous `/data` volume was left in place; volumes are not deleted by agents).
