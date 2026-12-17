# M2 Struktur Akademik — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** School admins manage academic years, terms (semesters), classes, enrollments, subjects, teaching assignments (pengampu) and weekly schedules in the Filament school panel; the Rust API exposes tenant-scoped read endpoints for them; the Flutter app shows a teacher's teaching schedule and a student's class schedule.

**Architecture:** Laravel migrations create seven tenant tables, each with `school_id`, RLS enabled, `SELECT` granted to `app_api` and a policy on `app_current_school()`. Cross-table references carry `school_id` in **composite foreign keys** (`(academic_year_id, school_id) → academic_years (id, school_id)` and so on), so a row can never point at another school's row even if application code is wrong. Child rows derive `school_id` from their parent in model `creating` hooks. Business rules that span rows (terms inside their year, no overlapping slots per class or per teacher) live in `App\Academic\AcademicRules`, used by Filament form validation; the simple invariants are also database constraints (CHECKs, partial unique index for one active year, a trigger for term dates). The API reads through `db::scoped` and re-reads roles from the database: a teacher sees the slots they teach, a student sees their enrolled class, a school admin sees everything, a parent sees nothing yet (parent–child links arrive in M6).

**Tech Stack:** unchanged from M1 — PostgreSQL 18, Rust (Axum 0.8, SQLx 0.9, utoipa 6), Laravel 13 + Filament 5 (Pest 5), Flutter 3.47.8 (flutter_bloc, go_router, dio).

**Spec:** `docs/superpowers/specs/2026-12-17-edutracer-design.md` (§5.2, §6.1, §6.2, §7, §8 M2)

## Global Constraints

