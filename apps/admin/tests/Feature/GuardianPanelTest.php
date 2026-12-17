<?php

use App\Announcements\AnnouncementPublisher;
use App\Enums\GuardianRelationship;
use App\Enums\SchoolRole;
use App\Filament\School\Resources\Announcements\Pages\CreateAnnouncement;
use App\Filament\School\Resources\Announcements\Pages\ListAnnouncements;
use App\Filament\School\Resources\GuardianInvites\Pages\ListGuardianInvites;
use App\Filament\School\Resources\Guardianships\Pages\ListGuardianships;
use App\Filament\School\Resources\LeaveRequests\Pages\ListLeaveRequests;
use App\Guardians\InviteCodes;
use App\Models\Announcement;
use App\Models\GuardianInvite;
use App\Models\Guardianship;
use App\Models\LeaveRequest;
use App\Models\School;
use App\Models\User;
use Filament\Actions\Testing\TestAction;
use Filament\Facades\Filament;
use Illuminate\Support\Facades\DB;
use Livewire\Livewire;

function guardianMember(School $school, string $role, ?string $userId = null, string $status = 'active'): string
{
    $userId ??= User::factory()->create()->id;
    DB::table('school_memberships')->insert(['school_id' => $school->id, 'user_id' => $userId, 'role' => $role, 'status' => $status]);

    return $userId;
}

beforeEach(function () {
    $this->a = School::factory()->create(['slug' => 'ortu-a']);
    $this->b = School::factory()->create(['slug' => 'ortu-b']);
    $this->admin = User::factory()->create();
    guardianMember($this->a, SchoolRole::SchoolAdmin->value, $this->admin->id);

    $this->chainA = attendanceChain($this->a);
    $this->chainB = attendanceChain($this->b);
    guardianMember($this->a, 'student', $this->chainA['student']);
    guardianMember($this->b, 'student', $this->chainB['student']);
    User::query()->whereKey($this->chainA['student'])->update(['name' => 'Siswa Sekolah A']);
    User::query()->whereKey($this->chainB['student'])->update(['name' => 'Siswa Sekolah B']);
    $this->parentA = guardianMember($this->a, 'parent');

    $this->linkA = Guardianship::find(guardianshipRow($this->a, $this->parentA, $this->chainA['student']));
    $this->linkB = Guardianship::find(guardianshipRow($this->b, User::factory()->create()->id, $this->chainB['student']));
    $this->leaveA = LeaveRequest::find(leaveRow($this->a, $this->chainA['student'], ['requested_by' => $this->parentA]));
    $this->leaveB = LeaveRequest::find(leaveRow($this->b, $this->chainB['student']));

    $this->actingAs($this->admin);
    Filament::setCurrentPanel('school');
    Filament::setTenant($this->a);
    Filament::bootCurrentPanel();
});

it('opens the parent, leave and announcement pages of the own school only', function () {
    $this->get('/admin/ortu-a/guardian-invites')->assertOk();
    $this->get('/admin/ortu-a/guardianships')->assertOk();
    $this->get('/admin/ortu-b/guardianships')->assertNotFound();
    $this->get('/admin/ortu-a/leave-requests')->assertOk();
    $this->get("/admin/ortu-a/leave-requests/{$this->leaveA->id}")->assertOk();
    $this->get("/admin/ortu-a/leave-requests/{$this->leaveB->id}")->assertNotFound();
    $this->get('/admin/ortu-a/announcements')->assertOk();
    $this->get('/admin/ortu-a/announcements/create')->assertOk();
});

it('issues a single-use code for an active student and stores only its hash', function () {
    [$invite, $code] = app(InviteCodes::class)->issue($this->a, $this->chainA['student'], GuardianRelationship::Father, $this->admin);

    expect($code)->toMatch('/^[A-HJKMNP-Z2-9]{4}-[A-HJKMNP-Z2-9]{4}$/')
        ->and($invite->code_hash)->toBe(InviteCodes::hash($code))
        ->and($invite->expires_at->between(now()->addDays(7)->subMinute(), now()->addDays(7)->addMinute()))->toBeTrue()
        ->and(DB::table('guardian_invites')->where('code_hash', InviteCodes::normalize($code))->exists())->toBeFalse()
        ->and($invite->toArray())->not->toHaveKey('code_hash');
});

