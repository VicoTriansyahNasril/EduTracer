<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * Grades (nilai) and report cards (rapot).
 *
 * - grade_items: a scored component of a class subject in one term (tugas,
 *   kuis, UTS, UAS) with a weight and a maximum score; optionally linked to
 *   one assignment whose graded submissions are imported.
 * - grades: one whole-number score per student and item.
 * - report_cards: one per student and term; written by Laravel (drafts,
 *   publishing, homeroom note) and the worker (snapshot `data`, PDF key).
 *
 * Composite foreign keys carry school_id (no cross-school references). The
 * assignment link uses ON DELETE SET NULL (assignment_id) so deleting the
 * assignment keeps the grade item and its school.
 *
 * app_api writes grade_items and grades under FOR ALL school policies
 * (USING + WITH CHECK) and only reads report_cards.
 *
 * Values mirror services/domain (GradeKind, ReportCardStatus) and app/Enums.
 */
return new class extends Migration
{
    public function up(): void
    {
        DB::statement('ALTER TABLE terms ADD CONSTRAINT terms_id_school_id_unique UNIQUE (id, school_id)');

        Schema::create('grade_items', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('class_subject_id');
            $table->uuid('term_id');
            $table->string('kind', 16);
            $table->string('title', 200);
            $table->smallInteger('weight')->default(1);
            $table->integer('max_score')->default(100);
            $table->uuid('assignment_id')->nullable();
            $table->foreignUuid('created_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampsTz();

            $table->foreign(['class_subject_id', 'school_id'])
                ->references(['id', 'school_id'])->on('class_subjects')->cascadeOnDelete();
            $table->foreign(['term_id', 'school_id'])
                ->references(['id', 'school_id'])->on('terms')->cascadeOnDelete();
            $table->unique(['id', 'school_id']);
            $table->index('school_id');
            $table->index(['class_subject_id', 'term_id']);
            $table->index('term_id');
            $table->index('created_by');
        });

        Schema::create('grades', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('grade_item_id');
            $table->foreignUuid('student_id')->constrained('users')->cascadeOnDelete();
            $table->integer('score');
            $table->foreignUuid('graded_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampsTz();

            $table->foreign(['grade_item_id', 'school_id'])
                ->references(['id', 'school_id'])->on('grade_items')->cascadeOnDelete();
            $table->unique(['grade_item_id', 'student_id']);
            $table->index('school_id');
            $table->index('student_id');
            $table->index('graded_by');
        });

        Schema::create('report_cards', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->foreignUuid('student_id')->constrained('users')->cascadeOnDelete();
            $table->uuid('class_id');
            $table->uuid('term_id');
            $table->string('status', 16)->default('draft');
            $table->text('homeroom_note')->nullable();
            $table->jsonb('data')->nullable();
            $table->integer('version')->default(0);
            $table->string('pdf_key', 512)->nullable()->unique();
            $table->timestampTz('rendered_at')->nullable();
            $table->text('render_error')->nullable();
            $table->timestampTz('published_at')->nullable();
            $table->foreignUuid('published_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampTz('notified_at')->nullable();
            $table->timestampsTz();

            $table->foreign(['class_id', 'school_id'])
                ->references(['id', 'school_id'])->on('classes')->cascadeOnDelete();
            $table->foreign(['term_id', 'school_id'])
                ->references(['id', 'school_id'])->on('terms')->cascadeOnDelete();
            $table->unique(['student_id', 'term_id']);
            $table->index('school_id');
            $table->index(['class_id', 'term_id']);
            $table->index('term_id');
            $table->index('published_by');
        });

        DB::unprepared(<<<'SQL'
            ALTER TABLE grade_items
                ADD CONSTRAINT grade_items_kind_check CHECK (kind IN ('assignment', 'quiz', 'midterm', 'final')),
                ADD CONSTRAINT grade_items_weight_check CHECK (weight BETWEEN 1 AND 100),
                ADD CONSTRAINT grade_items_max_score_check CHECK (max_score BETWEEN 1 AND 1000),
                ADD CONSTRAINT grade_items_assignment_fk FOREIGN KEY (assignment_id, school_id)
                    REFERENCES assignments (id, school_id) ON DELETE SET NULL (assignment_id);
            CREATE UNIQUE INDEX grade_items_assignment_unique ON grade_items (assignment_id)
                WHERE assignment_id IS NOT NULL;

            ALTER TABLE grades
                ADD CONSTRAINT grades_score_check CHECK (score >= 0);

            ALTER TABLE report_cards
                ADD CONSTRAINT report_cards_status_check CHECK (status IN ('draft', 'published')),
                ADD CONSTRAINT report_cards_published_check
                    CHECK ((status = 'published') = (published_at IS NOT NULL)),
                ADD CONSTRAINT report_cards_version_check CHECK (version >= 0);

            ALTER TABLE grade_items ENABLE ROW LEVEL SECURITY;
            ALTER TABLE grades ENABLE ROW LEVEL SECURITY;
            ALTER TABLE report_cards ENABLE ROW LEVEL SECURITY;
            GRANT SELECT, INSERT, UPDATE, DELETE ON grade_items, grades TO app_api;
            GRANT SELECT ON report_cards TO app_api;
            CREATE POLICY api_grade_items_rw ON grade_items FOR ALL TO app_api
                USING (school_id = app_current_school()) WITH CHECK (school_id = app_current_school());
            CREATE POLICY api_grades_rw ON grades FOR ALL TO app_api
                USING (school_id = app_current_school()) WITH CHECK (school_id = app_current_school());
            CREATE POLICY api_report_cards_select ON report_cards FOR SELECT TO app_api
                USING (school_id = app_current_school());
        SQL);
    }

    public function down(): void
    {
        Schema::dropIfExists('report_cards');
        Schema::dropIfExists('grades');
        Schema::dropIfExists('grade_items');
        DB::statement('ALTER TABLE terms DROP CONSTRAINT IF EXISTS terms_id_school_id_unique');
    }
};
