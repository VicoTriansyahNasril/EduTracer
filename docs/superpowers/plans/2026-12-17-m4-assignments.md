# M4 Tugas — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Teachers create assignments (tugas) for a class subject with a due date, a maximum score and file attachments, and grade the submissions with a score and feedback. Students see the assignments of their classes, submit a note plus attachments (resubmitting until graded) and see their grade. Files never pass through the API: the API validates type and size, records the attachment and hands out short-lived **presigned S3 URLs** for upload (PUT) and download (GET). School admins see assignments and submissions read-only in the Filament panel. Also in M4 (owner request): a safe-area and responsive audit of every M1/M2 mobile screen.

**Architecture:** Laravel migrations add `assignments`, `submissions` and `attachments` (composite FKs with `school_id`, RLS `FOR ALL ... USING/WITH CHECK` on `app_current_school()`). The Rust API gets a `storage` module: an `ObjectStore` trait (`presign_put`, `presign_get`) with an S3 SigV4 query-string presigner (path-style, works with AWS S3, RustFS, MinIO, R2) and a `DisabledStore` (no S3 configured → `503 storage-not-configured`). Upload is two-step: `POST /v1/uploads` creates an unattached `attachments` row and returns a presigned PUT whose signature covers `content-type` and `content-length` (the store rejects any other type or size); the client PUTs the bytes straight to S3 and then references the attachment ids when it creates/updates an assignment or submits. Downloads are presigned GETs with `response-content-disposition` (original file name). Grading and new assignments create `user_notifications` + one `push.notify` outbox job in the same transaction and realtime events after commit (M3 machinery).

**Tech Stack:** unchanged — PostgreSQL 18, Rust (Axum 0.8, SQLx 0.9, aws-lc-rs HMAC/SHA-256, utoipa 6), Laravel 13 + Filament 5 (Pest), Flutter 3.47 (flutter_bloc, go_router, dio) + `file_picker`, `url_launcher`. Local S3: RustFS (already in compose).

**Spec:** `docs/superpowers/specs/2026-12-17-edutracer-design.md` (§5.6 File, §6.1 `assignments`/`submissions`, §6.2, §7, §8 M4)

## Global Constraints

- Migrations owned by Laravel, additive. New tenant tables: `school_id`, `ENABLE ROW LEVEL SECURITY` (not FORCE), grants to `app_api`, `FOR ALL` policy with `USING` + `WITH CHECK (school_id = app_current_school())` — same migration.
- Composite FKs: `(class_subject_id, school_id) → class_subjects`, `(assignment_id, school_id) → assignments`, `(submission_id, school_id) → submissions` (all `UNIQUE (id, school_id)` on the parent).
- CHECK-constrained values mirrored in `services/domain` and PHP enums in the same change:
  - submission `status`: `submitted` (Dikumpulkan), `graded` (Dinilai)
  - attachment `purpose`: `assignment` (lampiran guru), `submission` (lampiran siswa)
- Files: the API never receives or stores file bytes. Allowed types: PDF, JPEG, PNG, WebP, HEIC, DOCX, XLSX, PPTX, plain text, ZIP; size 1 B – `UPLOAD_MAX_BYTES` (default 20 MiB); ≤ 10 attachments per assignment or submission. Object key `{school_id}/{purpose}/{attachment_id}` (no user input in keys). Presigned URLs live `UPLOAD_URL_TTL_SECS` (default 900).
- No credentials in the repo: S3 settings come from env (`S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY`, `S3_SECRET_KEY`); tests and docs use `change-me` placeholders.
- Roles re-read from the database (`current_roles`). Who may do what:
  - create on a class subject: school admin or the class subject's teacher;
  - manage an assignment (edit, delete, grade): school admin, the class subject's teacher or the assignment's creator;
  - view as staff (submissions roster, any submission): managers + the class's homeroom teacher;
  - view as student / submit: a student enrolled in the assignment's class;
  - parents: `403 insufficient-role` on lists, `404` on items (guardianships arrive in M6).
