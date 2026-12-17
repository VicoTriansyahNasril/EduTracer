<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * Database-level guarantees of grades and report cards: CHECK constraints,
 * one grade per student and item, one report card per student and term,
 * composite keys that keep everything inside its school.
 */

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->chainA = attendanceChain($this->a);
    $this->chainB = attendanceChain($this->b);
    $this->termA = termRow($this->a, $this->chainA['year']);
    $this->termB = termRow($this->b, $this->chainB['year']);
    $this->item = gradeItemRow($this->a, $this->chainA['classSubject'], $this->termA);
});

it('rejects invalid kinds, weights, scores and statuses', function (array $case) {
    attendanceSavepoint(fn () => match ($case[0]) {
        'item' => gradeItemRow($this->a, $this->chainA['classSubject'], $this->termA, $case[1]),
        'grade' => gradeRow($this->a, $this->item, $this->chainA['student'], $case[1]),
        'card' => reportCardRow($this->a, $this->chainA['student'], $this->chainA['class'], $this->termA, $case[1]),
    })();
})->with([
    'unknown kind' => [['item', ['kind' => 'exam']]],
    'weight 0' => [['item', ['weight' => 0]]],
    'weight 101' => [['item', ['weight' => 101]]],
    'max score 0' => [['item', ['max_score' => 0]]],
    'negative score' => [['grade', ['score' => -1]]],
    'unknown status' => [['card', ['status' => 'final']]],
    'published without date' => [['card', ['status' => 'published']]],
    'draft with publish date' => [['card', ['published_at' => now()]]],
])->throws(QueryException::class);

it('accepts the default values', function () {
    gradeRow($this->a, $this->item, $this->chainA['student']);
    reportCardRow($this->a, $this->chainA['student'], $this->chainA['class'], $this->termA);

    $item = DB::table('grade_items')->find($this->item);
    $card = DB::table('report_cards')->first();
    expect($item->weight)->toBe(1)->and($item->max_score)->toBe(100)
        ->and($card->status)->toBe('draft')->and($card->version)->toBe(0);
});

it('keeps one grade per student and item and one card per student and term', function () {
    gradeRow($this->a, $this->item, $this->chainA['student']);
    reportCardRow($this->a, $this->chainA['student'], $this->chainA['class'], $this->termA);

    expect(attendanceSavepoint(fn () => gradeRow($this->a, $this->item, $this->chainA['student'])))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => reportCardRow($this->a, $this->chainA['student'], $this->chainA['class'], $this->termA)))
        ->toThrow(QueryException::class);
});

it('blocks cross-school references with composite keys', function (string $case) {
    attendanceSavepoint(fn () => match ($case) {
        'item on another school class subject' => gradeItemRow($this->a, $this->chainB['classSubject'], $this->termA),
        'item with another school term' => gradeItemRow($this->a, $this->chainA['classSubject'], $this->termB),
        'grade on another school item' => gradeRow($this->b, $this->item, $this->chainB['student']),
        'card for another school class' => reportCardRow($this->a, $this->chainA['student'], $this->chainB['class'], $this->termA),
        'card with another school term' => reportCardRow($this->a, $this->chainA['student'], $this->chainA['class'], $this->termB),
        'item linked to another school assignment' => gradeItemRow($this->a, $this->chainA['classSubject'], $this->termA, [
            'assignment_id' => assignmentRow($this->b, $this->chainB['classSubject']),
        ]),
    })();
})->with([
    'item on another school class subject',
    'item with another school term',
    'grade on another school item',
    'card for another school class',
    'card with another school term',
    'item linked to another school assignment',
])->throws(QueryException::class);

it('links an assignment to at most one grade item and survives its deletion', function () {
    $assignment = assignmentRow($this->a, $this->chainA['classSubject']);
    $linked = gradeItemRow($this->a, $this->chainA['classSubject'], $this->termA, ['assignment_id' => $assignment, 'kind' => 'assignment']);

    expect(attendanceSavepoint(fn () => gradeItemRow($this->a, $this->chainA['classSubject'], $this->termA, ['assignment_id' => $assignment])))
        ->toThrow(QueryException::class);

    DB::table('assignments')->where('id', $assignment)->delete();
    $row = DB::table('grade_items')->find($linked);
    expect($row)->not->toBeNull()
        ->and($row->assignment_id)->toBeNull()
        ->and($row->school_id)->toBe($this->a->id);
});

it('cascades deleting a grade item to its grades', function () {
    gradeRow($this->a, $this->item, $this->chainA['student']);
    DB::table('grade_items')->where('id', $this->item)->delete();

    expect(DB::table('grades')->count())->toBe(0);
});

it('keeps pdf keys unique', function () {
    $other = User::factory()->create()->id;
    reportCardRow($this->a, $this->chainA['student'], $this->chainA['class'], $this->termA, ['pdf_key' => 'k/1.pdf']);

    expect(attendanceSavepoint(fn () => reportCardRow($this->a, $other, $this->chainA['class'], $this->termA, ['pdf_key' => 'k/1.pdf'])))
        ->toThrow(QueryException::class);
});
