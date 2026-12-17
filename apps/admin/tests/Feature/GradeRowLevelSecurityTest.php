<?php

use App\Models\School;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * The API role writes grade items and grades and only reads report cards
 * (Laravel and the worker write those). RLS must confine reads and writes
 * to the current school.
 */
function seedGrades(School $school): array
{
    $chain = attendanceChain($school);
    $term = termRow($school, $chain['year']);
    $item = gradeItemRow($school, $chain['classSubject'], $term);
    $grade = gradeRow($school, $item, $chain['student']);
    $card = reportCardRow($school, $chain['student'], $chain['class'], $term);

    return $chain + compact('term', 'item', 'grade', 'card');
}

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->seedA = seedGrades($this->a);
    $this->seedB = seedGrades($this->b);
});

$tables = ['grade_items', 'grades', 'report_cards'];

it('hides other schools grade rows from the api role', function (string $table) {
    [$foreign, $own] = asApiUser($this->a->id, null, fn () => [
        DB::table($table)->where('school_id', $this->b->id)->count(),
        DB::table($table)->where('school_id', $this->a->id)->count(),
    ]);

    expect($foreign)->toBe(0)->and($own)->toBe(1);
})->with($tables);

it('returns no grade rows without a tenant', function (string $table) {
    expect(asApiUser(null, null, fn () => DB::table($table)->count()))->toBe(0);
})->with($tables);

it('lets the api role write grade rows for its school', function () {
    asApiUser($this->a->id, $this->seedA['student'], function () {
        $id = gradeItemRow($this->a, $this->seedA['classSubject'], $this->seedA['term'], ['title' => 'UTS', 'kind' => 'midterm']);
        gradeRow($this->a, $id, $this->seedA['student'], ['score' => 70]);
        DB::table('grades')->where('id', $this->seedA['grade'])->update(['score' => 95]);
        DB::table('grade_items')->where('id', $this->seedA['item'])->delete();
    });

    expect(DB::table('grades')->where('school_id', $this->a->id)->pluck('score')->all())->toBe([70])
        ->and(DB::table('grade_items')->where('school_id', $this->a->id)->value('title'))->toBe('UTS');
});

it('rejects api role writes for another school', function (string $write) {
    asApiUser($this->a->id, null, fn () => match ($write) {
        'grade item' => gradeItemRow($this->b, $this->seedB['classSubject'], $this->seedB['term']),
        'grade' => gradeRow($this->b, $this->seedB['item'], $this->seedA['student']),
        'moving a grade to another school' => DB::table('grades')
            ->where('id', $this->seedA['grade'])->update(['school_id' => $this->b->id]),
    });
})->with(['grade item', 'grade', 'moving a grade to another school'])
    ->throws(QueryException::class);

it('does not let the api role change rows of another school', function () {
    [$updated, $deleted] = asApiUser($this->a->id, null, fn () => [
        DB::table('grades')->where('id', $this->seedB['grade'])->update(['score' => 1]),
        DB::table('grade_items')->where('id', $this->seedB['item'])->delete(),
    ]);

    expect($updated)->toBe(0)->and($deleted)->toBe(0);
});

it('denies api role writes to report cards', function (string $write) {
    $term = termRow($this->a, $this->seedA['year']);
    asApiUser($this->a->id, null, fn () => match ($write) {
        'insert' => reportCardRow($this->a, $this->seedA['student'], $this->seedA['class'], $term),
        'update' => DB::table('report_cards')->where('id', $this->seedA['card'])->update(['status' => 'published', 'published_at' => now()]),
        'delete' => DB::table('report_cards')->delete(),
    });
})->with(['insert', 'update', 'delete'])->throws(QueryException::class);
