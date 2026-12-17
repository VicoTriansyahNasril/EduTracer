<?php

use App\Enums\SchoolRole;
use App\Filament\School\Imports\MemberImporter;
use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;
use Illuminate\Support\Facades\Hash;

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->actingAs(User::factory()->create());
});

function importRow(School $school, array $row)
{
    return MemberImporter::test(options: ['school_id' => $school->id])->import($row);
}

it('imports new members with roles, including Indonesian role names', function () {
    importRow($this->a, ['name' => 'Bu Rina', 'email' => 'rina@sekolah.id', 'phone' => '0812', 'role' => 'guru', 'password' => 'rahasia-123'])
        ->assertImported();
    importRow($this->a, ['name' => 'Andi', 'email' => 'andi@sekolah.id', 'role' => 'student', 'password' => 'rahasia-123'])
        ->assertImported();

    $rina = User::where('email', 'rina@sekolah.id')->sole();
    expect($rina->memberships()->sole()->role)->toBe(SchoolRole::Teacher)
        ->and($rina->getAuthPassword())->toStartWith('$argon2id$')
        ->and(User::where('email', 'andi@sekolah.id')->sole()->memberships()->sole()->role)->toBe(SchoolRole::Student);
});

it('accepts orang tua and admin sekolah labels', function () {
    importRow($this->a, ['name' => 'Pak Budi', 'email' => 'budi@x.id', 'role' => 'Orang Tua', 'password' => 'rahasia-123'])->assertImported();
    importRow($this->a, ['name' => 'Bu Kepala', 'email' => 'kepala@x.id', 'role' => 'admin_sekolah', 'password' => 'rahasia-123'])->assertImported();

    expect(SchoolMembership::where('school_id', $this->a->id)->pluck('role')->map->value->sort()->values()->all())
        ->toBe(['parent', 'school_admin']);
});

it('rejects unknown roles', function () {
    importRow($this->a, ['name' => 'X', 'email' => 'x@x.id', 'role' => 'satpam', 'password' => 'rahasia-123'])
        ->assertHasRowFailure();

    expect(User::where('email', 'x@x.id')->exists())->toBeFalse();
});

it('requires a password for new users', function () {
    importRow($this->a, ['name' => 'Tanpa Sandi', 'email' => 'tanpa@x.id', 'role' => 'siswa'])
        ->assertHasRowFailure();

    expect(User::where('email', 'tanpa@x.id')->exists())->toBeFalse();
});

it('import attaches existing users without overwriting them', function () {
    $existing = User::factory()->create(['name' => 'Nama Asli', 'email' => 'ada@x.id', 'password' => 'sandi-asli-123']);
    SchoolMembership::create(['school_id' => $this->b->id, 'user_id' => $existing->id, 'role' => 'teacher']);

    importRow($this->a, ['name' => 'Nama Palsu', 'email' => 'ADA@x.id', 'role' => 'parent', 'password' => 'sandi-palsu-123'])
        ->assertImported();

    $existing->refresh();
    expect($existing->name)->toBe('Nama Asli')
        ->and(Hash::check('sandi-asli-123', $existing->getAuthPassword()))->toBeTrue()
        ->and($existing->memberships()->count())->toBe(2);
});

it('imported members belong only to the selected school', function () {
    importRow($this->a, ['name' => 'Siti', 'email' => 'siti@x.id', 'role' => 'siswa', 'password' => 'rahasia-123'])->assertImported();

    expect(SchoolMembership::where('school_id', $this->b->id)->count())->toBe(0)
        ->and(SchoolMembership::where('school_id', $this->a->id)->count())->toBe(1);
});
