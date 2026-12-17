<?php

use App\Enums\SchoolRole;
use App\Filament\School\Resources\Members\Pages\CreateMember;
use App\Filament\School\Resources\Members\Pages\ListMembers;
use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;
use Filament\Actions\Testing\TestAction;
use Filament\Facades\Filament;
use Livewire\Livewire;

function membership(School $school, User $user, string $role, string $status = 'active'): SchoolMembership
{
    return SchoolMembership::create(['school_id' => $school->id, 'user_id' => $user->id, 'role' => $role, 'status' => $status]);
}

beforeEach(function () {
    $this->a = School::factory()->create(['slug' => 'sekolah-a']);
    $this->b = School::factory()->create(['slug' => 'sekolah-b']);
    $this->adminA = User::factory()->create();
    membership($this->a, $this->adminA, 'school_admin');
    $this->teacherA = membership($this->a, User::factory()->create(), 'teacher');
    $this->teacherB = membership($this->b, User::factory()->create(), 'teacher');
});

function inSchoolPanel(School $tenant): void
{
    Filament::setCurrentPanel('school');
    Filament::setTenant($tenant);
    Filament::bootCurrentPanel();
}

it('shows the school admin login page', function () {
    $this->get('/admin/login')->assertOk();
});

it('lets a school admin open their school', function () {
    $this->actingAs($this->adminA)->get('/admin/sekolah-a')->assertOk();
    $this->actingAs($this->adminA)->get('/admin/sekolah-a/members')->assertOk();
});

it('hides other schools from a school admin', function () {
    $this->actingAs($this->adminA)->get('/admin/sekolah-b/members')->assertNotFound();
});

it('forbids users who administer no school', function () {
    $this->actingAs($this->teacherA->user)->get('/admin')->assertForbidden();
});

it('forbids suspended school admins', function () {
    SchoolMembership::where('user_id', $this->adminA->id)->update(['status' => 'suspended']);

    $this->actingAs($this->adminA)->get('/admin')->assertForbidden();
});

it('lists only members of the current school', function () {
    $this->actingAs($this->adminA);
    inSchoolPanel($this->a);

    Livewire::test(ListMembers::class)
        ->assertCanSeeTableRecords([$this->teacherA])
        ->assertCanNotSeeTableRecords([$this->teacherB]);
});

it('creates a member in the current school', function () {
    $this->actingAs($this->adminA);
    inSchoolPanel($this->a);

    Livewire::test(CreateMember::class)
        ->fillForm([
            'name' => 'Siswa Baru',
            'email' => 'siswa.baru@sekolah.id',
            'password' => 'rahasia-123',
            'role' => 'student',
        ])
        ->call('create')
        ->assertHasNoFormErrors();

    $user = User::where('email', 'siswa.baru@sekolah.id')->firstOrFail();
    $m = $user->memberships()->sole();
    expect($m->school_id)->toBe($this->a->id)->and($m->role)->toBe(SchoolRole::Student);
});

it('deactivates and reactivates a member', function () {
    $this->actingAs($this->adminA);
    inSchoolPanel($this->a);

    Livewire::test(ListMembers::class)
        ->callAction(TestAction::make('deactivate')->table($this->teacherA));
    expect($this->teacherA->refresh()->status)->toBe('suspended');

    Livewire::test(ListMembers::class)
        ->callAction(TestAction::make('activate')->table($this->teacherA));
    expect($this->teacherA->refresh()->status)->toBe('active');
});

it('does not let a school admin deactivate themselves', function () {
    $this->actingAs($this->adminA);
    inSchoolPanel($this->a);
    $own = SchoolMembership::where('user_id', $this->adminA->id)->sole();

    Livewire::test(ListMembers::class)
        ->assertActionHidden(TestAction::make('deactivate')->table($own));
});
