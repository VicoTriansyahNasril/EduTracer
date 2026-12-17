# M5 Nilai & Rapot — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Teachers define grade items (tugas/kuis/UTS/UAS, weight, maximum score) per class subject and term, enter scores for the enrolled students from the mobile app (or import them from a graded M4 assignment), and students see their scores and per-subject weighted averages. School admins create report cards (rapot) per class and term in the Filament panel, add the homeroom note, publish them and download the PDF. The **worker** renders the PDF (snapshot of averages and attendance) and stores it in S3-compatible storage; students are notified when a published report card is ready and download it through a presigned URL.

**Architecture:** One Laravel migration adds `grade_items`, `grades` and `report_cards` (composite FKs with `school_id`, RLS). `app_api` may write grade items and grades (`FOR ALL` school policies, `USING` + `WITH CHECK`) and only read report cards; report cards are written by Laravel (owner role) and the worker. Laravel creates/publishes report cards and queues `report_card.render` outbox jobs in the same transaction. The worker computes the snapshot (weighted averages from `domain::grading`, attendance counts over the term dates), writes it to `report_cards.data`, renders a PDF with a small dependency-free PDF writer, uploads it with a SigV4-presigned PUT (the presigner moves from `api::storage` into a shared `objstore` crate) over `reqwest`, and on the first render of a published card inserts the student notification + one `push.notify` job in the same transaction. The API exposes grade CRUD, bulk score entry, the student's grade view and report-card reads/downloads.

**Tech Stack:** unchanged — PostgreSQL 18, Rust (Axum 0.8, SQLx 0.9, utoipa 6, aws-lc-rs) + `reqwest` (rustls) in the worker, Laravel 13 + Filament 5 (Pest), Flutter 3.47 (flutter_bloc, go_router, dio). Local S3: RustFS.

**Spec:** `docs/superpowers/specs/2026-12-17-edutracer-design.md` (§5.4, §5.6, §6.1 `grade_items`/`grades`/`report_cards`, §6.2, §8 M5)

## Global Constraints

- Migrations owned by Laravel, additive. New tenant tables: `school_id`, `ENABLE ROW LEVEL SECURITY` (not FORCE), grants to `app_api`, school policies — same migration. Composite FKs: `(class_subject_id, school_id) → class_subjects`, `(term_id, school_id) → terms` (adds `UNIQUE (id, school_id)` on `terms`), `(grade_item_id, school_id) → grade_items`, `(class_id, school_id) → classes`, `(assignment_id, school_id) → assignments` with `ON DELETE SET NULL (assignment_id)`.
- CHECK-constrained values mirrored in `services/domain` and PHP enums in the same change:
  - grade item `kind`: `assignment` (Tugas), `quiz` (Kuis), `midterm` (UTS), `final` (UAS)
  - report card `status`: `draft` (Draf), `published` (Terbit)
- Scores are whole numbers `0..=max_score`; `max_score` 1–1000 (default 100); `weight` 1–100 (default 1). Weighted average per subject = `Σ(weight · score / max_score) / Σ weight · 100` over the items the student has a score for, rounded to 2 decimals (`domain::grading`, used by API and worker). Overall average = mean of the subject averages that exist.
- Roles re-read from the database (`current_roles`):
  - manage grade items and scores of a class subject: school admin or its teacher (`class_subjects.teacher_id`);
  - read a class subject's grade items and scores: managers + the class's homeroom teacher;
  - own grades and published report cards: the student; parents: `403`/`404` until M6 (guardianships).