it('refuses codes for students of another school or inactive students', function (string $case) {
    $student = match ($case) {
        'other school' => $this->chainB['student'],
        'inactive' => guardianMember($this->a, 'student', null, 'suspended'),
        'not a student' => $this->parentA,
        'not a uuid' => 'abc',
    };
    app(InviteCodes::class)->issue($this->a, $student, GuardianRelationship::Mother, $this->admin);
})->with(['other school', 'inactive', 'not a student', 'not a uuid'])->throws(InvalidArgumentException::class);

it('issues a code from the panel and shows it once', function () {
    Livewire::test(ListGuardianInvites::class)
        ->callAction('issue', ['student_id' => $this->chainA['student'], 'relationship' => 'guardian'])
        ->assertHasNoActionErrors()
        ->assertNotified();

    $invite = GuardianInvite::sole();
    expect($invite->school_id)->toBe($this->a->id)
        ->and($invite->relationship)->toBe(GuardianRelationship::Guardian);

    Livewire::test(ListGuardianInvites::class)
        ->callAction('issue', ['student_id' => $this->chainB['student'], 'relationship' => 'mother'])
        ->assertHasActionErrors(['student_id']);
    expect(GuardianInvite::count())->toBe(1);
});

it('cancels unused invites and revokes guardianships', function () {
    [$invite] = app(InviteCodes::class)->issue($this->a, $this->chainA['student'], GuardianRelationship::Mother, $this->admin);

    Livewire::test(ListGuardianInvites::class)
        ->assertCanSeeTableRecords([$invite])
        ->callAction(TestAction::make('revoke')->table($invite));
    expect($invite->refresh()->revoked_at)->not->toBeNull()
        ->and($invite->stateLabel())->toBe('Dibatalkan');

    Livewire::test(ListGuardianships::class)
        ->assertCanSeeTableRecords([$this->linkA])
        ->assertCanNotSeeTableRecords([$this->linkB])
        ->callAction(TestAction::make('revoke')->table($this->linkA));
    expect($this->linkA->refresh()->status->value)->toBe('revoked');
});

it('lists leave requests of the own school', function () {
    Livewire::test(ListLeaveRequests::class)
        ->assertCanSeeTableRecords([$this->leaveA])
        ->assertCanNotSeeTableRecords([$this->leaveB]);
});

it('creates an announcement and publishes it to its audience once', function () {
    $teacher = guardianMember($this->a, 'teacher');
    guardianMember($this->a, 'teacher', $this->parentA); // also a teacher: notified once
    guardianMember($this->a, 'parent', null, 'suspended');
    guardianMember($this->b, 'parent');

    Livewire::test(CreateAnnouncement::class)
        ->fillForm(['audience' => 'parents', 'title' => 'Rapat orang tua', 'body' => "Rapat\nSabtu pukul 09.00."])
        ->call('create')
        ->assertHasNoFormErrors();
    $news = Announcement::sole();
    expect($news->school_id)->toBe($this->a->id)->and($news->created_by)->toBe($this->admin->id)
        ->and($news->isPublished())->toBeFalse();

    Livewire::test(ListAnnouncements::class)
        ->callAction(TestAction::make('publish')->table($news))
        ->assertNotified();
    expect(app(AnnouncementPublisher::class)->publish($news->refresh()))->toBe(0);

    $notes = DB::table('user_notifications')->where('kind', 'announcement.published')->get();
    expect($notes->pluck('user_id')->all())->toBe([$this->parentA])
        ->and($notes->first()->body)->toBe('Rapat Sabtu pukul 09.00.')
        ->and(json_decode($notes->first()->data, true))->toBe(['announcement_id' => $news->id]);

    $jobs = DB::table('outbox_jobs')->where('kind', 'push.notify')->get();
    expect($jobs)->toHaveCount(1);
    $item = json_decode($jobs->first()->payload, true)['items'][0];
    expect($item['user_id'])->toBe($this->parentA)
        ->and($item['data'])->toMatchArray(['kind' => 'announcement.published', 'announcement_id' => $news->id, 'school_id' => $this->a->id]);
    expect($teacher)->not->toBe($this->parentA);
});

it('notifies everyone for the all audience', function () {
    $teacher = guardianMember($this->a, 'teacher');
    $news = Announcement::find(announcementRow($this->a, ['published_at' => null, 'audience' => 'all']));

    expect(app(AnnouncementPublisher::class)->publish($news))->toBe(4);
    expect(DB::table('user_notifications')->pluck('user_id')->sort()->values()->all())
        ->toBe(collect([$this->admin->id, $this->chainA['student'], $this->parentA, $teacher])->sort()->values()->all());
});
