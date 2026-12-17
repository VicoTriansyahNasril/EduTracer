<?php

use App\Enums\SchoolRole;
use App\Filament\Platform\Resources\Schools\Pages\CreateSchool;
use App\Filament\Platform\Resources\Schools\Pages\ListSchools;
use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;
use Filament\Actions\Testing\TestAction;
use Filament\Facades\Filament;
use Livewire\Livewire;

beforeEach(function () {
    Filament::setCurrentPanel('platform');
    $this->admin = User::factory()->platformAdmin()->create();
});

it('shows the platform login page', function () {
    $this->get('/platform/login')->assertOk();
});

it('lets a platform admin list schools', function () {
    $schools = School::factory()->count(2)->create();
    $this->actingAs($this->admin)->get('/platform/schools')->assertOk();

    $this->actingAs($this->admin);
    Livewire::test(ListSchools::class)->assertCanSeeTableRecords($schools);
});

it('forbids school admins and other users from the platform panel', function () {
    $school = School::factory()->create();
    $schoolAdmin = User::factory()->create();
    SchoolMembership::create(['school_id' => $school->id, 'user_id' => $schoolAdmin->id, 'role' => 'school_admin']);

    $this->actingAs($schoolAdmin)->get('/platform')->assertForbidden();
    $this->actingAs(User::factory()->create())->get('/platform')->assertForbidden();
});

it('forbids deactivated platform admins', function () {
    $this->admin->update(['is_active' => false]);

    $this->actingAs($this->admin)->get('/platform')->assertForbidden();
});

it('creates a school', function () {
    $this->actingAs($this->admin);

    Livewire::test(CreateSchool::class)
        ->fillForm(['name' => 'SMA Negeri 1 Bandung', 'slug' => 'sman-1-bandung', 'timezone' => 'Asia/Jakarta'])
        ->call('create')
        ->assertHasNoFormErrors();

    expect(School::where('slug', 'sman-1-bandung')->exists())->toBeTrue();
});

it('rejects duplicate school slugs', function () {
    School::factory()->create(['slug' => 'sudah-ada']);
    $this->actingAs($this->admin);

    Livewire::test(CreateSchool::class)
        ->fillForm(['name' => 'Lain', 'slug' => 'sudah-ada', 'timezone' => 'Asia/Jakarta'])
        ->call('create')
        ->assertHasFormErrors(['slug' => 'unique']);
});

it('adds the first school admin from the schools table', function () {
    $school = School::factory()->create();
    $this->actingAs($this->admin);

    Livewire::test(ListSchools::class)
        ->callAction(TestAction::make('addSchoolAdmin')->table($school), data: [
            'name' => 'Pak Kepala',
            'email' => 'kepala@sekolah.id',
            'password' => 'rahasia-123',
        ])
        ->assertHasNoFormErrors();

    $user = User::where('email', 'kepala@sekolah.id')->firstOrFail();
    expect($user->getAuthPassword())->toStartWith('$argon2id$')
        ->and($user->memberships()->first()->role)->toBe(SchoolRole::SchoolAdmin)
        ->and($user->memberships()->first()->school_id)->toBe($school->id);
});