- A grade item's term must belong to the academic year of its class (`400 term-mismatch`); items are created only for active-year classes (`400 inactive-academic-year`).
- Report cards: one per student and term (`UNIQUE (student_id, term_id)`), class = the student's class in that year. Students see only `published` cards. The PDF object key is `{school_id}/report_card/{card_id}/v{version}.pdf` (no user input).
- Outbox: Laravel writes `report_card.render` jobs (`{"report_card_id": …}`) in the transaction that creates/publishes cards. The worker never trusts payload ids across schools: it loads the card by id and uses the card's `school_id` everywhere.
- No credentials in the repo: worker S3 settings from env (`S3_INTERNAL_ENDPOINT` or `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY`, `S3_SECRET_KEY`); admin panel reuses the same names for presigned downloads. Tests use `change-me` placeholders.
- API: `/v1`, RFC 9457 problems, `#[utoipa::path]` everywhere, `contracts/openapi.json` regenerated.
- Mobile: every new screen is safe-area correct and responsive (320x568, notched 390x844 portrait and landscape, 1024x768 tablet, text scale 2.0), uses two columns from ~700 px, and has `*_layout_test.dart` widget tests (`test/support/layout.dart`).
- UI copy Indonesian. Commits: conventional English, **no Co-Authored-By/AI trailers**; commit per task, push once at the end; never force-push. Scan staged diffs for key material before every commit.

## Out of scope (M6+)

Parent views of grades and report cards and parent notifications (M6 guardianships; recipients resolver extended there); homeroom notes entered from the mobile app (admin enters them in the panel); per-school grading scales/predicates (A–E, KKM) and descriptive competencies (Kurikulum Merdeka narrative); decimal scores; grade history/audit beyond `updated_at`; realtime (WebSocket) events from the worker (the worker has no Redis client; the notification row + push are durable and the app reloads its history); deleting old PDF versions from S3 (M7 orphan cleanup); attachment downloads in the panel (only report-card PDFs get a PHP presigner here).

## Decisions

1. **Snapshot computed by the worker, in Rust.** The weighted-average formula lives once in `domain::grading` and is shared by the API (live student view) and the worker (report card). Laravel only creates/publishes rows and shows the stored snapshot (`report_cards.data`), so PHP never re-implements the formula.
2. **Drafts recompute, published cards are frozen.** Rendering a draft (or a card being published, payload `refresh: true`) recomputes the snapshot; re-rendering a published card reuses its stored snapshot. "Kembalikan ke draf" un-publishes for corrections.
3. **Notification after the PDF exists.** The worker notifies the student (`report_card.published`) on the first successful render of a published card (`notified_at` guards duplicates), in the same transaction as the card update, plus one `push.notify` job. No realtime event (decision above).
4. **Minimal PDF writer** (`worker::pdf`, ~200 lines): one or more A4 pages, built-in Helvetica / Helvetica-Bold with WinAnsiEncoding (covers Indonesian text), text and table rules, correct xref. Avoids a large PDF dependency tree; verified by unit tests (structure, offsets, escaping) and by opening the E2E output's header/trailer.
5. **Shared `objstore` crate**: `api::storage` (SigV4 presigner, content-type allowlist, filename helpers) moves into `services/objstore`; `api::storage` re-exports it so API code and tests stay unchanged. The worker presigns a PUT and uploads with `reqwest` (rustls, 30 s timeout). The worker endpoint may differ from the public one (`S3_INTERNAL_ENDPOINT`, e.g. `http://rustfs:9000` inside compose) because the worker, not a phone, connects.
6. **Admin downloads PDFs** through a small PHP SigV4 GET presigner (`App\Storage\S3Presigner`, verified against a vector produced by the Rust implementation) — no AWS SDK.
7. **Import from an assignment**: a grade item may link one assignment of the same class subject (`assignment_id`, unique). Creating it copies `max_score` from the assignment and imports every graded submission's score; `POST /v1/grade-items/{id}/sync` re-imports (overwrites scores of students with graded submissions, keeps others). Deleting the assignment keeps the grade item (link set to NULL).
8. **Score entry is bulk and idempotent** (`PUT /v1/grade-items/{id}/grades` with `[{student_id, score|null}]`; `null` clears). Only changed scores notify the student (`grade.recorded`), one push job per request.
9. Mobile: teachers open **Nilai** (pick class subject + term, list grade items, add/edit, score entry roster); students open **Nilai saya** (term picker, subject cards with average and items) and **Rapot** (published cards, snapshot table, "Unduh PDF"). Wide layouts (≥700 px) use two columns via a shared `AdaptiveGrid` (`lib/core/ui/responsive.dart`).

