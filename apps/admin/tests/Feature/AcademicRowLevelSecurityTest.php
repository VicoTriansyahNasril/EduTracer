<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * Every academic table is readable by the API role only within the current
 * school (app.school_id) and never writable. Seeds one full chain per school.
 */
function seedAcademicChain(School $school): array
{
    $year = DB::table('academic_years')->insertGetId([
        'school_id' => $school->id, 'name' => '2026/2027',
        'starts_on' => '2026-07-13', 'ends_on' => '2027-06-30', 'is_active' => true,
    ], 'id');
    $term = DB::table('terms')->insertGetId([
        'school_id' => $school->id, 'academic_year_id' => $year, 'name' => 'Ganjil',
        'starts_on' => '2026-07-13', 'ends_on' => '2026-12-19',
    ], 'id');
    $class = DB::table('classes')->insertGetId([
        'school_id' => $school->id, 'academic_year_id' => $year, 'name' => 'X-1', 'grade_level' => 10,
    ], 'id');
    $enrollment = DB::table('class_enrollments')->insertGetId([
        'school_id' => $school->id, 'academic_year_id' => $year, 'class_id' => $class,
        'student_id' => User::factory()->create()->id,
    ], 'id');
    $subject = DB::table('subjects')->insertGetId([
        'school_id' => $school->id, 'code' => 'MTK', 'name' => 'Matematika',
    ], 'id');
    $classSubject = DB::table('class_subjects')->insertGetId([
        'school_id' => $school->id, 'class_id' => $class, 'subject_id' => $subject,
    ], 'id');
    $schedule = DB::table('schedules')->insertGetId([
        'school_id' => $school->id, 'class_subject_id' => $classSubject,
        'day_of_week' => 1, 'starts_at' => '07:00', 'ends_at' => '08:30',
    ], 'id');

    return compact('year', 'term', 'class', 'enrollment', 'subject', 'classSubject', 'schedule');
}

function asApiRole(?string $schoolId, Closure $callback): mixed
{
    return DB::transaction(function () use ($schoolId, $callback) {
        DB::statement('SET LOCAL ROLE app_api');
        DB::select("SELECT set_config('app.school_id', ?, true), set_config('app.user_id', '', true)", [$schoolId ?? '']);
        $result = $callback();
        DB::statement('RESET ROLE');

        return $result;
    });
}

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    seedAcademicChain($this->a);
    seedAcademicChain($this->b);
});

$tables = ['academic_years', 'terms', 'classes', 'class_enrollments', 'subjects', 'class_subjects', 'schedules'];

it('hides other schools rows from the api role', function (string $table) {
    [$foreign, $own] = asApiRole($this->a->id, fn () => [
        DB::table($table)->where('school_id', $this->b->id)->count(),
        DB::table($table)->where('school_id', $this->a->id)->count(),
    ]);

    expect($foreign)->toBe(0)->and($own)->toBe(1);
})->with($tables);

it('returns nothing to the api role without a tenant', function (string $table) {
    expect(asApiRole(null, fn () => DB::table($table)->count()))->toBe(0);
})->with($tables);

it('denies api role writes to academic tables', function () {
    asApiRole($this->a->id, fn () => DB::table('subjects')->insert([
        'school_id' => $this->a->id, 'code' => 'BIO', 'name' => 'Biologi',
    ]));
})->throws(QueryException::class);

it('denies api role updates to schedules', function () {
    asApiRole($this->a->id, fn () => DB::table('schedules')->update(['room' => 'Lab']));
})->throws(QueryException::class);