- Lists use cursor pagination (`limit` 1–100, default 50, `id < cursor ORDER BY id DESC`).
- API: `/v1`, RFC 9457 problems, `#[utoipa::path]` everywhere, `contracts/openapi.json` regenerated (staleness test).
- Mobile: every new or audited screen is safe-area correct and responsive and has widget tests on a 320x568 phone, a notched 390x844 phone (top 47 / bottom 34), a 1024x768 tablet and text scale 2.0 (plus a notched landscape phone) asserting no overflow and bottom actions above the home indicator (`test/support/layout.dart`).
- UI copy Indonesian. Commits: conventional English, **no Co-Authored-By/AI trailers**; commit per task, push once at the end; never force-push. Scan `git diff --cached` for key material before every commit.

## Out of scope (M5+)

Parent views of assignments (no `guardianships` table yet — M6; parents get `403`/`404` until then); deleting objects from S3 when an assignment/attachment row is deleted and expiring never-attached uploads (needs a worker S3 client — M7 cleanup job; rows are removed, objects become orphans); server-side `HEAD` check that an upload actually happened before it is attached (the signed `content-length`/`content-type` already bind size and type; a missing object only fails its download); virus scanning; downloads from the Filament panel (it shows file names and sizes only, PHP S3 client not added); rubric/decimal scores (whole numbers only); assignment drafts/scheduled publishing; assignment grades feeding report cards (M5 `grade_items`); due-date reminders (needs a scheduler — M7).

## Decisions

1. One `attachments` table for both teacher and student files (`purpose`), with nullable `assignment_id` / `submission_id`; a row is attached to at most one parent and only to a parent matching its purpose (CHECKs). Upload first, attach later: the client never sends bytes to the API.
2. Presigned PUT signs `host;content-length;content-type`: S3 rejects an upload with another size or type than validated, so size limits hold without a server-side check. Presigned GET sets `response-content-disposition: attachment; filename*=UTF-8''…` so downloads keep the original name.
3. SigV4 presigning is implemented in `api::storage::s3` (~150 lines over aws-lc-rs HMAC/SHA-256) instead of pulling `aws-sdk-s3` (large dependency tree, slow builds); correctness is verified end-to-end against RustFS (upload, wrong-size rejection, download).
4. No S3 configured → `DisabledStore`: upload/download endpoints answer `503 storage-not-configured`; everything else works (tests and dev without S3).
5. Scores are whole numbers `0..=max_score`, `max_score` 1–1000 (default 100). Regrading is allowed; lowering `max_score` below an existing score is `409 score-above-max`.
6. Students may resubmit (note + attachments replaced) until the submission is graded (`409 already-graded`). After the due date a submission is accepted and flagged `is_late` when `allow_late` (default `true`), otherwise `409 past-due`.
7. An assignment can be deleted only while it has no submissions (`409 has-submissions`); its attachment rows cascade.
8. New assignment → `assignment.created` notification to every enrolled student; grading → `assignment.graded` to the student (in-app row + one push job + realtime), reusing M3 `notifications::insert` and the outbox.
9. Teachers pick the class subject from `GET /v1/me/class-subjects` (class subjects they teach in the active year; admins: all), not from the weekly schedule (a subject may have no slots).
10. Mobile: file picking and opening downloads sit behind small interfaces (`FilePickerSource`, `UrlOpener`) so widget tests run without plugins; uploads use a Dio without the auth interceptor (presigned URLs must not carry the API bearer token).
11. Audit: `ResponsiveBody` (SafeArea + 720 px column) everywhere; long role lists scroll horizontally; empty/error views scroll; the login form scrolls with the keyboard open. `test/support/layout.dart` gains a landscape phone device and `expectAboveHomeIndicator` / `withKeyboard` helpers.

## Review Focus

