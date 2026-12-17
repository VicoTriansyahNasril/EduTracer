<?php

use App\Actions\UpsertMember;
use App\Enums\SchoolRole;
use App\Models\AuditLog;
use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;

it('records admin changes with actor and school', function () {
    $school = School::factory()->create();
    $admin = User::factory()->platformAdmin()->create();
    $this->actingAs($admin);

    $membership = app(UpsertMember::class)->handle($school, [
        'name' => 'Guru', 'email' => 'guru@sekolah.id', 'password' => 'rahasia-123',
    ], SchoolRole::Teacher);

    $log = AuditLog::where('subject_type', SchoolMembership::class)
        ->where('subject_id', $membership->id)
        ->sole();
    expect($log->action)->toBe('created')
        ->and($log->actor_id)->toBe($admin->id)
        ->and($log->school_id)->toBe($school->id)
        ->and($log->changes['role'])->toBe('teacher');
});

it('never stores passwords or remember tokens', function () {
    $admin = User::factory()->platformAdmin()->create();
    $user = User::factory()->create();
    $this->actingAs($admin);

    $user->update(['password' => 'sandi-baru-123', 'name' => 'Nama Baru']);

    $log = AuditLog::where('subject_id', $user->id)->where('action', 'updated')->sole();
    expect($log->changes)->toHaveKey('name')
        ->and($log->changes)->not->toHaveKey('password')
        ->and($log->changes)->not->toHaveKey('remember_token');
});

it('skips changes made without a signed-in user', function () {
    School::factory()->create();

    expect(AuditLog::count())->toBe(0);
});

it('skips updates that only touch ignored columns', function () {
    $admin = User::factory()->platformAdmin()->create();
    $this->actingAs($admin);

    $admin->forceFill(['remember_token' => 'abc'])->save();

    expect(AuditLog::where('action', 'updated')->count())->toBe(0);
});