## Review Focus

1. Teacher of school A creates a grade item on school B's class subject / on a subject they do not teach / with another year's term → `404` / `403` / `400 term-mismatch` → Task 4 tests.
2. Bulk scores for a student not enrolled in the class, or out of range → `400`, nothing written → Task 4 tests.
3. `app_api` writes to grade tables of another school or to `report_cards` at all → rejected by RLS / grants → Task 1 tests.
4. A student reads another student's report card, or a draft → `404`; download of a published card without a PDF → `409 pdf-not-ready` → Task 5 tests.
5. Worker renders using the card's own school; the S3 key never contains user input; the S3 secret is never logged → Task 6 tests.
6. Exactly one notification per published card even if the render job runs twice → Task 6 tests.

---

### Task 1: Grade and report card schema with RLS

**Files:**
- Create: `apps/admin/database/migrations/2026_12_17_000014_create_grades_and_report_cards_tables.php`
- Create: `apps/admin/tests/Support/grades.php`
- Test: `apps/admin/tests/Feature/GradeSchemaTest.php`, `apps/admin/tests/Feature/GradeRowLevelSecurityTest.php`

**Interfaces:**
- `terms`: add `UNIQUE (id, school_id)`.
- `grade_items`: `school_id`, `class_subject_id`, `term_id`, `kind varchar(16)`, `title varchar(200)`, `weight smallint default 1 CHECK 1..100`, `max_score integer default 100 CHECK 1..1000`, `assignment_id uuid null` (partial unique), `created_by` null fk users; composite FKs (CASCADE for class subject/term, SET NULL (assignment_id) for assignment); `UNIQUE (id, school_id)`; indexes `school_id`, `(class_subject_id, term_id)`, `term_id`, `created_by`.
- `grades`: `school_id`, `grade_item_id`, `student_id` fk users cascade, `score integer CHECK >= 0`, `graded_by` null fk users; `UNIQUE (grade_item_id, student_id)`; composite FK CASCADE; indexes `school_id`, `student_id`, `graded_by`.
- `report_cards`: `school_id`, `student_id` fk users cascade, `class_id`, `term_id`, `status varchar(16) default 'draft'`, `homeroom_note text null`, `data jsonb null`, `version integer default 0`, `pdf_key varchar(512) null unique`, `rendered_at`, `render_error text null`, `published_at`, `published_by` null fk users, `notified_at`; CHECK status; CHECK `(status = 'published') = (published_at IS NOT NULL)`; `UNIQUE (student_id, term_id)`; composite FKs to classes and terms CASCADE; indexes `school_id`, `(class_id, term_id)`, `term_id`.
- RLS/grants: `grade_items`, `grades` `SELECT, INSERT, UPDATE, DELETE` (`FOR ALL` policies); `report_cards` `SELECT` only.

- [x] **Step 1: Failing Pest tests:** schema — rejects invalid kinds/statuses/weights/scores, one grade per student and item, one report card per student and term, composite keys block cross-school references, deleting an assignment keeps the grade item and clears the link, published requires published_at; RLS — hides other schools' rows (dataset over the three tables), nothing without tenant, api role writes grade rows for its school, rejects writes for another school, api role cannot write report cards.
- [x] **Step 2: Run** `php artisan test --filter=Grade` → FAIL. **Step 3: Implement.** **Step 4: Run** full Pest → PASS.
- [x] **Step 5: Commit** `feat(db): add grade item, grade and report card tables with rls`.

### Task 2: Admin — grades read only, report cards workflow, PDF download