1. Teacher of school A creates an assignment on school B's class subject or on a class subject they do not teach → `404` / `403` → Task 4 tests.
2. Attaching someone else's upload, an already attached upload, an upload of the wrong purpose or of another school → `400 invalid-attachment`, nothing written → Task 4 tests.
3. Download URL for an attachment the caller may not see (another student's submission, another school) → `404` → Task 3/4 tests.
4. `app_api` writes for another school rejected by RLS `WITH CHECK` → Task 1 tests.
5. Upload validation: type allowlist, size limit, filename sanitizing; object key never contains user input → Task 3 tests.
6. Presigned URL signs content-type and length; secret never appears in responses → Task 3 unit tests + E2E wrong-size upload rejected by RustFS.
7. Grading writes notification + exactly one outbox job in the same transaction; score range enforced → Task 4 tests.

---

### Task 1: Assignment, submission and attachment schema with RLS

**Files:**
- Create: `apps/admin/database/migrations/2026_12_17_000013_create_assignments_tables.php`
- Modify: `apps/admin/tests/Support/attendance.php` (seed helpers for assignments)
- Test: `apps/admin/tests/Feature/AssignmentSchemaTest.php`, `apps/admin/tests/Feature/AssignmentRowLevelSecurityTest.php`

**Interfaces (all `id uuid pk default uuidv7()`, `timestampsTz`):**
- `assignments`: `school_id`, `class_subject_id`, `title varchar(200)`, `description text null`, `due_at timestamptz`, `max_score integer default 100 CHECK 1..1000`, `allow_late boolean default true`, `created_by uuid null fk users nullOnDelete`; FK `(class_subject_id, school_id) → class_subjects CASCADE`; `UNIQUE (id, school_id)`; indexes `school_id`, `(class_subject_id, due_at)`, `created_by`.
- `submissions`: `school_id`, `assignment_id`, `student_id fk users cascade`, `status varchar(16) default 'submitted'`, `note text null`, `submitted_at timestamptz`, `is_late boolean default false`, `score integer null CHECK >= 0`, `feedback text null`, `graded_by uuid null fk users nullOnDelete`, `graded_at null`; CHECK status; CHECK `(status = 'graded') = (score IS NOT NULL AND graded_at IS NOT NULL)`; FK `(assignment_id, school_id) → assignments CASCADE`; `UNIQUE (assignment_id, student_id)`; `UNIQUE (id, school_id)`; indexes `school_id`, `student_id`, `graded_by`.
- `attachments`: `school_id`, `uploaded_by fk users cascade`, `purpose varchar(16)`, `object_key varchar(512) unique`, `filename varchar(255)`, `content_type varchar(127)`, `size_bytes bigint CHECK > 0`, `assignment_id uuid null`, `submission_id uuid null`; FKs `(assignment_id, school_id) → assignments CASCADE`, `(submission_id, school_id) → submissions CASCADE`; CHECKs purpose, not both parents, parent matches purpose; indexes `school_id`, `assignment_id`, `submission_id`, `(uploaded_by, created_at)`.
- RLS/grants: `assignments` `SELECT, INSERT, UPDATE, DELETE`; `submissions` `SELECT, INSERT, UPDATE`; `attachments` `SELECT, INSERT, UPDATE, DELETE`; `FOR ALL` school policies.

- [x] **Step 1: Failing Pest tests.** Schema: `rejects invalid submission statuses and attachment purposes`, `allows one submission per student and assignment`, `requires a score exactly when graded`, `composite keys block cross-school references`, `attaches a file to at most one parent of its purpose`, `deleting an assignment cascades to submissions and attachments`. RLS (dataset over the three tables): `hides other schools rows`, `nothing without a tenant`, `rejects api role writes for another school`, `api role may write assignment rows for its school`, `api role cannot delete submissions`.
- [x] **Step 2: Run** `php artisan test --filter=Assignment` → FAIL.
- [x] **Step 3: Implement** the migration.
- [x] **Step 4: Run** full Pest → PASS.
- [x] **Step 5: Commit** `feat(db): add assignment, submission and attachment tables with rls`.

### Task 2: Admin — read-only assignments in Filament

**Files:**
- Create: `app/Enums/{SubmissionStatus,AttachmentPurpose}.php`, `app/Models/{Assignment,Submission,Attachment}.php`
- Create: `app/Filament/School/Resources/Assignments/*` (list + view, submissions relation manager, attachments shown in the infolist)
- Modify: `app/Models/School.php` (`assignments`), `app/Models/ClassSubject.php` (`assignments`)
- Test: `tests/Feature/AssignmentPanelTest.php`

**Interfaces:**
- Navigation group "Tugas": **Tugas** (filters class, subject, due range; columns class, subject, title, due, creator, `submissions_count`, `graded_count`); view page with details, teacher attachments (name, type, size) and a "Pengumpulan" relation manager (student, status, submitted at, late, score, feedback, attachment count). No create/edit/delete (tasks are managed in the mobile app).

- [x] **Step 1: Failing tests:** index 200 own tenant / 404 other tenant; lists only own school's assignments with counts; view shows attachments and submissions of the own school; no create/edit routes; enum labels match domain values.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** full Pest + `pint --test` → PASS.
- [x] **Step 5: Commit** `feat(admin): show assignments and submissions read only`.

### Task 3: API — object storage, uploads and downloads

**Files:**
- Create: `services/api/src/storage/{mod.rs,s3.rs}`, `services/api/src/routes/uploads.rs`
- Modify: `config.rs` (`StorageConfig`, `upload_max_bytes`, `upload_url_ttl`), `state.rs` (`storage: Arc<dyn ObjectStore>`), `error.rs` (`Unavailable(&'static str)` → 503), `services/domain/src/lib.rs` (`AttachmentPurpose`, `SubmissionStatus`), `routes/{mod,v1}.rs`, `openapi.rs`, `tests/common/mod.rs` (S3 test config)
- Test: unit tests in `storage/s3.rs` and `storage/mod.rs`; `services/api/tests/uploads.rs`

**Interfaces:**
- `trait ObjectStore: Send + Sync { fn presign_put(&self, key, content_type, size, ttl) -> Result<Presigned, StorageError>; fn presign_get(&self, key, filename, ttl) -> Result<Presigned, StorageError>; }`; `Presigned { method, url, headers: BTreeMap<String,String>, expires_at }`.
- `S3Presigner::new(S3Config { endpoint, region, bucket, access_key, secret_key })` — path-style SigV4 query auth, `UNSIGNED-PAYLOAD`.
- `POST /v1/uploads {purpose, filename, content_type, size_bytes}` → `201 UploadTicket { attachment: Attachment, upload: PresignedRequest }` | `400 unsupported-file-type | file-too-large | invalid-filename` | `403 insufficient-role` (assignment: admin/teacher; submission: student) | `503 storage-not-configured`.
- `GET /v1/attachments/{id}/download` → `PresignedRequest` | `404` (not visible) | `503`.
- `Attachment { id, purpose, filename, content_type, size_bytes, created_at }`.

- [x] **Step 1: Failing tests:** unit — canonical request/query encoding, signed headers include content-type/length, URL has no secret, expiry, content-disposition encoding, filename sanitizing, content-type allowlist; integration — `teacher_gets_presigned_put_for_assignment_file`, `student_cannot_upload_assignment_files`, `upload_rejects_bad_type_size_and_name`, `uploads_need_configured_storage` (503), `uploader_can_download_unattached_file_others_cannot`.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** with DB env → PASS; fmt/clippy.
- [x] **Step 5: Commit** `feat(api): presign s3 uploads and downloads for attachments`.

### Task 4: API — assignments, submissions and grading

**Files:**
- Create: `services/api/src/routes/assignments.rs`, `services/api/src/assignments/{mod.rs,notify.rs}`
- Modify: `routes/{mod,v1}.rs`, `routes/uploads.rs` (download visibility through assignments), `realtime.rs` (`kind::ASSIGNMENT_*`), `openapi.rs`, `contracts/openapi.json`
- Test: `services/api/tests/assignments.rs`

**Interfaces:**
- `GET /v1/me/class-subjects` → `[TeachingItem { id, class: ClassRef, subject: SubjectRef }]` (active year; teacher: taught, admin: all; others 403).
- `POST /v1/assignments {class_subject_id, title, description?, due_at, max_score?, allow_late?, attachment_ids?}` → `201 AssignmentDetail` | `400 due-in-past | invalid-attachment | too-many-attachments | bad-request` | `403` | `404`.
- `GET /v1/assignments?class_subject_id&limit&cursor` → `AssignmentPage { items: [AssignmentSummary], next_cursor }`; summary carries `submitted_count`/`graded_count`/`student_count` for staff and `my_submission: SubmissionBrief?` for students.
- `GET /v1/assignments/{id}` → `AssignmentDetail { assignment, attachments, can_manage, my_submission: Submission? }`.
- `PUT /v1/assignments/{id}` (same body minus `class_subject_id`; `attachment_ids` replaces the set) → `AssignmentDetail` | `409 score-above-max`.
- `DELETE /v1/assignments/{id}` → `204` | `409 has-submissions`.
- `PUT /v1/assignments/{id}/submission {note?, attachment_ids}` (student) → `201|200 Submission` | `403 not-enrolled` | `409 already-graded | past-due` | `400 empty-submission`.
- `GET /v1/assignments/{id}/submissions` (staff) → `[SubmissionRosterEntry { student, submission: Submission? }]`.
- `GET /v1/submissions/{id}` → `Submission { id, assignment_id, student, status, note, submitted_at, is_late, score, feedback, graded_at, graded_by, attachments }`.
- `PUT /v1/submissions/{id}/grade {score, feedback?}` → `Submission` | `400 score-out-of-range`.

- [x] **Step 1: Failing tests:** `teacher_lists_own_class_subjects`, `teacher_creates_assignment_with_attachment_and_students_are_notified`, `create_on_other_school_class_subject_is_not_found`, `teacher_cannot_create_for_untaught_subject`, `foreign_or_attached_uploads_are_rejected`, `student_lists_and_reads_class_assignments_only`, `parent_has_no_access_yet`, `student_submits_and_resubmits_until_graded`, `late_submission_flags_or_rejects`, `unenrolled_student_cannot_submit`, `teacher_sees_roster_and_grades_with_notification`, `score_must_be_within_range`, `homeroom_can_view_but_not_grade`, `download_visibility_follows_assignment_access`, `update_replaces_attachments_and_guards_max_score`, `delete_only_without_submissions`.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS; `just gen-api`; fmt/clippy.
- [x] **Step 5: Commit** `feat(api): add assignments, submissions and grading`.

### Task 5: Mobile — assignments for teachers and students

**Files:**
- Create: `lib/features/assignments/data/{assignment_models,assignments_api,file_transfer}.dart`
- Create: `lib/features/assignments/presentation/{assignments_cubit,assignments_page,assignment_detail_cubit,assignment_detail_page,assignment_form_page,submission_form_page,submissions_page,grade_sheet,attachment_tile}.dart`
- Modify: `pubspec.yaml` (`file_picker`, `url_launcher`), `app/app.dart`, `app/router.dart`, `home_page.dart`
- Test: `test/features/assignments/*`, router/home tests

**Interfaces:**
- Models: `Assignment`, `AssignmentSummary`, `AssignmentDetail`, `Submission`, `SubmissionStatus` (Dikumpulkan/Dinilai), `Attachment`, `PresignedRequest`, `TeachingItem`; student state label Belum dikumpulkan / Dikumpulkan / Terlambat / Dinilai.
- `AssignmentsApi`: `myClassSubjects`, `list`, `detail`, `create`, `update`, `delete`, `submit`, `submissions`, `submission`, `grade`, `createUpload`, `downloadUrl`; failures → `AssignmentFailure`.
- `FileTransfer`: `upload(PresignedRequest, PickedFile)` with a plain Dio (no bearer); `FilePickerSource.pick()` → `PickedFile { name, size, contentType, bytes }`; `UrlOpener.open(Uri)`.
- Screens: list (teacher: FAB "Buat tugas"; student: status chips), detail (attachments open via presigned GET; student: submit/resubmit or grade card; teacher: "Lihat pengumpulan", edit, delete), form (class subject select, title, description, due date+time, max score, attachments), submission form (note + files), submissions roster + grade sheet (score, feedback).
- Home: teacher "Tugas", student "Tugas saya".

- [x] **Step 1: Failing tests:** models parse; API paths/bodies and error mapping; upload sends signed headers without Authorization; cubits; pages render, submit, grade; every page on all test devices without overflow and with bottom actions above the home indicator; router builds routes; home shows entries.
- [x] **Step 2: Run** `flutter test` → FAIL. **Step 3: Implement.** **Step 4: Run** `flutter analyze && flutter test` → PASS; `dart format`.
- [x] **Step 5: Commit** `feat(mobile): create, submit and grade assignments with attachments`.

### Task 6: Mobile — safe-area and responsive audit of M1/M2 screens

**Files:**
- Modify: `lib/features/auth/presentation/{login_page,school_picker_page,splash_page}.dart`, `lib/features/home/presentation/home_page.dart`, `lib/features/schedule/presentation/schedule_page.dart`, `test/support/layout.dart`
- Test: `test/features/auth/auth_layout_test.dart`, `test/features/home/home_layout_test.dart`, `test/features/schedule/schedule_layout_test.dart`

- [x] **Step 1: Failing tests:** each screen (login with/without keyboard and error notice and offline status, school picker with long names, splash, home per role and with four roles, schedule loaded/empty/error/no year) on every test device: no overflow, content inside the safe area, bottom-most action above the home indicator, login submit reachable with the keyboard open.
- [x] **Step 2: Run** → FAIL. **Step 3: Fix** the screens. **Step 4: Run** `flutter analyze && flutter test` → PASS.
- [x] **Step 5: Commit** `fix(mobile): make login, school picker, home and schedule safe-area aware and responsive`.

### Task 7: Docs, end-to-end verification, push

**Files:** `README.md`, `CLAUDE.md`, `infra/docker-compose.yml` (api S3 env), `justfile` (`s3-bucket`), this plan

- [x] **Step 1:** Document assignments, storage config, upload flow, permissions, endpoints; milestone status M4 done.
- [x] **Step 2: E2E:** throwaway DB migrated, throwaway RustFS with generated credentials, API run natively; curl: teacher login → presign upload → PUT to S3 → create assignment → student presign + upload → submit → teacher roster → grade → student sees score and notification; wrong-size PUT rejected by S3; download URL returns the bytes. Drop the DB, remove the RustFS container.
- [x] **Step 3: Commit** `docs: document assignments for M4`; push once; check CI.

---

## Implementation notes

- Submitting as a student not enrolled in the class is `404` (the assignment is not visible); staff calling the submit endpoint get `403 insufficient-role`.
- `asApiUser` moved from the attendance RLS test into `tests/Support/attendance.php` so the assignment RLS tests share it; assignment row builders live in `tests/Support/assignments.php`.
- The layout helpers (`expectAboveHomeIndicator`, `expectInsideSafeArea`, `withKeyboard`) and the notched landscape device (844x390, left/right inset 47, bottom 21) were added in the Task 5 commit, because the assignment screens needed them first; Task 6 reused them.
- Audit findings fixed in Task 6: login offline status row overflowed at 320 px with text scale 2.0 (now a `Wrap`); school picker ignored landscape side insets and its list ran under the home indicator; home role switcher overflowed with four roles (now scrolls horizontally) and the page ignored side insets; schedule tab bar sat under landscape side insets and its error/empty views overflowed at text scale 2.0 (now scrollable). Splash needed no change.
- The grade sheet keeps its fields scrollable and the save button outside the scroll view inside `SafeArea`, padded by `viewInsets` for the keyboard.
- E2E (throwaway database, throwaway RustFS with generated credentials, API run natively): teacher upload → PUT to S3 200; wrong-size and wrong-content-type PUTs rejected by RustFS with 403; assignment created with attachment; student download returned the original bytes with `Content-Disposition: attachment; filename="soal.txt"`; student upload + submit 201 (not late); another student's download of that file 404; teacher roster and download; grade 92/100; resubmit after grading 409; student saw score, feedback and both notifications (`assignment.created`, `assignment.graded`). Database dropped and container removed afterwards.
- `infra/docker-compose.yml` gives the api container `S3_ENDPOINT=${S3_PUBLIC_ENDPOINT:-http://localhost:9100}` because presigned URLs are opened by clients; `just s3-bucket` creates the bucket with `curl --aws-sigv4`.

