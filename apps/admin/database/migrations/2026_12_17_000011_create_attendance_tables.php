<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * Attendance (presensi): a session per class subject and day (optionally
 * tied to a weekly slot), and one record per student and session.
 *
 * - Composite foreign keys carry school_id (no cross-school references).
 * - One session per (slot, day); at most one open session per class subject.
 * - qr_secret is the per-session HMAC key for rotating QR tokens; it never
 *   leaves the API.
 * - These are the first tables the API writes: app_api gets SELECT, INSERT,
 *   UPDATE (no DELETE) under a policy that pins school_id in USING and
 *   WITH CHECK. It may also insert outbox jobs for its school.
 *
 * Values mirror services/domain (AttendanceStatus, AttendanceMethod,
 * SessionStatus, RecordSource) and app/Enums.
 */
return new class extends Migration
{
    public function up(): void
    {
        DB::statement('ALTER TABLE schedules ADD CONSTRAINT schedules_id_school_id_unique UNIQUE (id, school_id)');

        Schema::create('attendance_sessions', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('class_subject_id');
            $table->uuid('schedule_id')->nullable();
            $table->date('session_date');
            $table->string('method', 16);
            $table->string('status', 16)->default('open');
            $table->foreignUuid('opened_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampTz('opened_at')->useCurrent();
            $table->timestampTz('late_after');
            $table->timestampTz('closed_at')->nullable();
            $table->binary('qr_secret');
            $table->timestampsTz();

            $table->foreign(['class_subject_id', 'school_id'])
                ->references(['id', 'school_id'])->on('class_subjects')->cascadeOnDelete();
            $table->foreign(['schedule_id', 'school_id'])
                ->references(['id', 'school_id'])->on('schedules')->restrictOnDelete();
            $table->unique(['id', 'school_id']);
            $table->index('school_id');
            $table->index(['class_subject_id', 'session_date']);
            $table->index('schedule_id');
            $table->index('opened_by');
        });

        Schema::create('attendance_records', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('session_id');
            $table->foreignUuid('student_id')->constrained('users')->cascadeOnDelete();
            $table->string('status', 16);
            $table->string('source', 16);
            $table->foreignUuid('recorded_by')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampTz('recorded_at')->useCurrent();
            $table->string('note', 255)->nullable();
            $table->timestampsTz();

            $table->foreign(['session_id', 'school_id'])
                ->references(['id', 'school_id'])->on('attendance_sessions')->cascadeOnDelete();
            $table->unique(['session_id', 'student_id']);
            $table->index('school_id');
            $table->index(['student_id', 'recorded_at']);
            $table->index('recorded_by');
        });

        DB::unprepared(<<<'SQL'
            ALTER TABLE attendance_sessions
                ADD CONSTRAINT attendance_sessions_method_check CHECK (method IN ('manual', 'qr')),
                ADD CONSTRAINT attendance_sessions_status_check CHECK (status IN ('open', 'closed')),
                ADD CONSTRAINT attendance_sessions_closed_at_check
                    CHECK ((status = 'closed') = (closed_at IS NOT NULL));
            CREATE UNIQUE INDEX attendance_sessions_slot_day_unique
                ON attendance_sessions (schedule_id, session_date) WHERE schedule_id IS NOT NULL;
            CREATE UNIQUE INDEX attendance_sessions_one_open
                ON attendance_sessions (class_subject_id) WHERE status = 'open';

            ALTER TABLE attendance_records
                ADD CONSTRAINT attendance_records_status_check
                    CHECK (status IN ('present', 'late', 'sick', 'excused', 'absent')),
                ADD CONSTRAINT attendance_records_source_check
                    CHECK (source IN ('manual', 'qr', 'system'));

            ALTER TABLE attendance_sessions ENABLE ROW LEVEL SECURITY;
            ALTER TABLE attendance_records ENABLE ROW LEVEL SECURITY;
            GRANT SELECT, INSERT, UPDATE ON attendance_sessions, attendance_records TO app_api;
            CREATE POLICY api_attendance_sessions_rw ON attendance_sessions FOR ALL TO app_api
                USING (school_id = app_current_school()) WITH CHECK (school_id = app_current_school());
            CREATE POLICY api_attendance_records_rw ON attendance_records FOR ALL TO app_api
                USING (school_id = app_current_school()) WITH CHECK (school_id = app_current_school());

            GRANT INSERT ON outbox_jobs TO app_api;
            CREATE POLICY api_outbox_jobs_insert ON outbox_jobs FOR INSERT TO app_api
                WITH CHECK (school_id = app_current_school());
        SQL);
    }

    public function down(): void
    {
        DB::unprepared(<<<'SQL'
            DROP POLICY IF EXISTS api_outbox_jobs_insert ON outbox_jobs;
            REVOKE INSERT ON outbox_jobs FROM app_api;
        SQL);
        Schema::dropIfExists('attendance_records');
        Schema::dropIfExists('attendance_sessions');
        DB::statement('ALTER TABLE schedules DROP CONSTRAINT IF EXISTS schedules_id_school_id_unique');
    }
};
