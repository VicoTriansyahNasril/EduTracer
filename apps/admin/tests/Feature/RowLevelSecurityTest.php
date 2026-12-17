<?php

use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * The Rust API connects as a member of the NOLOGIN role `app_api`, so Row-Level
 * Security applies to it. These tests switch to that role inside a savepoint
 * and set the same tenant settings the API sets per request.
 */
function asApi(?string $schoolId, ?string $userId, Closure $callback): mixed
{
    return DB::transaction(function () use ($schoolId, $userId, $callback) {
        DB::statement('SET LOCAL ROLE app_api');
        DB::select("SELECT set_config('app.school_id', ?, true), set_config('app.user_id', ?, true)", [
            $schoolId ?? '',
            $userId ?? '',
        ]);
        $result = $callback();
        DB::statement('RESET ROLE');

        return $result;
    });
}

function member(School $school, User $user, string $role = 'teacher'): SchoolMembership
{
    return SchoolMembership::create([
        'school_id' => $school->id,
        'user_id' => $user->id,
        'role' => $role,
    ]);
}

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->teacherA = User::factory()->create();
    $this->studentA = User::factory()->create();
    $this->teacherB = User::factory()->create();
    member($this->a, $this->teacherA);
    member($this->a, $this->studentA, 'student');
    member($this->b, $this->teacherB);
});

it('hides other schools memberships from the api role', function () {
    [$foreign, $own] = asApi($this->a->id, null, fn () => [
        DB::table('school_memberships')->where('school_id', $this->b->id)->count(),
        DB::table('school_memberships')->where('school_id', $this->a->id)->count(),
    ]);

    expect($foreign)->toBe(0)->and($own)->toBe(2);
});

it('lets a user see their own memberships across schools', function () {
    member($this->b, $this->teacherA, 'parent');

    $count = asApi(null, $this->teacherA->id, fn () => DB::table('school_memberships')->count());

    expect($count)->toBe(2);
});

it('only exposes users who share the current school', function () {
    [$foreign, $same] = asApi($this->a->id, $this->teacherA->id, fn () => [
        DB::table('users')->where('id', $this->teacherB->id)->count(),
        DB::table('users')->where('id', $this->studentA->id)->count(),
    ]);

    expect($foreign)->toBe(0)->and($same)->toBe(1);
});

it('shows only schools the user belongs to', function () {
    $visible = asApi(null, $this->teacherA->id, fn () => DB::table('schools')->pluck('id')->all());

    expect($visible)->toBe([$this->a->id]);
});

it('denies api role writes to memberships', function () {
    asApi($this->a->id, null, fn () => DB::table('school_memberships')->insert([
        'school_id' => $this->a->id,
        'user_id' => $this->teacherB->id,
        'role' => 'teacher',
    ]));
})->throws(QueryException::class);

it('denies api role access to password hashes', function () {
    asApi($this->a->id, $this->teacherA->id, fn () => DB::table('users')->value('password'));
})->throws(QueryException::class);

it('finds users by email case-insensitively through auth_find_user', function () {
    $user = User::factory()->create(['email' => 'guru@x.id']);

    $row = asApi(null, null, fn () => DB::selectOne('SELECT id, is_active FROM auth_find_user(?)', [' Guru@X.id ']));

    expect($row->id)->toBe($user->id)->and($row->is_active)->toBeTrue();
});

it('returns nothing when the tenant setting is empty', function () {
    $count = asApi('', '', fn () => DB::table('school_memberships')->count());

    expect($count)->toBe(0);
});