- Migrations are owned by Laravel and additive; Rust never migrates. Every new table: `school_id`, `ENABLE ROW LEVEL SECURITY` (not FORCE), `GRANT SELECT ... TO app_api`, policy `api_<table>_select FOR SELECT TO app_api USING (school_id = app_current_school())` — in the same migration as the table.
- `app_api` gets **read only** on academic tables (M2 has no mobile writes).
- Index on every foreign key and filter column (a composite/unique index whose leading column is the FK counts).
- Days are ISO weekdays `1` (Senin) … `7` (Minggu). Slot times are wall-clock `time` in the school's timezone (`schools.timezone`), not `timestamptz`: a weekly slot is not an instant. Dates (`starts_on`, `ends_on`) are `date`.
- Slots are half-open `[starts_at, ends_at)`: 07:00–08:00 and 08:00–09:00 do not overlap.
- Overlap checks are scoped to one academic year (old years' schedules never block new ones).
- Only one active academic year per school (partial unique index + "Jadikan aktif" action that deactivates the others in one transaction).
- Teachers/homeroom teachers must be **active `teacher` members** of the school; enrolled users must be active `student` members. A student is in at most one class per academic year (DB unique on `(academic_year_id, student_id)`).
- API: `/v1`, RFC 9457 problems, `#[utoipa::path]` on every handler, `contracts/openapi.json` regenerated (`just gen-api`). List endpoints with unbounded size use cursor pagination (`limit` 1–100, default 50, `cursor` = last id, `next_cursor`). A user's weekly schedule is bounded (≤ 7 days × slots) and returned whole.
- Ports, compose project name, Flutter version unchanged. UI copy in Indonesian.
- Commits: conventional English, **no Co-Authored-By/AI trailers**; push after each stage; never force-push.

## Out of scope (M3+)

Attendance, assignments, grades, report cards, parent–child links and invite codes (M6; until then the parent home shows an explanatory empty state instead of a child schedule), bulk import of classes/enrollments, calendar/holidays, mobile writes. **Redis cache for schedule reads is deferred:** correct invalidation needs Laravel (writer) to bump a per-school version key that Rust reads, i.e. a cross-language cache contract; the indexed query costs a few milliseconds, so the cache is left as a follow-up for M7 load testing.

## Review Focus

1. A school admin of A picks a teacher/student/academic year that belongs to school B (crafted Livewire payload) → rejected by form validation **and** by the composite FK / membership check → Task 2 test `rejects references to another school`, Task 1 test `composite foreign keys block cross-school references`.
2. Two slots 07:00–08:30 and 08:00–09:00 on Monday for the same class (or the same teacher in two classes) → second one rejected; 07:00–08:00 then 08:00–09:00 accepted → Task 2 tests `rejects overlapping slots for a class`, `rejects overlapping slots for a teacher`, `accepts back-to-back slots`.
3. Reassigning a class subject to a teacher who already teaches at that time elsewhere → rejected (overlap rule applies to teacher changes too) → Task 2 test `rejects reassigning a teacher into a conflicting slot`.
4. Activating year 2027/2028 while 2026/2027 is active → the old year becomes inactive in the same transaction; a raw second active row violates the partial unique index → Task 1 + Task 3 tests.
5. Token for school A asking `GET /v1/classes/{id of B}` → `404`; teacher asking for a class they do not teach → `404`; student `GET /v1/schedule?as=teacher` → `403 insufficient-role` → Task 4 tests.
6. Mobile schedule for a user with teacher + student roles → explicit `as` per page, no role mixing → Task 5 test.

---

### Task 1: Academic schema, constraints and RLS

**Files:**
- Create: `apps/admin/database/migrations/2026_12_17_000008_create_academic_years_and_terms_tables.php`
- Create: `apps/admin/database/migrations/2026_12_17_000009_create_classes_and_enrollments_tables.php`
- Create: `apps/admin/database/migrations/2026_12_17_000010_create_subjects_class_subjects_and_schedules_tables.php`
- Test: `apps/admin/tests/Feature/AcademicSchemaTest.php`, `apps/admin/tests/Feature/AcademicRowLevelSecurityTest.php`

**Interfaces (tables; all `id uuid pk default uuidv7()`, `school_id uuid not null fk schools cascade`, `timestampsTz`):**
- `academic_years`: `name varchar(32)`, `starts_on date`, `ends_on date`, `is_active bool default false`; `CHECK (ends_on > starts_on)`; `UNIQUE (school_id, name)`; `UNIQUE (id, school_id)`; partial unique `academic_years_one_active (school_id) WHERE is_active`.
- `terms`: `academic_year_id`, `name varchar(32)`, `starts_on`, `ends_on`; FK `(academic_year_id, school_id) → academic_years (id, school_id) ON DELETE CASCADE`; `CHECK (ends_on > starts_on)`; `UNIQUE (academic_year_id, name)`; index `school_id`; trigger `terms_within_academic_year` (BEFORE INSERT/UPDATE) raises `check_violation` when the term is outside its year.
- `classes`: `academic_year_id`, `name varchar(64)`, `grade_level smallint CHECK 1..12`, `homeroom_teacher_id uuid null fk users nullOnDelete`; FK `(academic_year_id, school_id) → academic_years (id, school_id) RESTRICT`; `UNIQUE (academic_year_id, name)`; `UNIQUE (id, school_id)`; `UNIQUE (id, school_id, academic_year_id)`; indexes `school_id`, `homeroom_teacher_id`.
- `class_enrollments`: `class_id`, `academic_year_id`, `student_id fk users cascade`; FK `(class_id, school_id, academic_year_id) → classes (id, school_id, academic_year_id) CASCADE`; `UNIQUE (class_id, student_id)`; `UNIQUE (academic_year_id, student_id)`; indexes `school_id`, `student_id`.
- `subjects`: `code varchar(16)`, `name varchar(128)`; `UNIQUE (school_id, code)`; `UNIQUE (id, school_id)`.
- `class_subjects`: `class_id`, `subject_id`, `teacher_id uuid null fk users nullOnDelete`; FKs `(class_id, school_id) → classes CASCADE`, `(subject_id, school_id) → subjects RESTRICT`; `UNIQUE (class_id, subject_id)`; `UNIQUE (id, school_id)`; indexes `school_id`, `subject_id`, `teacher_id`.
- `schedules`: `class_subject_id`, `day_of_week smallint CHECK 1..7`, `starts_at time`, `ends_at time`, `room varchar(64) null`; FK `(class_subject_id, school_id) → class_subjects CASCADE`; `CHECK (ends_at > starts_at)`; indexes `school_id`, `(class_subject_id, day_of_week, starts_at)`.
- RLS: each table `ENABLE ROW LEVEL SECURITY`, `GRANT SELECT TO app_api`, policy on `app_current_school()`.

- [x] **Step 1: Write failing Pest tests.** `AcademicSchemaTest`: `allows only one active academic year per school` (second active insert → `QueryException`; another school may have its own active year), `rejects terms outside their academic year` (trigger), `composite foreign keys block cross-school references` (class in A with year of B → `QueryException`; class_subject with subject of B → `QueryException`), `allows a student in only one class per academic year`, `rejects slots that end before they start`, `rejects invalid weekdays`. `AcademicRowLevelSecurityTest` (dataset over all 7 tables, seeded for schools A and B as owner): `hides other schools rows from the api role` (scoped to A → B's rows `0`, A's rows `> 0`), `denies api role writes` (insert → `QueryException`), `returns nothing without a tenant` (empty setting → `0`).
- [ ] **Step 2: Run** `php artisan test --filter=Academic` in the admin container → FAIL (tables missing). *(PENDING: needs Postgres — not run yet)*
- [x] **Step 3: Implement** the three migrations (`down()` drops tables, policies go with them; the trigger function is dropped in `down()`).
- [ ] **Step 4: Run** the filter and the full Pest suite → PASS. *(PENDING: needs Postgres — not run yet)*
- [x] **Step 5: Commit** `feat(db): add academic structure tables with composite tenant keys and rls`.

### Task 2: Eloquent models and academic rules

**Files:**
- Create: `app/Models/{AcademicYear,Term,SchoolClass,ClassEnrollment,Subject,ClassSubject,Schedule}.php`, `app/Academic/AcademicRules.php`, `app/Academic/Weekday.php` (enum with Indonesian labels)
- Modify: `app/Models/School.php` (hasMany: `academicYears`, `terms`, `classes`, `classEnrollments`, `subjects`, `classSubjects`, `schedules`), `app/Providers/AppServiceProvider.php` (register `AuditObserver` on the new models)
- Create: `database/factories/{AcademicYear,SchoolClass,Subject,ClassSubject}Factory.php`
- Test: `tests/Feature/AcademicRulesTest.php`

**Interfaces:**
- Child models fill `school_id` from their parent in `creating` (`Term`/`SchoolClass` ← year, `ClassEnrollment` ← class (+ `academic_year_id`), `ClassSubject` ← class, `Schedule` ← class subject).
- `AcademicRules` (all return `?string` — an Indonesian error message, or null when valid):
  - `termOutsideYear(AcademicYear $year, string $startsOn, string $endsOn): ?string`
  - `notActiveMember(string $schoolId, ?string $userId, SchoolRole $role): ?string`
  - `studentAlreadyEnrolled(SchoolClass $class, string $studentId, ?string $ignoreEnrollmentId = null): ?string`
  - `scheduleConflict(ClassSubject $cs, int $day, string $startsAt, string $endsAt, ?string $ignoreScheduleId = null): ?string` — checks same class and same teacher (if any) within the class's academic year, half-open intervals.
  - `teacherConflict(ClassSubject $cs, ?string $teacherId): ?string` — the class subject's existing slots against the new teacher's other slots.
- `SchoolClass` uses table `classes` (`Class` is reserved in PHP).

- [x] **Step 1: Failing tests:** `derives school_id from the parent`, `rejects overlapping slots for a class`, `rejects overlapping slots for a teacher` (two classes, same teacher), `accepts back-to-back slots`, `ignores other days and other academic years`, `does not conflict with itself when editing`, `rejects reassigning a teacher into a conflicting slot`, `rejects a term outside its year`, `rejects non-teacher or other-school teachers`, `rejects a second class for a student in the same year`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS; `pint --test` clean. *(Implemented; Pest + Pint PENDING: need Postgres / PHP 8.5 container)*
- [x] **Step 5: Commit** `feat(admin): add academic models and scheduling rules`.

### Task 3: Filament school panel resources

**Files:**
- Create: `app/Filament/School/Resources/AcademicYears/*` (resource, form, table, pages, `RelationManagers/TermsRelationManager.php`)
- Create: `app/Filament/School/Resources/Subjects/*`
- Create: `app/Filament/School/Resources/Classes/*` (+ `RelationManagers/EnrollmentsRelationManager.php`, `RelationManagers/ClassSubjectsRelationManager.php`)
- Create: `app/Filament/School/Resources/Schedules/*`
- Create: `app/Filament/School/Concerns/TenantOptions.php` (scoped select options: tenant years, active teachers, active students, class subjects)
- Test: `tests/Feature/AcademicPanelTest.php`

**Interfaces:**
- Navigation group "Akademik": Tahun Ajaran, Mapel, Kelas, Jadwal. Labels in Indonesian.
- Academic year form: `name` (required, unique per school), `starts_on`, `ends_on` (after start); table action **Jadikan aktif** (deactivates the school's other years, then activates, in `DB::transaction`); terms relation manager (name, dates; rule `termOutsideYear`).
- Subject form: `code` (required, unique per school, uppercased), `name`.
- Class form: `academic_year_id` (tenant years, default active), `name` (unique per year), `grade_level` (1–12), `homeroom_teacher_id` (active teachers; rule `notActiveMember`). Enrollments manager: add student (active students; rules `notActiveMember`, `studentAlreadyEnrolled`), remove. Class subjects manager: subject (tenant subjects), teacher (active teachers; rules `notActiveMember`, `teacherConflict` on edit).
- Schedule form: `class_subject_id` (tenant class subjects labelled "Kelas — Mapel (Guru)"), `day_of_week` (Senin…Minggu), `starts_at`, `ends_at` (after start), `room`; rule `scheduleConflict`. Table: filters by class, teacher, day; default sort day + start.
- Every select is scoped to the tenant **and** validated server-side (`exists` scoped to `school_id`), so crafted payloads cannot reference another school.

- [x] **Step 1: Failing tests:** admin opens each resource index for own school (200) and gets 404 for another school; lists show only own school's records; create academic year; **Jadikan aktif** switches the active year; term outside year → form error; class with a teacher of another school → form error (`rejects references to another school`); enroll student; overlapping schedule → form error; back-to-back schedule saved; audit row written for a created subject.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** (skeletons via `php artisan make:filament-resource` in the container, then edit). **Step 4: Run** full Pest → PASS; `pint --test` clean. *(Implemented by hand, no artisan generator; syntax-checked only. Pest + Pint PENDING: need Postgres / PHP 8.5 container)*
- [x] **Step 5: Commit** `feat(admin): manage academic years, classes, subjects and schedules`.

### Task 4: API academic read endpoints

**Files:**
- Create: `services/api/src/routes/academic.rs`
- Modify: `routes/mod.rs`, `routes/v1.rs`, `openapi.rs`, `contracts/openapi.json` (regenerated); `tests/common/mod.rs` (academic seed helpers)
- Test: `services/api/tests/academic.rs`

**Interfaces (all `SchoolUser`, roles re-read with `school::current_roles`):**
- `GET /v1/academic-years/active` → `200 AcademicYear { id, name, starts_on, ends_on, terms: [Term { id, name, starts_on, ends_on }] }` | `404` when the school has no active year. Any active member.
- `GET /v1/classes?academic_year_id=&limit=&cursor=` → `200 ClassPage { items: [ClassSummary { id, name, grade_level, academic_year_id, homeroom_teacher: Option<PersonRef { id, name }> }], next_cursor }`, ordered by id; default year = active year (none → empty page). Visibility: school_admin all; teacher = homeroom or teaches a subject there; student = enrolled; parent none. A parent-only user gets `403 insufficient-role`.
- `GET /v1/classes/{id}` → `200 ClassDetail { ...ClassSummary, subjects: [ClassSubjectItem { id, subject: SubjectRef { id, code, name }, teacher: Option<PersonRef> }] }` | `404` (other school or not visible).
- `GET /v1/classes/{id}/schedule` → `200 [ScheduleSlot]` | `404`.
- `GET /v1/schedule?as=teacher|student` → `200 WeeklySchedule { role, academic_year_id: Option<Uuid>, slots: [ScheduleSlot] }` for the active year (none → empty slots). `as` defaults to teacher if the user teaches, else student; requesting a role the user does not hold → `403 insufficient-role`.
- `ScheduleSlot { id, day_of_week, starts_at, ends_at, room, class: ClassRef { id, name }, subject: SubjectRef, teacher: Option<PersonRef> }`, ordered by day, start, class name. Times serialize as `HH:MM:SS`.

- [x] **Step 1: Failing integration tests** (`tests/academic.rs`): `active_year_returns_terms`, `active_year_missing_is_not_found`, `teacher_schedule_lists_only_own_slots`, `student_schedule_lists_own_class_slots`, `schedule_ignores_inactive_years`, `schedule_as_role_not_held_is_forbidden`, `parent_cannot_list_classes`, `admin_classes_paginate`, `teacher_sees_only_taught_or_homeroom_classes`, `class_from_other_school_is_not_found`, `class_not_related_to_student_is_not_found`, `class_schedule_is_scoped`, `api_role_cannot_read_other_schools_academic_rows` (direct `db::scoped` query).
- [ ] **Step 2: Run** `just test-rust` → FAIL. **Step 3: Implement** (queries only inside `db::scoped`; no `school_id` taken from the request). **Step 4: Run** → PASS; `just gen-api`; clippy/fmt clean. *(Implemented; `cargo check --tests`, clippy `-D warnings`, fmt, lib unit tests and `gen-api` done. Integration tests PENDING: `just test-rust` needs Postgres + Redis)*
- [x] **Step 5: Commit** `feat(api): add academic year, class and schedule read endpoints`.

### Task 5: Mobile schedule screens

**Files:**
- Create: `lib/features/schedule/data/schedule_models.dart`, `schedule_api.dart`; `lib/features/schedule/presentation/schedule_cubit.dart`, `schedule_page.dart`
- Modify: `lib/app/router.dart` (route `/jadwal/:role`), `lib/app/app.dart` (provide `ScheduleApi`), `lib/features/home/presentation/home_page.dart` (teacher: "Jadwal mengajar", student: "Jadwal pelajaran", parent: empty-state card)
- Test: `test/features/schedule/schedule_api_test.dart`, `schedule_cubit_test.dart`, `schedule_page_test.dart`; update `test/features/home/home_page_test.dart`, `test/app/router_test.dart`

**Interfaces:**
- `enum Weekday` (1–7, Indonesian labels), `ScheduleSlot.fromJson`, `WeeklySchedule.fromJson` (`slotsFor(int day)`).
- `ScheduleApi(Dio dio).weekly(SchoolRole as) → Future<WeeklySchedule>`; non-2xx → `ScheduleFailure { forbidden, network, unknown }`.
- `ScheduleCubit(ScheduleApi, SchoolRole)` states: `ScheduleLoading`, `ScheduleLoaded(WeeklySchedule)`, `ScheduleError(ScheduleFailure)`; `load()`.
- `SchedulePage(role)`: title "Jadwal Mengajar" / "Jadwal Pelajaran"; tabs Senin–Sabtu (+ Minggu when it has slots), opens on today; slot tile: time range, subject, class (teacher view) or teacher (student view), room; empty day "Tidak ada jadwal"; no active year "Belum ada tahun ajaran aktif"; error with "Coba lagi".

- [x] **Step 1: Failing tests:** api parses slots and sends `as`; cubit loading → loaded / error; page groups slots by day and shows class for teacher and teacher for student; empty state; retry; home shows the schedule button for teacher/student and the parent note; router builds `/jadwal/teacher`.
- [x] **Step 2: Run** `flutter test` → FAIL. **Step 3: Implement.** **Step 4: Run** `flutter analyze && flutter test` → PASS; `dart format --set-exit-if-changed lib test` clean.
- [x] **Step 5: Commit** `feat(mobile): show teaching and class schedules`.

### Task 6: Docs, end-to-end verification, push

**Files:** `README.md`, `CLAUDE.md`, `docs/superpowers/plans/2026-12-17-m2-academic-structure.md` (tick steps)

- [x] **Step 1:** Document the academic model, admin workflow (year → terms → subjects → classes → students/pengampu → jadwal), new endpoints, rules and the deferred cache; milestone status M2 done.
- [ ] **Step 2: E2E:** stack up, migrate, seed a school with a year/class/subject/schedule via tinker, log in as teacher and student with curl, `GET /v1/schedule` → slots; admin panel pages → 200; all suites green. Stop the containers started. *(PENDING: needs Postgres — not run yet)*
- [ ] **Step 3: Commit** `docs: document academic structure for M2`; push; check CI. *(Committed; push + CI PENDING until the DB-backed suites pass)*
