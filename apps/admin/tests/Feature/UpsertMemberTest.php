<?php

use App\Actions\UpsertMember;
use App\Enums\SchoolRole;
use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;
use Illuminate\Support\Facades\Hash;
use Illuminate\Validation\ValidationException;

beforeEach(function () {
    $this->school = School::factory()->create();
    $this->upsert = app(UpsertMember::class);
});

it('creates a new user and membership with an argon2id password', function () {
    $membership = $this->upsert->handle($this->school, [
        'name' => 'Bu Sari',
        'email' => '  Sari@Sekolah.ID ',
        'phone' => '0812',
        'password' => 'rahasia-123',
    ], SchoolRole::Teacher);

    $user = $membership->user;
    expect($user->email)->toBe('sari@sekolah.id')
        ->and($user->getAuthPassword())->toStartWith('$argon2id$')
        ->and($membership->role)->toBe(SchoolRole::Teacher)
        ->and($membership->status)->toBe('active')
        ->and($membership->school_id)->toBe($this->school->id);
});

it('requires a password for new users', function () {
    $this->upsert->handle($this->school, ['name' => 'Tanpa Sandi', 'email' => 'x@y.id'], SchoolRole::Student);
})->throws(ValidationException::class);

it('rejects short passwords for new users', function () {
    $this->upsert->handle($this->school, ['name' => 'A', 'email' => 'a@y.id', 'password' => 'pendek'], SchoolRole::Student);
})->throws(ValidationException::class);

it('rejects invalid emails', function () {
    $this->upsert->handle($this->school, ['name' => 'A', 'email' => 'bukan-email', 'password' => 'rahasia-123'], SchoolRole::Student);
})->throws(ValidationException::class);

it('attaches an existing user without changing their account', function () {
    $existing = User::factory()->create(['name' => 'Nama Asli', 'email' => 'ada@sekolah.id', 'password' => 'sandi-lama-123']);
    $hash = $existing->getAuthPassword();

    $membership = $this->upsert->handle($this->school, [
        'name' => 'Nama Palsu',
        'email' => 'ADA@sekolah.id',
        'password' => 'sandi-baru-123',
    ], SchoolRole::Parent);

    $existing->refresh();
    expect($membership->user_id)->toBe($existing->id)
        ->and($existing->name)->toBe('Nama Asli')
        ->and($existing->getAuthPassword())->toBe($hash)
        ->and(Hash::check('sandi-lama-123', $existing->getAuthPassword()))->toBeTrue();
});

it('reactivates a suspended membership with the same role', function () {
    $user = User::factory()->create();
    SchoolMembership::create(['school_id' => $this->school->id, 'user_id' => $user->id, 'role' => 'teacher', 'status' => 'suspended']);

    $membership = $this->upsert->handle($this->school, ['name' => 'x', 'email' => $user->email], SchoolRole::Teacher);

    expect($membership->status)->toBe('active')
        ->and(SchoolMembership::where('user_id', $user->id)->count())->toBe(1);
});

it('adds a second role in the same school', function () {
    $user = User::factory()->create();
    $this->upsert->handle($this->school, ['name' => 'x', 'email' => $user->email], SchoolRole::Teacher);
    $this->upsert->handle($this->school, ['name' => 'x', 'email' => $user->email], SchoolRole::Parent);

    expect(SchoolMembership::where('user_id', $user->id)->pluck('role')->map->value->sort()->values()->all())
        ->toBe(['parent', 'teacher']);
});