**Files:**
- Create: `app/Enums/{GradeKind,ReportCardStatus}.php`, `app/Models/{GradeItem,Grade,ReportCard}.php`, `app/ReportCards/ReportCardService.php`, `app/Storage/S3Presigner.php`, `config/objectstore.php`
- Create: `app/Filament/School/Resources/GradeItems/*` (list + view + grades relation manager), `app/Filament/School/Resources/ReportCards/*` (list with "Buat draf rapot" header action, row actions Render ulang / Terbitkan / Kembalikan ke draf / Unduh PDF, bulk Terbitkan, edit homeroom note on drafts, view with snapshot)
- Modify: `app/Models/{School,ClassSubject}.php`
- Test: `tests/Feature/GradePanelTest.php`, `tests/Feature/ReportCardServiceTest.php`, `tests/Unit/S3PresignerTest.php`

**Interfaces:**
- `ReportCardService::createDrafts(School, classId, termId): int` — one draft per enrolled student (existing drafts are re-queued, published cards untouched), one `report_card.render` job per card, same transaction; rejects a class/term of another school or a term outside the class's year.
- `ReportCardService::publish(ReportCard, User)`, `revertToDraft(ReportCard)`, `rerender(ReportCard)`.
- `S3Presigner::fromConfig()?->presignGet(key, filename, ttl): string` (null when unconfigured → action hidden).

- [x] **Step 1: Failing tests:** grade items list own tenant only with counts, view shows scores; report cards page 200/404 per tenant; create drafts per enrolled student + jobs, idempotent, rejects foreign class/term; publish sets fields + refresh job; revert; note editable only on drafts; enum values match domain; presigner matches the Rust vector and hides secrets.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** full Pest + `pint --test` → PASS.
- [x] **Step 5: Commit** `feat(admin): manage report cards and show grades`.

### Task 3: Shared object-store crate and grading domain

**Files:**
- Create: `services/objstore/{Cargo.toml,src/lib.rs,src/s3.rs}` (moved from `services/api/src/storage/`)
- Modify: `services/Cargo.toml` (member), `services/api/Cargo.toml`, `services/api/src/storage/mod.rs` (re-export), `services/domain/src/lib.rs` (`GradeKind`, `ReportCardStatus`, `grading`, `ReportCardRender`, `job_kind::REPORT_CARD_RENDER`)
- Test: moved unit tests; `domain` unit tests for `grading`.

