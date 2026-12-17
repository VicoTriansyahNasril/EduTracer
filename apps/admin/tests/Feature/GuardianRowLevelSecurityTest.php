<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * The API role links guardians (insert/update guardianships, mark invites
 * used), writes leave requests and only reads announcements; everything is
 * confined to the current school.
 */
function seedGuardians(School $school): array
{
    $chain = attendanceChain($school);
    $parent = User::factory()->create()->id;
    $invite = inviteRow($school, $chain['student']);
    $link = guardianshipRow($school, $parent, $chain['student']);
    $leave = leaveRow($school, $chain['student']);
    $news = announcementRow($school);

    return $chain + compact('parent', 'invite', 'link', 'leave', 'news');
}

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->seedA = seedGuardians($this->a);
    $this->seedB = seedGuardians($this->b);
});

$tables = ['guardian_invites', 'guardianships', 'leave_requests', 'announcements'];

it('hides other schools rows from the api role', function (string $table) {
    [$foreign, $own] = asApiUser($this->a->id, null, fn () => [
        DB::table($table)->where('school_id', $this->b->id)->count(),
        DB::table($table)->where('school_id', $this->a->id)->count(),
    ]);

    expect($foreign)->toBe(0)->and($own)->toBe(1);
})->with($tables);

it('returns no rows without a tenant', function (string $table) {
    expect(asApiUser(null, null, fn () => DB::table($table)->count()))->toBe(0);
})->with($tables);

it('lets the api role link guardians and write leave requests for its school', function () {
    $parent = User::factory()->create()->id;
    asApiUser($this->a->id, $parent, function () use ($parent) {
        DB::table('guardian_invites')->where('id', $this->seedA['invite'])
            ->update(['used_at' => now(), 'used_by' => $parent]);
        guardianshipRow($this->a, $parent, $this->seedA['student'], ['invite_id' => $this->seedA['invite']]);
        DB::table('guardianships')->where('id', $this->seedA['link'])->update(['status' => 'revoked']);
        leaveRow($this->a, $this->seedA['student'], ['requested_by' => $parent]);
        DB::table('leave_requests')->where('id', $this->seedA['leave'])
            ->update(['status' => 'approved', 'reviewed_at' => now()]);
    });

    expect(DB::table('guardianships')->where('school_id', $this->a->id)->count())->toBe(2)
        ->and(DB::table('leave_requests')->where('school_id', $this->a->id)->where('status', 'approved')->count())->toBe(1);
});

it('rejects api role writes for another school', function (string $write) {
    asApiUser($this->a->id, null, fn () => match ($write) {
        'guardianship' => guardianshipRow($this->b, User::factory()->create()->id, $this->seedB['student']),
        'leave request' => leaveRow($this->b, $this->seedB['student']),
        'moving a leave request' => DB::table('leave_requests')
            ->where('id', $this->seedA['leave'])->update(['school_id' => $this->b->id]),
    });
})->with(['guardianship', 'leave request', 'moving a leave request'])
    ->throws(QueryException::class);

it('does not let the api role change rows of another school', function () {
    [$invite, $link, $leave] = asApiUser($this->a->id, null, fn () => [
        DB::table('guardian_invites')->where('id', $this->seedB['invite'])->update(['used_at' => now()]),
        DB::table('guardianships')->where('id', $this->seedB['link'])->update(['status' => 'revoked']),
        DB::table('leave_requests')->where('id', $this->seedB['leave'])->update(['reason' => 'x']),
    ]);

    expect([$invite, $link, $leave])->toBe([0, 0, 0]);
});

it('denies other api role writes', function (string $write) {
    asApiUser($this->a->id, null, fn () => match ($write) {
        'create invite' => inviteRow($this->a, $this->seedA['student']),
        'delete invite' => DB::table('guardian_invites')->delete(),
        'delete guardianship' => DB::table('guardianships')->delete(),
        'delete leave request' => DB::table('leave_requests')->delete(),
        'create announcement' => announcementRow($this->a),
        'update announcement' => DB::table('announcements')->update(['title' => 'x']),
    });
})->with(['create invite', 'delete invite', 'delete guardianship', 'delete leave request', 'create announcement', 'update announcement'])
    ->throws(QueryException::class);
