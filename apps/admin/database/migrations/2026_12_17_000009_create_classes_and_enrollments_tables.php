<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * Classes (rombongan belajar) per academic year and their students.
 *
 * - classes → academic_years through (academic_year_id, school_id).
 * - class_enrollments carries academic_year_id (checked against the class by
 *   the composite FK) so "one class per student per year" is a unique index.
 * - Homeroom teachers and students reference users; that they are active
 *   members of the school with the right role is validated by the admin
 *   panel (AcademicRules), since memberships are not a single-column key.
 * - RLS: read-only for app_api, scoped to app_current_school().
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('classes', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('academic_year_id');
            $table->string('name', 64);
            $table->smallInteger('grade_level');
            $table->foreignUuid('homeroom_teacher_id')->nullable()->constrained('users')->nullOnDelete();
            $table->timestampsTz();

            $table->foreign(['academic_year_id', 'school_id'])
                ->references(['id', 'school_id'])->on('academic_years')->restrictOnDelete();
            $table->unique(['academic_year_id', 'name']);
            $table->unique(['id', 'school_id']);
            $table->unique(['id', 'school_id', 'academic_year_id']);
            $table->index('school_id');
            $table->index('homeroom_teacher_id');
        });

        Schema::create('class_enrollments', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('academic_year_id');
            $table->uuid('class_id');
            $table->foreignUuid('student_id')->constrained('users')->cascadeOnDelete();
            $table->timestampsTz();

            $table->foreign(['class_id', 'school_id', 'academic_year_id'])
                ->references(['id', 'school_id', 'academic_year_id'])->on('classes')->cascadeOnDelete();
            $table->unique(['class_id', 'student_id']);
            $table->unique(['academic_year_id', 'student_id']);
            $table->index('school_id');
            $table->index('student_id');
        });

        DB::unprepared(<<<'SQL'
            ALTER TABLE classes ADD CONSTRAINT classes_grade_level_check CHECK (grade_level BETWEEN 1 AND 12);

            ALTER TABLE classes ENABLE ROW LEVEL SECURITY;
            ALTER TABLE class_enrollments ENABLE ROW LEVEL SECURITY;
            GRANT SELECT ON classes, class_enrollments TO app_api;
            CREATE POLICY api_classes_select ON classes
                FOR SELECT TO app_api USING (school_id = app_current_school());
            CREATE POLICY api_class_enrollments_select ON class_enrollments
                FOR SELECT TO app_api USING (school_id = app_current_school());
        SQL);
    }

    public function down(): void
    {
        Schema::dropIfExists('class_enrollments');
        Schema::dropIfExists('classes');
    }
};
