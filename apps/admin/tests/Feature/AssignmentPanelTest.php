<?php

use App\Enums\AttachmentPurpose;
use App\Enums\SchoolRole;
use App\Enums\SubmissionStatus;
use App\Filament\School\Resources\Assignments\Pages\ListAssignments;
use App\Filament\School\Resources\Assignments\Pages\ViewAssignment;
use App\Filament\School\Resources\Assignments\RelationManagers\SubmissionsRelationManager;
use App\Models\Assignment;
use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;
use Filament\Facades\Filament;
use Livewire\Livewire;

beforeEach(function () {
    $this->a = School::factory()->create(['slug' => 'tugas-a']);
    $this->b = School::factory()->create(['slug' => 'tugas-b']);
    $this->admin = User::factory()->create();
    SchoolMembership::create(['school_id' => $this->a->id, 'user_id' => $this->admin->id, 'role' => SchoolRole::SchoolAdmin->value, 'status' => 'active']);

    $this->chainA = attendanceChain($this->a);
    $this->chainB = attendanceChain($this->b);
    User::query()->whereKey($this->chainA['student'])->update(['name' => 'Siswa Sekolah A']);
    User::query()->whereKey($this->chainB['student'])->update(['name' => 'Siswa Sekolah B']);

    $this->assignmentA = Assignment::find(assignmentRow($this->a, $this->chainA['classSubject'], ['title' => 'Tugas Sekolah A']));
    $this->assignmentB = Assignment::find(assignmentRow($this->b, $this->chainB['classSubject'], ['title' => 'Tugas Sekolah B']));
    attachmentRow($this->a, 'assignment', ['assignment_id' => $this->assignmentA->id, 'filename' => 'soal-bab-1.pdf', 'size_bytes' => 1_572_864]);
    $submission = submissionRow($this->a, $this->assignmentA->id, $this->chainA['student'], [
        'status' => 'graded', 'score' => 87, 'graded_at' => now(), 'is_late' => true, 'feedback' => 'Bagus sekali',
    ]);
    attachmentRow($this->a, 'submission', ['submission_id' => $submission]);
    submissionRow($this->b, $this->assignmentB->id, $this->chainB['student']);

    $this->actingAs($this->admin);
    Filament::setCurrentPanel('school');
    Filament::setTenant($this->a);
    Filament::bootCurrentPanel();
});

it('opens the assignment pages of the own school only', function () {
    $this->get('/admin/tugas-a/assignments')->assertOk();
    $this->get('/admin/tugas-b/assignments')->assertNotFound();
    $this->get("/admin/tugas-a/assignments/{$this->assignmentA->id}")->assertOk();
    $this->get("/admin/tugas-a/assignments/{$this->assignmentB->id}")->assertNotFound();
});

it('has no create or edit pages for assignments', function () {
    $this->get('/admin/tugas-a/assignments/create')->assertNotFound();
    $this->get("/admin/tugas-a/assignments/{$this->assignmentA->id}/edit")->assertNotFound();
});

it('lists only assignments of the current school with counts', function () {
    Livewire::test(ListAssignments::class)
        ->assertCanSeeTableRecords([$this->assignmentA])
        ->assertCanNotSeeTableRecords([$this->assignmentB])
        ->assertTableColumnStateSet('submissions_count', 1, $this->assignmentA)
        ->assertTableColumnStateSet('graded_count', 1, $this->assignmentA);
});

it('shows attachments and submissions of an assignment', function () {
    $this->get("/admin/tugas-a/assignments/{$this->assignmentA->id}")
        ->assertSee('soal-bab-1.pdf')
        ->assertSee('1.5 MB')
        ->assertDontSee($this->assignmentA->attachments->first()->getRawOriginal('object_key'));

    Livewire::test(SubmissionsRelationManager::class, [
        'ownerRecord' => $this->assignmentA,
        'pageClass' => ViewAssignment::class,
    ])->assertSee('Siswa Sekolah A')->assertSee('Dinilai')->assertSee('87')->assertDontSee('Siswa Sekolah B');
});

it('labels submission statuses and attachment purposes', function () {
    expect(array_map(fn ($c) => $c->value, SubmissionStatus::cases()))->toBe(['submitted', 'graded'])
        ->and(array_map(fn ($c) => $c->value, AttachmentPurpose::cases()))->toBe(['assignment', 'submission', 'leave_request'])
        ->and(SubmissionStatus::Submitted->getLabel())->toBe('Dikumpulkan');
});
