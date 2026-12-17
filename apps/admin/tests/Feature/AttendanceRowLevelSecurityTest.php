<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * The API role (app_api) is the first writer of tenant data: attendance,
 * notifications and outbox jobs. RLS must confine reads AND writes to the
 * current school (WITH CHECK), notifications and device tokens to the
 * current user, and never allow deletes of attendance.
 */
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

function seedAttendance(School $school): array
{
    $chain = attendanceChain($school);
    $session = sessionRow($school, $chain['classSubject']);
    $record = recordRow($school, $session, $chain['student']);
    $notification = DB::table('user_notifications')->insertGetId([
        'school_id' => $school->id, 'user_id' => $chain['student'], 'kind' => 'attendance.recorded',
        'title' => 'Presensi', 'body' => 'Hadir', 'created_at' => now(),
    ], 'id');

    return $chain + compact('session', 'record', 'notification');
}

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->seedA = seedAttendance($this->a);
    $this->seedB = seedAttendance($this->b);
});

$tables = ['attendance_sessions', 'attendance_records'];

it('hides other schools attendance rows from the api role', function (string $table) {
    [$foreign, $own] = asApiUser($this->a->id, null, fn () => [
        DB::table($table)->where('school_id', $this->b->id)->count(),
        DB::table($table)->where('school_id', $this->a->id)->count(),
    ]);

    expect($foreign)->toBe(0)->and($own)->toBe(1);
})->with($tables);

it('returns no attendance rows without a tenant', function (string $table) {
    expect(asApiUser(null, null, fn () => DB::table($table)->count()))->toBe(0);
})->with([...$tables, 'user_notifications', 'device_tokens']);

it('lets the api role write attendance and outbox rows for its school', function () {
    asApiUser($this->a->id, $this->seedA['student'], function () {
        DB::table('attendance_records')->where('id', $this->seedA['record'])->update(['status' => 'late']);
        DB::table('attendance_sessions')->where('id', $this->seedA['session'])
            ->update(['status' => 'closed', 'closed_at' => now()]);
        DB::table('outbox_jobs')->insert([
            'school_id' => $this->a->id, 'kind' => 'push.notify', 'payload' => '{}',
        ]);
        DB::table('user_notifications')->insert([
            'school_id' => $this->a->id, 'user_id' => $this->seedA['student'], 'kind' => 'attendance.recorded',
            'title' => 'Presensi', 'body' => 'Terlambat', 'created_at' => now(),
        ]);
    });

    expect(DB::table('attendance_records')->where('id', $this->seedA['record'])->value('status'))->toBe('late')
        ->and(DB::table('outbox_jobs')->where('school_id', $this->a->id)->count())->toBe(1)
        ->and(DB::table('user_notifications')->where('school_id', $this->a->id)->count())->toBe(2);
});

it('rejects api role writes for another school', function (string $write) {
    asApiUser($this->a->id, null, fn () => match ($write) {
        'session' => sessionRow($this->b, $this->seedB['classSubject'], [
            'session_date' => '2026-12-15', 'status' => 'closed', 'closed_at' => now(),
        ]),
        'record' => recordRow($this->b, $this->seedB['session'], $this->seedA['student']),
        'outbox job' => DB::table('outbox_jobs')->insert(['school_id' => $this->b->id, 'kind' => 'push.notify']),
        'outbox job without school' => DB::table('outbox_jobs')->insert(['kind' => 'push.notify']),
        'notification' => DB::table('user_notifications')->insert([
            'school_id' => $this->b->id, 'user_id' => $this->seedB['student'],
            'kind' => 'x', 'title' => 'x', 'body' => 'x', 'created_at' => now(),
        ]),
        'moving a record to another school' => DB::table('attendance_records')
            ->where('id', $this->seedA['record'])->update(['school_id' => $this->b->id]),
    });
})->with([
    'session', 'record', 'outbox job', 'outbox job without school', 'notification', 'moving a record to another school',
])->throws(QueryException::class);

it('does not let the api role update rows of another school', function () {
    $updated = asApiUser($this->a->id, null, fn () => DB::table('attendance_records')
        ->where('id', $this->seedB['record'])->update(['status' => 'absent']));

    expect($updated)->toBe(0)
        ->and(DB::table('attendance_records')->where('id', $this->seedB['record'])->value('status'))->toBe('present');
});

it('denies api role deletes of attendance', function (string $table) {
    asApiUser($this->a->id, null, fn () => DB::table($table)->delete());
})->with($tables)->throws(QueryException::class);

it('shows the api role only its own notifications in the current school', function () {
    $other = User::factory()->create()->id;
    DB::table('user_notifications')->insert([
        'school_id' => $this->a->id, 'user_id' => $other, 'kind' => 'x', 'title' => 'x', 'body' => 'x', 'created_at' => now(),
    ]);

    $student = $this->seedA['student'];
    [$visible, $readMarked] = asApiUser($this->a->id, $student, fn () => [
        DB::table('user_notifications')->pluck('user_id')->all(),
        DB::table('user_notifications')->update(['read_at' => now()]),
    ]);

    expect($visible)->toBe([$student])->and($readMarked)->toBe(1)
        ->and(DB::table('user_notifications')->whereNotNull('read_at')->count())->toBe(1);
});

it('lets the api role change only read_at of notifications', function () {
    asApiUser($this->a->id, $this->seedA['student'], fn () => DB::table('user_notifications')->update(['title' => 'Diubah']));
})->throws(QueryException::class);

it('shows the api role only its own device tokens', function () {
    $student = $this->seedA['student'];
    $other = $this->seedB['student'];
    DB::table('device_tokens')->insert([
        ['user_id' => $student, 'token' => 'mine', 'platform' => 'android', 'last_seen_at' => now()],
        ['user_id' => $other, 'token' => 'theirs', 'platform' => 'ios', 'last_seen_at' => now()],
    ]);

    [$visible, $deleted] = asApiUser($this->a->id, $student, fn () => [
        DB::table('device_tokens')->pluck('token')->all(),
        DB::table('device_tokens')->delete(),
    ]);

    expect($visible)->toBe(['mine'])->and($deleted)->toBe(1)
        ->and(DB::table('device_tokens')->pluck('token')->all())->toBe(['theirs']);
});
