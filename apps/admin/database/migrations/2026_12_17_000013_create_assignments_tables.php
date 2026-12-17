<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * Assignments (tugas): created by teachers for a class subject, submitted by
 * students, graded by teachers. Files live in S3-compatible storage; the
 * attachments table only stores the object key and the metadata validated
 * when the upload URL was issued.
 *
 * - Composite foreign keys carry school_id (no cross-school references).
 * - One submission per student and assignment; a score exactly when graded.
 * - An attachment belongs to at most one parent, matching its purpose.
 * - app_api writes all three tables under FOR ALL school policies (USING +
 *   WITH CHECK); it may delete assignments and attachments, not submissions.
 *
 * Values mirror services/domain (SubmissionStatus, AttachmentPurpose) and
 * app/Enums.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('assignments', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('class_subject_id');
            $table->string('title', 200);
            $table->text('description')->nullable();
            $table->timestampTz('due_at');
            $table->integer('max_score')->default(100);
            $table->boolean('allow_late')->default(true);
            $table->foreignUuid('created_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampsTz();

            $table->foreign(['class_subject_id', 'school_id'])
                ->references(['id', 'school_id'])->on('class_subjects')->cascadeOnDelete();
            $table->unique(['id', 'school_id']);
            $table->index('school_id');
            $table->index(['class_subject_id', 'due_at']);
            $table->index('created_by');
        });

        Schema::create('submissions', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('assignment_id');
            $table->foreignUuid('student_id')->constrained('users')->cascadeOnDelete();
            $table->string('status', 16)->default('submitted');
            $table->text('note')->nullable();
            $table->timestampTz('submitted_at')->useCurrent();
            $table->boolean('is_late')->default(false);
            $table->integer('score')->nullable();
            $table->text('feedback')->nullable();
            $table->foreignUuid('graded_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampTz('graded_at')->nullable();
            $table->timestampsTz();

            $table->foreign(['assignment_id', 'school_id'])
                ->references(['id', 'school_id'])->on('assignments')->cascadeOnDelete();
            $table->unique(['assignment_id', 'student_id']);
            $table->unique(['id', 'school_id']);
            $table->index('school_id');
            $table->index('student_id');
            $table->index('graded_by');
        });

        Schema::create('attachments', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->foreignUuid('uploaded_by')->constrained('users')->cascadeOnDelete();
            $table->string('purpose', 16);
            $table->string('object_key', 512)->unique();
            $table->string('filename', 255);
            $table->string('content_type', 127);
            $table->bigInteger('size_bytes');
            $table->uuid('assignment_id')->nullable();
            $table->uuid('submission_id')->nullable();
            $table->timestampsTz();

            $table->foreign(['assignment_id', 'school_id'])
                ->references(['id', 'school_id'])->on('assignments')->cascadeOnDelete();
            $table->foreign(['submission_id', 'school_id'])
                ->references(['id', 'school_id'])->on('submissions')->cascadeOnDelete();
            $table->index('school_id');
            $table->index('assignment_id');
            $table->index('submission_id');
            $table->index(['uploaded_by', 'created_at']);
        });

        DB::unprepared(<<<'SQL'
            ALTER TABLE assignments
                ADD CONSTRAINT assignments_max_score_check CHECK (max_score BETWEEN 1 AND 1000);

            ALTER TABLE submissions
                ADD CONSTRAINT submissions_status_check CHECK (status IN ('submitted', 'graded')),
                ADD CONSTRAINT submissions_score_check CHECK (score IS NULL OR score >= 0),
                ADD CONSTRAINT submissions_graded_check
                    CHECK ((status = 'graded') = (score IS NOT NULL AND graded_at IS NOT NULL));

            ALTER TABLE attachments
                ADD CONSTRAINT attachments_purpose_check CHECK (purpose IN ('assignment', 'submission')),
                ADD CONSTRAINT attachments_size_check CHECK (size_bytes > 0),
                ADD CONSTRAINT attachments_one_parent_check
                    CHECK (assignment_id IS NULL OR submission_id IS NULL),
                ADD CONSTRAINT attachments_parent_purpose_check
                    CHECK ((assignment_id IS NULL OR purpose = 'assignment')
                       AND (submission_id IS NULL OR purpose = 'submission'));

            ALTER TABLE assignments ENABLE ROW LEVEL SECURITY;
            ALTER TABLE submissions ENABLE ROW LEVEL SECURITY;
            ALTER TABLE attachments ENABLE ROW LEVEL SECURITY;
            GRANT SELECT, INSERT, UPDATE, DELETE ON assignments, attachments TO app_api;
            GRANT SELECT, INSERT, UPDATE ON submissions TO app_api;
            CREATE POLICY api_assignments_rw ON assignments FOR ALL TO app_api
                USING (school_id = app_current_school()) WITH CHECK (school_id = app_current_school());
            CREATE POLICY api_submissions_rw ON submissions FOR ALL TO app_api
                USING (school_id = app_current_school()) WITH CHECK (school_id = app_current_school());
            CREATE POLICY api_attachments_rw ON attachments FOR ALL TO app_api
                USING (school_id = app_current_school()) WITH CHECK (school_id = app_current_school());
        SQL);
    }

    public function down(): void
    {
        Schema::dropIfExists('attachments');
        Schema::dropIfExists('submissions');
        Schema::dropIfExists('assignments');
    }
};
