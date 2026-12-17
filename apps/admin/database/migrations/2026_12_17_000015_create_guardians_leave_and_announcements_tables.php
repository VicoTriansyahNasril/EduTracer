<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * Parent links, leave requests (surat izin) and announcements.
 *
 * - guardian_invites: single-use codes issued by the school admin for one
 *   student; only sha256(normalized code) is stored.
 * - guardianships: parent ↔ student links created by redeeming an invite
 *   (API) and revoked by the admin (Laravel).
 * - leave_requests: submitted by a parent (for a linked child) or the
 *   student, reviewed by the homeroom teacher or a school admin.
 * - attachments gain purpose `leave_request` with `leave_request_id`.
 * - announcements: written by Laravel, read by the API.
 *
 * app_api: guardianships SELECT/INSERT/UPDATE, guardian_invites SELECT/UPDATE
 * (mark used), leave_requests SELECT/INSERT/UPDATE, announcements SELECT;
 * all under school policies with USING + WITH CHECK.
 *
 * Values mirror services/domain and app/Enums.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('guardian_invites', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->foreignUuid('student_id')->constrained('users')->cascadeOnDelete();
            $table->string('relationship', 16);
            $table->char('code_hash', 64)->unique();
            $table->timestampTz('expires_at');
            $table->timestampTz('used_at')->nullable();
            $table->foreignUuid('used_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampTz('revoked_at')->nullable();
            $table->foreignUuid('created_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampsTz();

            $table->unique(['id', 'school_id']);
            $table->index('school_id');
            $table->index('student_id');
            $table->index('used_by');
            $table->index('created_by');
        });

        Schema::create('guardianships', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->foreignUuid('parent_id')->constrained('users')->cascadeOnDelete();
            $table->foreignUuid('student_id')->constrained('users')->cascadeOnDelete();
            $table->string('relationship', 16);
            $table->string('status', 16)->default('active');
            $table->uuid('invite_id')->nullable();
            $table->timestampsTz();

            $table->unique(['parent_id', 'student_id']);
            $table->index('school_id');
            $table->index('student_id');
            $table->index('invite_id');
        });

        Schema::create('leave_requests', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->foreignUuid('student_id')->constrained('users')->cascadeOnDelete();
            $table->foreignUuid('requested_by')->nullable()->constrained('users')->nullOnDelete();
            $table->string('kind', 16);
            $table->date('starts_on');
            $table->date('ends_on');
            $table->text('reason');
            $table->string('status', 16)->default('pending');
            $table->foreignUuid('reviewed_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampTz('reviewed_at')->nullable();
            $table->text('review_note')->nullable();
            $table->timestampsTz();

            $table->unique(['id', 'school_id']);
            $table->index('school_id');
            $table->index('student_id');
            $table->index('requested_by');
            $table->index('reviewed_by');
            $table->index('status');
        });

        Schema::table('attachments', function (Blueprint $table) {
            $table->uuid('leave_request_id')->nullable();
            $table->index('leave_request_id');
        });

        Schema::create('announcements', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->string('audience', 16);
            $table->string('title', 200);
            $table->text('body');
            $table->timestampTz('published_at')->nullable();
            $table->foreignUuid('created_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampsTz();

            $table->index(['school_id', 'published_at']);
            $table->index('created_by');
        });

        DB::unprepared(<<<'SQL'
            ALTER TABLE guardian_invites
                ADD CONSTRAINT guardian_invites_relationship_check
                    CHECK (relationship IN ('father', 'mother', 'guardian'));

            ALTER TABLE guardianships
                ADD CONSTRAINT guardianships_relationship_check
                    CHECK (relationship IN ('father', 'mother', 'guardian')),
                ADD CONSTRAINT guardianships_status_check CHECK (status IN ('active', 'revoked')),
                ADD CONSTRAINT guardianships_not_self_check CHECK (parent_id <> student_id),
                ADD CONSTRAINT guardianships_invite_fk FOREIGN KEY (invite_id, school_id)
                    REFERENCES guardian_invites (id, school_id) ON DELETE SET NULL (invite_id);

            ALTER TABLE leave_requests
                ADD CONSTRAINT leave_requests_kind_check CHECK (kind IN ('sick', 'excused', 'other')),
                ADD CONSTRAINT leave_requests_status_check
                    CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled')),
                ADD CONSTRAINT leave_requests_range_check CHECK (starts_on <= ends_on),
                ADD CONSTRAINT leave_requests_reviewed_check
                    CHECK ((status IN ('approved', 'rejected')) = (reviewed_at IS NOT NULL));

            ALTER TABLE attachments
                DROP CONSTRAINT attachments_purpose_check,
                DROP CONSTRAINT attachments_one_parent_check,
                DROP CONSTRAINT attachments_parent_purpose_check,
                ADD CONSTRAINT attachments_purpose_check
                    CHECK (purpose IN ('assignment', 'submission', 'leave_request')),
                ADD CONSTRAINT attachments_one_parent_check
                    CHECK (num_nonnulls(assignment_id, submission_id, leave_request_id) <= 1),
                ADD CONSTRAINT attachments_parent_purpose_check CHECK (
                    (assignment_id IS NULL OR purpose = 'assignment')
                    AND (submission_id IS NULL OR purpose = 'submission')
                    AND (leave_request_id IS NULL OR purpose = 'leave_request')),
                ADD CONSTRAINT attachments_leave_request_fk FOREIGN KEY (leave_request_id, school_id)
                    REFERENCES leave_requests (id, school_id) ON DELETE CASCADE;

            ALTER TABLE announcements
                ADD CONSTRAINT announcements_audience_check
                    CHECK (audience IN ('all', 'parents', 'students', 'teachers'));

            ALTER TABLE guardian_invites ENABLE ROW LEVEL SECURITY;
            ALTER TABLE guardianships ENABLE ROW LEVEL SECURITY;
            ALTER TABLE leave_requests ENABLE ROW LEVEL SECURITY;
            ALTER TABLE announcements ENABLE ROW LEVEL SECURITY;
            GRANT SELECT, UPDATE ON guardian_invites TO app_api;
            GRANT SELECT, INSERT, UPDATE ON guardianships, leave_requests TO app_api;
            GRANT SELECT ON announcements TO app_api;
            CREATE POLICY api_guardian_invites_rw ON guardian_invites FOR ALL TO app_api
                USING (school_id = app_current_school()) WITH CHECK (school_id = app_current_school());
            CREATE POLICY api_guardianships_rw ON guardianships FOR ALL TO app_api
                USING (school_id = app_current_school()) WITH CHECK (school_id = app_current_school());
            CREATE POLICY api_leave_requests_rw ON leave_requests FOR ALL TO app_api
                USING (school_id = app_current_school()) WITH CHECK (school_id = app_current_school());
            CREATE POLICY api_announcements_select ON announcements FOR SELECT TO app_api
                USING (school_id = app_current_school());
        SQL);
    }

    public function down(): void
    {
        DB::unprepared(<<<'SQL'
            DELETE FROM attachments WHERE purpose = 'leave_request';
            ALTER TABLE attachments
                DROP CONSTRAINT attachments_leave_request_fk,
                DROP CONSTRAINT attachments_purpose_check,
                DROP CONSTRAINT attachments_one_parent_check,
                DROP CONSTRAINT attachments_parent_purpose_check,
                ADD CONSTRAINT attachments_purpose_check CHECK (purpose IN ('assignment', 'submission')),
                ADD CONSTRAINT attachments_one_parent_check CHECK (assignment_id IS NULL OR submission_id IS NULL),
                ADD CONSTRAINT attachments_parent_purpose_check CHECK (
                    (assignment_id IS NULL OR purpose = 'assignment')
                    AND (submission_id IS NULL OR purpose = 'submission'));
        SQL);
        Schema::table('attachments', function (Blueprint $table) {
            $table->dropColumn('leave_request_id');
        });
        Schema::dropIfExists('announcements');
        Schema::dropIfExists('guardianships');
        Schema::dropIfExists('leave_requests');
        Schema::dropIfExists('guardian_invites');
    }
};
