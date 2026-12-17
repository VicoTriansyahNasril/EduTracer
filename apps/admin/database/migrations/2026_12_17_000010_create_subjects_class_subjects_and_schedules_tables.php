<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * Subjects (mapel), teaching assignments (class_subjects: class + subject +
 * pengampu) and the weekly schedule.
 *
 * - Composite foreign keys carry school_id, so no cross-school references.
 * - Slots: ISO weekday 1 (Senin) .. 7 (Minggu); wall-clock `time` in the
 *   school's timezone; half-open [starts_at, ends_at). Overlap per class and
 *   per teacher is validated by the admin panel (AcademicRules).
 * - RLS: read-only for app_api, scoped to app_current_school().
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('subjects', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->string('code', 16);
            $table->string('name', 128);
            $table->timestampsTz();

            $table->unique(['school_id', 'code']);
            $table->unique(['id', 'school_id']);
        });

        Schema::create('class_subjects', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('class_id');
            $table->uuid('subject_id');
            $table->foreignUuid('teacher_id')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampsTz();

            $table->foreign(['class_id', 'school_id'])
                ->references(['id', 'school_id'])->on('classes')->cascadeOnDelete();
            $table->foreign(['subject_id', 'school_id'])
                ->references(['id', 'school_id'])->on('subjects')->restrictOnDelete();
            $table->unique(['class_id', 'subject_id']);
            $table->unique(['id', 'school_id']);
            $table->index('school_id');
            $table->index('subject_id');
            $table->index('teacher_id');
        });

        Schema::create('schedules', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('class_subject_id');
            $table->smallInteger('day_of_week');
            $table->time('starts_at', 0);
            $table->time('ends_at', 0);
            $table->string('room', 64)->nullable();
            $table->timestampsTz();

            $table->foreign(['class_subject_id', 'school_id'])
                ->references(['id', 'school_id'])->on('class_subjects')->cascadeOnDelete();
            $table->index(['class_subject_id', 'day_of_week', 'starts_at']);
            $table->index('school_id');
        });

        DB::unprepared(<<<'SQL'
            ALTER TABLE schedules ADD CONSTRAINT schedules_day_check CHECK (day_of_week BETWEEN 1 AND 7);
            ALTER TABLE schedules ADD CONSTRAINT schedules_times_check CHECK (ends_at > starts_at);

            ALTER TABLE subjects ENABLE ROW LEVEL SECURITY;
            ALTER TABLE class_subjects ENABLE ROW LEVEL SECURITY;
            ALTER TABLE schedules ENABLE ROW LEVEL SECURITY;
            GRANT SELECT ON subjects, class_subjects, schedules TO app_api;
            CREATE POLICY api_subjects_select ON subjects
                FOR SELECT TO app_api USING (school_id = app_current_school());
            CREATE POLICY api_class_subjects_select ON class_subjects
                FOR SELECT TO app_api USING (school_id = app_current_school());
            CREATE POLICY api_schedules_select ON schedules
                FOR SELECT TO app_api USING (school_id = app_current_school());
        SQL);
    }

    public function down(): void
    {
        Schema::dropIfExists('schedules');
        Schema::dropIfExists('class_subjects');
        Schema::dropIfExists('subjects');
    }
};
