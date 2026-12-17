<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * Database-level guarantees of the academic structure. Application rules
 * (AcademicRules) catch these earlier with friendly messages; the database
 * is the last line of defense.
 */
function yearRow(School $school, array $attrs = []): string
{
    return DB::table('academic_years')->insertGetId(array_merge([
        'school_id' => $school->id,
        'name' => '2026/2027',
        'starts_on' => '2026-07-13',
        'ends_on' => '2027-06-30',
    ], $attrs), 'id');
}

function classRow(School $school, string $yearId, string $name = 'X-1'): string
{
    return DB::table('classes')->insertGetId([
        'school_id' => $school->id,
        'academic_year_id' => $yearId,
        'name' => $name,
        'grade_level' => 10,
    ], 'id');
}

function subjectRow(School $school, string $code = 'MTK'): string
{
    return DB::table('subjects')->insertGetId([
        'school_id' => $school->id,
        'code' => $code,
        'name' => 'Matematika',
    ], 'id');
}

/** Runs $fn in a savepoint so a failing statement does not abort the test transaction. */
function inSavepoint(Closure $fn): Closure
{
    return fn () => DB::transaction($fn);
}

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
});

it('allows one active academic year per school', function () {
    yearRow($this->a, ['is_active' => true]);
    yearRow($this->b, ['is_active' => true]);

    expect(fn () => yearRow($this->a, ['name' => '2027/2028', 'is_active' => true]))
        ->toThrow(QueryException::class);
});

it('rejects academic years that end before they start', function () {
    yearRow($this->a, ['starts_on' => '2027-01-01', 'ends_on' => '2026-01-01']);
})->throws(QueryException::class);

it('rejects terms outside their academic year', function () {
    $y = yearRow($this->a);
    $term = fn (string $from, string $to) => DB::table('terms')->insert([
        'school_id' => $this->a->id,
        'academic_year_id' => $y,
        'name' => 'Ganjil '.$from,
        'starts_on' => $from,
        'ends_on' => $to,
    ]);

    $term('2026-07-13', '2026-12-20');
    expect(inSavepoint(fn () => $term('2026-07-01', '2026-12-20')))->toThrow(QueryException::class)
        ->and(inSavepoint(fn () => $term('2027-01-04', '2027-07-15')))->toThrow(QueryException::class)
        ->and(DB::table('terms')->count())->toBe(1);
});

it('rejects shrinking a year so that terms fall outside it', function () {
    $y = yearRow($this->a);
    DB::table('terms')->insert([
        'school_id' => $this->a->id, 'academic_year_id' => $y, 'name' => 'Genap',
        'starts_on' => '2027-01-04', 'ends_on' => '2027-06-20',
    ]);

    DB::table('academic_years')->where('id', $y)->update(['ends_on' => '2027-05-31']);
})->throws(QueryException::class);

it('composite foreign keys block cross-school references', function () {
    $yearB = yearRow($this->b);
    expect(inSavepoint(fn () => classRow($this->a, $yearB)))->toThrow(QueryException::class);

    $classA = classRow($this->a, yearRow($this->a));
    $subjectB = subjectRow($this->b);
    expect(fn () => DB::table('class_subjects')->insert([
        'school_id' => $this->a->id,
        'class_id' => $classA,
        'subject_id' => $subjectB,
    ]))->toThrow(QueryException::class);
});

it('allows a student in only one class per academic year', function () {
    $y = yearRow($this->a);
    $c1 = classRow($this->a, $y, 'X-1');
    $c2 = classRow($this->a, $y, 'X-2');
    $student = User::factory()->create();
    $enroll = fn (string $class) => DB::table('class_enrollments')->insert([
        'school_id' => $this->a->id,
        'academic_year_id' => $y,
        'class_id' => $class,
        'student_id' => $student->id,
    ]);

    $enroll($c1);
    expect(fn () => $enroll($c2))->toThrow(QueryException::class);
});

it('rejects enrollments whose academic year differs from the class', function () {
    $y1 = yearRow($this->a);
    $y2 = yearRow($this->a, ['name' => '2027/2028', 'starts_on' => '2027-07-12', 'ends_on' => '2028-06-30']);
    $class = classRow($this->a, $y1);

    DB::table('class_enrollments')->insert([
        'school_id' => $this->a->id,
        'academic_year_id' => $y2,
        'class_id' => $class,
        'student_id' => User::factory()->create()->id,
    ]);
})->throws(QueryException::class);

it('validates schedule slots', function (int $day, string $from, string $to) {
    $cs = DB::table('class_subjects')->insertGetId([
        'school_id' => $this->a->id,
        'class_id' => classRow($this->a, yearRow($this->a)),
        'subject_id' => subjectRow($this->a),
    ], 'id');

    DB::table('schedules')->insert([
        'school_id' => $this->a->id,
        'class_subject_id' => $cs,
        'day_of_week' => $day,
        'starts_at' => $from,
        'ends_at' => $to,
    ]);
})->with([
    'ends before start' => [1, '09:00', '08:00'],
    'zero length' => [1, '08:00', '08:00'],
    'weekday 0' => [0, '07:00', '08:00'],
    'weekday 8' => [8, '07:00', '08:00'],
])->throws(QueryException::class);
