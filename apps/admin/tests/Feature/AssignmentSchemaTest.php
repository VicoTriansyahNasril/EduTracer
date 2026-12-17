<?php

use App\Models\School;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * Database-level guarantees of assignments: CHECK constraints, one
 * submission per student, a score exactly when graded, composite keys that
 * keep everything inside its school, and attachments bound to at most one
 * parent of their purpose.
 */

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->chainA = attendanceChain($this->a);
    $this->chainB = attendanceChain($this->b);
    $this->assignment = assignmentRow($this->a, $this->chainA['classSubject']);
});

it('rejects invalid submission statuses and attachment purposes', function () {
    expect(attendanceSavepoint(fn () => submissionRow($this->a, $this->assignment, $this->chainA['student'], ['status' => 'late'])))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => attachmentRow($this->a, 'avatar')))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => attachmentRow($this->a, 'assignment', ['size_bytes' => 0])))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => assignmentRow($this->a, $this->chainA['classSubject'], ['max_score' => 0])))
        ->toThrow(QueryException::class);

    submissionRow($this->a, $this->assignment, $this->chainA['student']);
    attachmentRow($this->a, 'submission');
    expect(DB::table('submissions')->value('status'))->toBe('submitted')
        ->and(DB::table('attachments')->count())->toBe(1);
});

it('allows one submission per student and assignment', function () {
    submissionRow($this->a, $this->assignment, $this->chainA['student']);

    expect(attendanceSavepoint(fn () => submissionRow($this->a, $this->assignment, $this->chainA['student'])))
        ->toThrow(QueryException::class);
});

it('requires a score exactly when graded', function () {
    $student = $this->chainA['student'];
    expect(attendanceSavepoint(fn () => submissionRow($this->a, $this->assignment, $student, ['status' => 'graded'])))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => submissionRow($this->a, $this->assignment, $student, ['score' => 80, 'graded_at' => now()])))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => submissionRow($this->a, $this->assignment, $student, [
        'status' => 'graded', 'score' => -1, 'graded_at' => now(),
    ])))->toThrow(QueryException::class);

    submissionRow($this->a, $this->assignment, $student, ['status' => 'graded', 'score' => 80, 'graded_at' => now()]);
    expect(DB::table('submissions')->value('score'))->toBe(80);
});

it('blocks cross-school references with composite keys', function (string $case) {
    attendanceSavepoint(fn () => match ($case) {
        'assignment on another school class subject' => assignmentRow($this->a, $this->chainB['classSubject']),
        'submission on another school assignment' => submissionRow($this->b, $this->assignment, $this->chainB['student']),
        'attachment on another school assignment' => attachmentRow($this->b, 'assignment', ['assignment_id' => $this->assignment]),
    })();
})->with([
    'assignment on another school class subject',
    'submission on another school assignment',
    'attachment on another school assignment',
])->throws(QueryException::class);

it('attaches a file to at most one parent of its purpose', function () {
    $submission = submissionRow($this->a, $this->assignment, $this->chainA['student']);

    expect(attendanceSavepoint(fn () => attachmentRow($this->a, 'submission', ['assignment_id' => $this->assignment])))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => attachmentRow($this->a, 'assignment', ['submission_id' => $submission])))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => attachmentRow($this->a, 'assignment', [
        'assignment_id' => $this->assignment, 'submission_id' => $submission,
    ])))->toThrow(QueryException::class);

    attachmentRow($this->a, 'assignment', ['assignment_id' => $this->assignment]);
    attachmentRow($this->a, 'submission', ['submission_id' => $submission]);
    expect(DB::table('attachments')->count())->toBe(2);
});

it('keeps object keys unique', function () {
    attachmentRow($this->a, 'assignment', ['object_key' => 'x/assignment/1']);

    expect(attendanceSavepoint(fn () => attachmentRow($this->a, 'assignment', ['object_key' => 'x/assignment/1'])))
        ->toThrow(QueryException::class);
});

it('cascades deleting an assignment to its submissions and attachments', function () {
    $submission = submissionRow($this->a, $this->assignment, $this->chainA['student']);
    attachmentRow($this->a, 'assignment', ['assignment_id' => $this->assignment]);
    attachmentRow($this->a, 'submission', ['submission_id' => $submission]);
    $loose = attachmentRow($this->a, 'submission');

    DB::table('assignments')->where('id', $this->assignment)->delete();

    expect(DB::table('submissions')->count())->toBe(0)
        ->and(DB::table('attachments')->pluck('id')->all())->toBe([$loose]);
});
