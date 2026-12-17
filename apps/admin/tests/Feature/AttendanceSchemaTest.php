<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * Database-level guarantees of attendance: CHECK constraints, one session
 * per slot and day, one open session per class subject, composite keys that
 * keep sessions and records inside their school, and device token
 * registration through the SECURITY DEFINER function.
 */

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->chainA = attendanceChain($this->a);
    $this->chainB = attendanceChain($this->b);
});

it('rejects invalid attendance statuses and methods', function () {
    $cs = $this->chainA['classSubject'];
    expect(attendanceSavepoint(fn () => sessionRow($this->a, $cs, ['method' => 'face'])))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => sessionRow($this->a, $cs, ['status' => 'paused'])))
        ->toThrow(QueryException::class);

    $session = sessionRow($this->a, $cs);
    expect(attendanceSavepoint(fn () => recordRow($this->a, $session, $this->chainA['student'], ['status' => 'hadir'])))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => recordRow($this->a, $session, $this->chainA['student'], ['source' => 'magic'])))
        ->toThrow(QueryException::class);

    recordRow($this->a, $session, $this->chainA['student'], ['status' => 'late', 'source' => 'qr']);
    expect(DB::table('attendance_records')->count())->toBe(1);
});

it('allows one session per slot and day', function () {
    $cs = $this->chainA['classSubject'];
    $slot = $this->chainA['slot'];
    sessionRow($this->a, $cs, ['schedule_id' => $slot, 'status' => 'closed', 'closed_at' => now()]);

    expect(attendanceSavepoint(fn () => sessionRow($this->a, $cs, ['schedule_id' => $slot])))
        ->toThrow(QueryException::class);

    sessionRow($this->a, $cs, ['schedule_id' => $slot, 'session_date' => '2026-12-21']);
    expect(DB::table('attendance_sessions')->count())->toBe(2);
});

it('allows only one open session per class subject', function () {
    $cs = $this->chainA['classSubject'];
    sessionRow($this->a, $cs);

    expect(attendanceSavepoint(fn () => sessionRow($this->a, $cs, ['session_date' => '2026-12-15'])))
        ->toThrow(QueryException::class);

    sessionRow($this->a, $cs, ['session_date' => '2026-12-15', 'status' => 'closed', 'closed_at' => now()]);
    expect(DB::table('attendance_sessions')->count())->toBe(2);
});

it('requires closed_at exactly when closed', function () {
    $cs = $this->chainA['classSubject'];
    expect(attendanceSavepoint(fn () => sessionRow($this->a, $cs, ['status' => 'closed'])))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(fn () => sessionRow($this->a, $cs, ['closed_at' => now()])))
        ->toThrow(QueryException::class);
});

it('composite keys block cross-school sessions and records', function () {
    // Session in A for a class subject of B.
    expect(attendanceSavepoint(fn () => sessionRow($this->a, $this->chainB['classSubject'])))
        ->toThrow(QueryException::class);
    // Session in A for a slot of B.
    expect(attendanceSavepoint(fn () => sessionRow($this->a, $this->chainA['classSubject'], ['schedule_id' => $this->chainB['slot']])))
        ->toThrow(QueryException::class);
    // Record in A for a session of B.
    $sessionB = sessionRow($this->b, $this->chainB['classSubject']);
    expect(attendanceSavepoint(fn () => recordRow($this->a, $sessionB, $this->chainA['student'])))
        ->toThrow(QueryException::class);
});

it('allows one record per student and session', function () {
    $session = sessionRow($this->a, $this->chainA['classSubject']);
    recordRow($this->a, $session, $this->chainA['student']);

    expect(attendanceSavepoint(fn () => recordRow($this->a, $session, $this->chainA['student'], ['status' => 'late'])))
        ->toThrow(QueryException::class);
});

it('registers device tokens for the current user and reassigns moved tokens', function () {
    $first = User::factory()->create();
    $second = User::factory()->create();
    $register = function (string $user, string $token, string $platform = 'android') {
        DB::transaction(function () use ($user, $token, $platform) {
            DB::select("SELECT set_config('app.user_id', ?, true)", [$user]);
            DB::select('SELECT register_device_token(?, ?)', [$token, $platform]);
        });
    };

    $register($first->id, 'token-1');
    $register($first->id, 'token-1');
    expect(DB::table('device_tokens')->where('token', 'token-1')->value('user_id'))->toBe($first->id)
        ->and(DB::table('device_tokens')->count())->toBe(1);

    $register($second->id, 'token-1', 'ios');
    $row = DB::table('device_tokens')->where('token', 'token-1')->first();
    expect($row->user_id)->toBe($second->id)->and($row->platform)->toBe('ios');

    expect(attendanceSavepoint(fn () => $register($first->id, 'token-2', 'symbian')))
        ->toThrow(QueryException::class);
    expect(attendanceSavepoint(function () {
        DB::select("SELECT set_config('app.user_id', '', true)");
        DB::select("SELECT register_device_token('token-3', 'android')");
    }))->toThrow(QueryException::class);
});
