<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Support\Facades\DB;

/*
 * Raw-SQL seed helpers shared by the attendance tests (owner connection,
 * RLS bypassed).
 */

/** A year, class, subject, class subject, Monday slot and one enrolled student. */
function attendanceChain(School $school): array
{
    $year = DB::table('academic_years')->insertGetId([
        'school_id' => $school->id, 'name' => '2026/2027',
        'starts_on' => '2026-07-13', 'ends_on' => '2027-06-30', 'is_active' => true,
    ], 'id');
    $class = DB::table('classes')->insertGetId([
        'school_id' => $school->id, 'academic_year_id' => $year, 'name' => 'X-1', 'grade_level' => 10,
    ], 'id');
    $student = User::factory()->create()->id;
    DB::table('class_enrollments')->insert([
        'school_id' => $school->id, 'academic_year_id' => $year, 'class_id' => $class, 'student_id' => $student,
    ]);
    $subject = DB::table('subjects')->insertGetId([
        'school_id' => $school->id, 'code' => 'MTK', 'name' => 'Matematika',
    ], 'id');
    $classSubject = DB::table('class_subjects')->insertGetId([
        'school_id' => $school->id, 'class_id' => $class, 'subject_id' => $subject,
    ], 'id');
    $slot = DB::table('schedules')->insertGetId([
        'school_id' => $school->id, 'class_subject_id' => $classSubject,
        'day_of_week' => 1, 'starts_at' => '07:00', 'ends_at' => '08:30',
    ], 'id');

    return compact('year', 'class', 'student', 'subject', 'classSubject', 'slot');
}

function sessionRow(School $school, string $classSubject, array $attrs = []): string
{
    return DB::table('attendance_sessions')->insertGetId(array_merge([
        'school_id' => $school->id,
        'class_subject_id' => $classSubject,
        'session_date' => '2026-12-14',
        'method' => 'manual',
        'late_after' => now(),
        'qr_secret' => DB::raw("decode('00', 'hex')"),
    ], $attrs), 'id');
}

function recordRow(School $school, string $session, string $student, array $attrs = []): string
{
    return DB::table('attendance_records')->insertGetId(array_merge([
        'school_id' => $school->id,
        'session_id' => $session,
        'student_id' => $student,
        'status' => 'present',
        'source' => 'manual',
        'recorded_at' => now(),
    ], $attrs), 'id');
}

/** Runs $fn in a savepoint so a failing statement does not abort the test transaction. */
function attendanceSavepoint(Closure $fn): Closure
{
    return fn () => DB::transaction($fn);
}

/** Runs $callback as the API role (RLS applies) with the given tenant settings. */
function asApiUser(?string $schoolId, ?string $userId, Closure $callback): mixed
{
    return DB::transaction(function () use ($schoolId, $userId, $callback) {
        DB::statement('SET LOCAL ROLE app_api');
        DB::select(
            "SELECT set_config('app.school_id', ?, true), set_config('app.user_id', ?, true)",
            [$schoolId ?? '', $userId ?? ''],
        );
        $result = $callback();
        DB::statement('RESET ROLE');

        return $result;
    });
}
