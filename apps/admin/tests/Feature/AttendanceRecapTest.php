<?php

use App\Attendance\AttendanceRecap;
use App\Models\School;
use App\Models\User;
use Illuminate\Support\Facades\DB;

/*
 * AttendanceRecap counts per student and status over the sessions of every
 * subject of one class within a date range.
 */
beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->chain = attendanceChain($this->a);
    $this->other = attendanceChain($this->b);

    // Second student without any record, and a second subject of the class.
    $this->quiet = User::factory()->create(['name' => 'Zaki Tanpa Catatan']);
    DB::table('class_enrollments')->insert([
        'school_id' => $this->a->id, 'academic_year_id' => $this->chain['year'],
        'class_id' => $this->chain['class'], 'student_id' => $this->quiet->id,
    ]);
    User::query()->whereKey($this->chain['student'])->update(['name' => 'Ani Rajin']);
    $physics = DB::table('subjects')->insertGetId(['school_id' => $this->a->id, 'code' => 'FIS', 'name' => 'Fisika'], 'id');
    $classPhysics = DB::table('class_subjects')->insertGetId([
        'school_id' => $this->a->id, 'class_id' => $this->chain['class'], 'subject_id' => $physics,
    ], 'id');

    $closed = ['status' => 'closed', 'closed_at' => now()];
    $student = $this->chain['student'];
    $s1 = sessionRow($this->a, $this->chain['classSubject'], ['session_date' => '2026-12-01'] + $closed);
    $s2 = sessionRow($this->a, $this->chain['classSubject'], ['session_date' => '2026-12-02'] + $closed);
    $s3 = sessionRow($this->a, $classPhysics, ['session_date' => '2026-12-02'] + $closed);
    $outside = sessionRow($this->a, $classPhysics, ['session_date' => '2026-11-30'] + $closed);
    recordRow($this->a, $s1, $student, ['status' => 'present']);
    recordRow($this->a, $s2, $student, ['status' => 'late']);
    recordRow($this->a, $s3, $student, ['status' => 'absent']);
    recordRow($this->a, $outside, $student, ['status' => 'sick']);

    // School B: a record for its own student must never show up.
    $sb = sessionRow($this->b, $this->other['classSubject'], ['session_date' => '2026-12-01'] + $closed);
    recordRow($this->b, $sb, $this->other['student']);
});

it('counts statuses per student across the subjects of the class', function () {
    $rows = AttendanceRecap::query($this->a->id, $this->chain['class'], '2026-12-01', '2026-12-31')->get();

    expect($rows->pluck('name')->all())->toBe(['Ani Rajin', 'Zaki Tanpa Catatan']);
    $ani = $rows->first();
    expect([(int) $ani->present, (int) $ani->late, (int) $ani->sick, (int) $ani->excused, (int) $ani->absent, (int) $ani->total])
        ->toBe([1, 1, 0, 0, 1, 3]);
    expect((int) $rows->last()->total)->toBe(0);
});

it('respects the date range', function () {
    $row = AttendanceRecap::query($this->a->id, $this->chain['class'], '2026-11-01', '2026-11-30')->get()->first();

    expect((int) $row->sick)->toBe(1)->and((int) $row->total)->toBe(1);
});

it('returns nothing for a class of another school or without a class', function () {
    expect(AttendanceRecap::query($this->a->id, $this->other['class'], '2026-12-01', '2026-12-31')->count())->toBe(0)
        ->and(AttendanceRecap::query($this->a->id, null, '2026-12-01', '2026-12-31')->count())->toBe(0);
});