- [x] **Step 1: Failing tests:** `weighted_average` (empty → None, weights, rounding, zero max guarded), `overall_average`, enum round trips; presigner tests keep passing from the new crate.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace` → PASS; fmt/clippy.
- [x] **Step 5: Commit** `refactor(services): share object storage presigning and grading rules`.

### Task 4: API — grade items, score entry, student grades

**Files:**
- Create: `services/api/src/routes/grades.rs`, `services/api/src/grades/{mod.rs,access.rs,notify.rs}`
- Modify: `routes/{mod,v1}.rs`, `realtime.rs` (`kind::GRADE_RECORDED`, `REPORT_CARD_PUBLISHED`), `openapi.rs`, `lib.rs`
- Test: `services/api/tests/grades.rs`

**Interfaces:**
- `GET /v1/grade-items?class_subject_id&term_id` → `[GradeItem { id, class_subject_id, term_id, kind, title, weight, max_score, assignment_id, graded_count, student_count }]` (staff of the class subject).
- `POST /v1/grade-items {class_subject_id, term_id, kind, title, weight?, max_score?, assignment_id?}` → `201 GradeItemDetail { item, can_manage, roster: [GradeEntry { student, score }] }` | `400 term-mismatch | inactive-academic-year | invalid-assignment | bad-request` | `403` | `404` | `409 assignment-already-linked`.
- `GET /v1/grade-items/{id}` → `GradeItemDetail`; `PUT /v1/grade-items/{id} {kind, title, weight?, max_score?}` → `409 score-above-max`; `DELETE` → `204`.
- `PUT /v1/grade-items/{id}/grades {grades: [{student_id, score|null}]}` → `GradeItemDetail` | `400 not-enrolled | score-out-of-range`.
- `POST /v1/grade-items/{id}/sync` → `GradeItemDetail` | `409 not-linked`.
- `GET /v1/me/grades?term_id` (student) → `MyGrades { terms: [Term], term: Term?, subjects: [SubjectGrades { class_subject_id, subject, teacher, average, items: [MyGradeItem] }], average }`.

- [x] **Step 1: Failing tests:** `teacher_creates_items_and_enters_scores_with_notifications`, `create_rejects_foreign_untaught_and_wrong_term`, `scores_for_unenrolled_or_out_of_range_are_rejected_atomically`, `clearing_a_score_and_resaving_same_value_is_silent`, `homeroom_reads_but_cannot_write`, `import_and_sync_from_assignment`, `update_guards_max_score_and_delete_cascades`, `student_sees_own_grades_with_weighted_averages`, `parent_and_other_school_have_no_access`.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS; `just gen-api`; fmt/clippy.
- [x] **Step 5: Commit** `feat(api): add grade items, score entry and student grades`.

### Task 5: API — report cards for students

**Files:**
- Create: `services/api/src/routes/report_cards.rs`
- Modify: `routes/{mod,v1}.rs`, `openapi.rs`
- Test: `services/api/tests/report_cards.rs`

**Interfaces:**
- `GET /v1/report-cards` → `[ReportCard { id, term: Term, class: ClassRef, status, published_at, pdf_ready, summary: ReportCardData? }]` (student: own published).
- `GET /v1/report-cards/{id}` → `ReportCard` | `404`.
- `GET /v1/report-cards/{id}/download` → `PresignedRequest` | `404` | `409 pdf-not-ready` | `503 storage-not-configured`.

- [x] **Step 1: Failing tests:** student lists only own published cards; draft and other student's card 404; download presigns the stored key with a `rapot-…pdf` file name; not rendered → 409; staff/parent → 403 on the list.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS; gen-api; fmt/clippy.
- [x] **Step 5: Commit** `feat(api): let students read and download published report cards`.

### Task 6: Worker — render report cards to PDF

**Files:**
- Create: `services/worker/src/{pdf.rs,report_card.rs,storage.rs}`
- Modify: `services/worker/Cargo.toml` (`objstore`, `reqwest`, `chrono`), `services/worker/src/{lib.rs,outbox.rs,main.rs}`
- Test: unit tests in `pdf.rs`; `services/worker/tests/report_card.rs` (real migrated DB, recording object writer)

**Interfaces:**
- `trait ObjectWriter { async fn put(&self, key, content_type, bytes) -> Result<(), WriteError> }`; `S3Writer` (presigned PUT via reqwest; `WriteError::Transient` on 5xx/timeouts, `Permanent` on 4xx), `DisabledWriter` (permanent).
- `report_card::render(db, writer, payload) -> Outcome`: loads card (missing → Done), snapshot (draft or `refresh`), PDF, upload `v{version+1}`, update card, notify once when published.
- `Ctx` gains `objects: Arc<dyn ObjectWriter>`.

- [x] **Step 1: Failing tests:** pdf — header/trailer/xref offsets, escaping of `()\\`, WinAnsi mapping, multi-page; render — draft snapshot with weighted averages and attendance counts, PDF uploaded under the card's school key, published card notifies once across two runs, frozen snapshot after publish, missing card → Done, storage failure → Retry/Dead and card untouched.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS; fmt/clippy.
- [x] **Step 5: Commit** `feat(worker): render report card pdfs into object storage`.

### Task 7: Mobile — grades and report cards

**Files:**
- Create: `lib/features/grades/data/{grade_models,grades_api}.dart`, `lib/features/grades/presentation/{gradebook_cubit,gradebook_page,grade_item_form_page,grade_entry_cubit,grade_entry_page,my_grades_cubit,my_grades_page,report_cards_page,report_card_page}.dart`
- Modify: `lib/core/ui/responsive.dart` (`AdaptiveGrid`), `app/app.dart`, `app/router.dart`, `home_page.dart`
- Test: `test/features/grades/{grades_api_test,grades_pages_test,grades_layout_test}.dart`, router/home tests

- [x] **Step 1: Failing tests:** models parse; API paths/bodies/error mapping; cubits; pages render, save scores, create items, download PDF; every page on all test devices without overflow, inside the safe area, bottom actions above the home indicator, two columns at ≥700 px; router and home entries.
- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `flutter analyze && flutter test` → PASS; `dart format`.
- [x] **Step 5: Commit** `feat(mobile): enter grades and show grades and report cards`.

### Task 8: Docs, end-to-end verification, push

**Files:** `README.md`, `CLAUDE.md`, `infra/docker-compose.yml` (worker + admin S3 env), this plan

- [x] **Step 1:** Document grades, report cards, worker storage env, permissions, endpoints; milestone status M5 done.
- [x] **Step 2: E2E:** throwaway DB migrated, throwaway RustFS with generated credentials, API and worker run natively; curl: teacher creates items and scores → student sees averages → drafts + publish (tinker/service) → worker renders → student notification → download URL returns a `%PDF` file. Drop the DB, remove the container.
- [x] **Step 3: Commit** `docs: document grades and report cards for M5`; push once; check CI.

---

## Implementation notes

- `notifications::queue` moved out of `assignments/notify.rs` so grades reuse the same user_notifications + one `push.notify` job path; realtime kinds `grade.recorded` and `report_card.published` (the latter only stored, the worker publishes no WebSocket events).
- Unrelated flaky test fixed in its own commit (`api/tests/auth.rs`): the unknown-email login test used a fixed address, so the Redis login limiter counted failures across runs and answered 429 instead of 401; it now uses a random address.
- Worker integration tests insert closed attendance sessions (`status = 'closed'`, `closed_at`) because the schema allows one open session per class subject.
- The PDF shows dates in Indonesian (`13 Juli 2026 s.d. 19 Desember 2026`, `Dibuat oleh EduTracer pada 17 Desember 2026`), added after the E2E showed raw ISO strings. Drafts carry a "DRAF" mark.
- Mobile: `GradesApi` reuses `/v1/me/class-subjects`, `/v1/academic-years/active` (404 → no terms) and `/v1/assignments?class_subject_id=` (assignment picker for import). The report card download opens the presigned URL through `UrlOpener`. `AverageCard` scales its number down at text scale 2.0 on 320 px (overflow found by the layout test).
- `infra/docker-compose.yml`: worker gets `S3_INTERNAL_ENDPOINT=http://s3:9000` and the S3 credentials; admin gets `S3_PUBLIC_ENDPOINT` and credentials for PDF download links. `.env.example` was not touched (agents may not read or write `.env*`); the variables are documented in README/CLAUDE.md.
- E2E (throwaway database, throwaway RustFS with generated credentials, API and worker run natively, admin actions through `ReportCardService` in tinker): teacher created UTS (weight 2) and Kuis (max 50) items, saved scores (200), out-of-range 400, other teacher's subject 403; homeroom teacher read the roster (`can_manage=false`) and got 403 on writes; student average 83.33 then 85.0 after a grade item imported 18/20 from a graded assignment (second link 409); student got `grade.recorded` notifications and 403 on staff lists. Drafts for the class rendered by the worker (`v1.pdf`, not visible to the student); publish with a homeroom note → worker re-rendered, notified once (`report_card.published`); other student 404 on read and download; teacher 403 on the list; download URL returned `application/pdf` with `attachment; filename="rapot-ani-wulandari-semester-ganjil.pdf"`, `%PDF-1.4 … %%EOF`, opened by macOS PDFKit (1 page, expected text). The PHP presigner's URL returned the same bytes from RustFS. Re-render kept one notification. Database dropped, container removed.
