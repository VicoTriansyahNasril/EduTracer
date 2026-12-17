<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

beforeEach(function () {
    $this->school = School::factory()->create();
    $this->chain = attendanceChain($this->school);
    $this->parent = User::factory()->create()->id;
});

it('rejects invalid relationship, status, kind and audience values', function (string $case) {
    $student = $this->chain['student'];
    match ($case) {
        'invite relationship' => inviteRow($this->school, $student, ['relationship' => 'uncle']),
        'guardianship status' => guardianshipRow($this->school, $this->parent, $student, ['status' => 'pending']),
        'guardian is the student' => guardianshipRow($this->school, $student, $student),
        'leave kind' => leaveRow($this->school, $student, ['kind' => 'holiday']),
        'leave range' => leaveRow($this->school, $student, ['starts_on' => '2026-12-16', 'ends_on' => '2026-12-15']),
        'reviewed without timestamp' => leaveRow($this->school, $student, ['status' => 'approved']),
        'pending with review timestamp' => leaveRow($this->school, $student, ['reviewed_at' => now()]),
        'announcement audience' => announcementRow($this->school, ['audience' => 'alumni']),
    };
})->with([
    'invite relationship', 'guardianship status', 'guardian is the student', 'leave kind', 'leave range',
    'reviewed without timestamp', 'pending with review timestamp', 'announcement audience',
])->throws(QueryException::class);

it('links a parent and a student once', function () {
    guardianshipRow($this->school, $this->parent, $this->chain['student']);
    guardianshipRow($this->school, $this->parent, $this->chain['student'], ['relationship' => 'father']);
})->throws(QueryException::class);

it('keeps invite code hashes unique', function () {
    $hash = hash('sha256', 'ABCD2345');
    inviteRow($this->school, $this->chain['student'], ['code_hash' => $hash]);
    inviteRow($this->school, $this->chain['student'], ['code_hash' => $hash]);
})->throws(QueryException::class);

it('blocks a guardianship pointing at another schools invite', function () {
    $other = School::factory()->create();
    $invite = inviteRow($other, $this->chain['student']);
    guardianshipRow($this->school, $this->parent, $this->chain['student'], ['invite_id' => $invite]);
})->throws(QueryException::class);

it('attaches leave files only to leave requests of the same school', function () {
    $leave = leaveRow($this->school, $this->chain['student']);
    $id = attachmentRow($this->school, 'leave_request', ['leave_request_id' => $leave]);
    expect(DB::table('attachments')->where('id', $id)->value('leave_request_id'))->toBe($leave);

    expect(attendanceSavepoint(fn () => attachmentRow($this->school, 'submission', ['leave_request_id' => $leave])))
        ->toThrow(QueryException::class);
    $other = School::factory()->create();
    expect(attendanceSavepoint(fn () => attachmentRow($other, 'leave_request', ['leave_request_id' => $leave])))
        ->toThrow(QueryException::class);
});

it('removes leave attachments with their request', function () {
    $leave = leaveRow($this->school, $this->chain['student']);
    attachmentRow($this->school, 'leave_request', ['leave_request_id' => $leave]);
    DB::table('leave_requests')->where('id', $leave)->delete();

    expect(DB::table('attachments')->where('leave_request_id', $leave)->count())->toBe(0);
});

it('clears the invite link when an invite is deleted', function () {
    $invite = inviteRow($this->school, $this->chain['student']);
    $link = guardianshipRow($this->school, $this->parent, $this->chain['student'], ['invite_id' => $invite]);
    DB::table('guardian_invites')->where('id', $invite)->delete();

    expect(DB::table('guardianships')->where('id', $link)->first())
        ->invite_id->toBeNull()
        ->school_id->toBe($this->school->id);
});
