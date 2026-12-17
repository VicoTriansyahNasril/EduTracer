<?php

use App\Models\School;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * The API role writes assignments, submissions and attachments. RLS must
 * confine reads and writes to the current school (WITH CHECK) and never
 * allow deleting submissions.
 */
function seedAssignments(School $school): array
{
    $chain = attendanceChain($school);
    $assignment = assignmentRow($school, $chain['classSubject']);
    $submission = submissionRow($school, $assignment, $chain['student']);
    $attachment = attachmentRow($school, 'submission', ['submission_id' => $submission, 'uploaded_by' => $chain['student']]);

    return $chain + compact('assignment', 'submission', 'attachment');
}

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->seedA = seedAssignments($this->a);
    $this->seedB = seedAssignments($this->b);
});

$tables = ['assignments', 'submissions', 'attachments'];

it('hides other schools assignment rows from the api role', function (string $table) {
    [$foreign, $own] = asApiUser($this->a->id, null, fn () => [
        DB::table($table)->where('school_id', $this->b->id)->count(),
        DB::table($table)->where('school_id', $this->a->id)->count(),
    ]);

    expect($foreign)->toBe(0)->and($own)->toBe(1);
})->with($tables);

it('returns no assignment rows without a tenant', function (string $table) {
    expect(asApiUser(null, null, fn () => DB::table($table)->count()))->toBe(0);
})->with($tables);

it('lets the api role write assignment rows for its school', function () {
    asApiUser($this->a->id, $this->seedA['student'], function () {
        $id = assignmentRow($this->a, $this->seedA['classSubject'], ['title' => 'Baru']);
        DB::table('submissions')->where('id', $this->seedA['submission'])
            ->update(['status' => 'graded', 'score' => 90, 'graded_at' => now()]);
        attachmentRow($this->a, 'assignment', ['assignment_id' => $id, 'uploaded_by' => $this->seedA['student']]);
        DB::table('attachments')->where('id', $this->seedA['attachment'])->delete();
        DB::table('assignments')->where('id', $id)->delete();
    });

    expect(DB::table('submissions')->where('id', $this->seedA['submission'])->value('score'))->toBe(90)
        ->and(DB::table('attachments')->where('school_id', $this->a->id)->count())->toBe(0)
        ->and(DB::table('assignments')->where('school_id', $this->a->id)->count())->toBe(1);
});

it('rejects api role writes for another school', function (string $write) {
    asApiUser($this->a->id, null, fn () => match ($write) {
        'assignment' => assignmentRow($this->b, $this->seedB['classSubject']),
        'submission' => submissionRow($this->b, $this->seedB['assignment'], $this->seedA['student']),
        'attachment' => attachmentRow($this->b, 'assignment', ['uploaded_by' => $this->seedA['student']]),
        'moving an attachment to another school' => DB::table('attachments')
            ->where('id', $this->seedA['attachment'])->update(['school_id' => $this->b->id]),
    });
})->with(['assignment', 'submission', 'attachment', 'moving an attachment to another school'])
    ->throws(QueryException::class);

it('does not let the api role change or delete rows of another school', function () {
    [$updated, $deleted] = asApiUser($this->a->id, null, fn () => [
        DB::table('assignments')->where('id', $this->seedB['assignment'])->update(['title' => 'Diubah']),
        DB::table('attachments')->where('id', $this->seedB['attachment'])->delete(),
    ]);

    expect($updated)->toBe(0)->and($deleted)->toBe(0)
        ->and(DB::table('assignments')->where('id', $this->seedB['assignment'])->value('title'))->toBe('Latihan Bab 1');
});

it('denies api role deletes of submissions', function () {
    asApiUser($this->a->id, null, fn () => DB::table('submissions')->delete());
})->throws(QueryException::class);
