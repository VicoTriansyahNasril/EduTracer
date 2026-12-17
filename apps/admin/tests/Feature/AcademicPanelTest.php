<?php

use App\Enums\SchoolRole;
use App\Filament\School\Resources\AcademicYears\Pages\CreateAcademicYear;
use App\Filament\School\Resources\AcademicYears\Pages\EditAcademicYear;
use App\Filament\School\Resources\AcademicYears\Pages\ListAcademicYears;
use App\Filament\School\Resources\AcademicYears\RelationManagers\TermsRelationManager;
use App\Filament\School\Resources\Classes\Pages\CreateSchoolClass;
use App\Filament\School\Resources\Classes\Pages\EditSchoolClass;
use App\Filament\School\Resources\Classes\Pages\ListSchoolClasses;
use App\Filament\School\Resources\Classes\RelationManagers\ClassSubjectsRelationManager;
use App\Filament\School\Resources\Classes\RelationManagers\EnrollmentsRelationManager;
use App\Filament\School\Resources\Schedules\Pages\CreateSchedule;
use App\Filament\School\Resources\Subjects\Pages\CreateSubject;
use App\Filament\School\Resources\Subjects\Pages\ListSubjects;
use App\Models\AcademicYear;
use App\Models\AuditLog;
use App\Models\ClassEnrollment;
use App\Models\ClassSubject;
use App\Models\Schedule;
use App\Models\School;
use App\Models\SchoolClass;
use App\Models\SchoolMembership;
use App\Models\Subject;
use App\Models\User;
use Filament\Actions\Testing\TestAction;
use Filament\Facades\Filament;
use Livewire\Livewire;

function academicPanelMember(School $school, SchoolRole $role, string $status = 'active'): User
{
    $user = User::factory()->create();
    SchoolMembership::create(['school_id' => $school->id, 'user_id' => $user->id, 'role' => $role->value, 'status' => $status]);

    return $user;
}

function openAcademicPanel(School $tenant): void
{
    Filament::setCurrentPanel('school');
    Filament::setTenant($tenant);
    Filament::bootCurrentPanel();
}

beforeEach(function () {
    $this->a = School::factory()->create(['slug' => 'akademik-a']);
    $this->b = School::factory()->create(['slug' => 'akademik-b']);
    $this->admin = academicPanelMember($this->a, SchoolRole::SchoolAdmin);
    $this->teacher = academicPanelMember($this->a, SchoolRole::Teacher);
    $this->teacherB = academicPanelMember($this->b, SchoolRole::Teacher);
    $this->student = academicPanelMember($this->a, SchoolRole::Student);

    $this->yearA = AcademicYear::factory()->for($this->a)->active()->create();
    $this->yearB = AcademicYear::factory()->for($this->b)->active()->create();
    $this->classA = SchoolClass::factory()->for($this->yearA)->create(['name' => 'X-1']);
    $this->classB = SchoolClass::factory()->for($this->yearB)->create(['name' => 'X-1']);
    $this->mathA = Subject::factory()->for($this->a)->create(['code' => 'MTK', 'name' => 'Matematika']);
    $this->mathB = Subject::factory()->for($this->b)->create(['code' => 'MTK', 'name' => 'Matematika']);
    $this->classMath = ClassSubject::create(['class_id' => $this->classA->id, 'subject_id' => $this->mathA->id, 'teacher_id' => $this->teacher->id]);
    Schedule::create(['class_subject_id' => $this->classMath->id, 'day_of_week' => 1, 'starts_at' => '07:00', 'ends_at' => '08:00']);

    $this->actingAs($this->admin);
});

it('opens the academic resources of the own school only', function (string $path) {
    $this->get("/admin/akademik-a/{$path}")->assertOk();
    $this->get("/admin/akademik-b/{$path}")->assertNotFound();
})->with(['academic-years', 'subjects', 'classes', 'schedules']);

it('lists only records of the current school', function () {
    openAcademicPanel($this->a);

    Livewire::test(ListAcademicYears::class)
        ->assertCanSeeTableRecords([$this->yearA])
        ->assertCanNotSeeTableRecords([$this->yearB]);
    Livewire::test(ListSubjects::class)
        ->assertCanSeeTableRecords([$this->mathA])
        ->assertCanNotSeeTableRecords([$this->mathB]);
    Livewire::test(ListSchoolClasses::class)
        ->assertCanSeeTableRecords([$this->classA])
        ->assertCanNotSeeTableRecords([$this->classB]);
});

it('creates an academic year in the current school', function () {
    openAcademicPanel($this->a);

    Livewire::test(CreateAcademicYear::class)
        ->fillForm(['name' => '2027/2028', 'starts_on' => '2027-07-12', 'ends_on' => '2028-06-30'])
        ->call('create')
        ->assertHasNoFormErrors();

    $year = AcademicYear::where('name', '2027/2028')->sole();
    expect($year->school_id)->toBe($this->a->id)->and($year->is_active)->toBeFalse();
});

it('rejects an academic year that ends before it starts', function () {
    openAcademicPanel($this->a);

    Livewire::test(CreateAcademicYear::class)
        ->fillForm(['name' => '2027/2028', 'starts_on' => '2027-07-12', 'ends_on' => '2027-01-01'])
        ->call('create')
        ->assertHasFormErrors(['ends_on']);
});

it('switches the active academic year', function () {
    openAcademicPanel($this->a);
    $next = AcademicYear::factory()->for($this->a)->create([
        'name' => '2027/2028', 'starts_on' => '2027-07-12', 'ends_on' => '2028-06-30',
    ]);

    Livewire::test(ListAcademicYears::class)
        ->callAction(TestAction::make('activate')->table($next));

    expect($next->refresh()->is_active)->toBeTrue()
        ->and($this->yearA->refresh()->is_active)->toBeFalse()
        ->and($this->yearB->refresh()->is_active)->toBeTrue();
});

it('rejects a term outside its academic year', function () {
    openAcademicPanel($this->a);

    Livewire::test(TermsRelationManager::class, ['ownerRecord' => $this->yearA, 'pageClass' => EditAcademicYear::class])
        ->callAction(TestAction::make('create')->table(), [
            'name' => 'Ganjil', 'starts_on' => '2026-07-13', 'ends_on' => '2027-12-31',
        ])
        ->assertHasActionErrors(['ends_on']);

    expect($this->yearA->terms()->count())->toBe(0);
});

it('adds a term inside its academic year', function () {
    openAcademicPanel($this->a);

    Livewire::test(TermsRelationManager::class, ['ownerRecord' => $this->yearA, 'pageClass' => EditAcademicYear::class])
        ->callAction(TestAction::make('create')->table(), [
            'name' => 'Ganjil', 'starts_on' => '2026-07-13', 'ends_on' => '2026-12-19',
        ])
        ->assertHasNoActionErrors();

    expect($this->yearA->terms()->sole()->school_id)->toBe($this->a->id);
});

it('rejects references to another school', function () {
    openAcademicPanel($this->a);

    Livewire::test(CreateSchoolClass::class)
        ->fillForm([
            'academic_year_id' => $this->yearA->id,
            'name' => 'X-2',
            'grade_level' => 10,
            'homeroom_teacher_id' => $this->teacherB->id,
        ])
        ->call('create')
        ->assertHasFormErrors(['homeroom_teacher_id']);

    Livewire::test(CreateSchoolClass::class)
        ->fillForm(['academic_year_id' => $this->yearB->id, 'name' => 'X-2', 'grade_level' => 10])
        ->call('create')
        ->assertHasFormErrors(['academic_year_id']);

    Livewire::test(ClassSubjectsRelationManager::class, ['ownerRecord' => $this->classA, 'pageClass' => EditSchoolClass::class])
        ->callAction(TestAction::make('create')->table(), ['subject_id' => $this->mathB->id])
        ->assertHasActionErrors(['subject_id']);

    expect(SchoolClass::where('name', 'X-2')->exists())->toBeFalse();
});

it('creates a class with a homeroom teacher of the school', function () {
    openAcademicPanel($this->a);

    Livewire::test(CreateSchoolClass::class)
        ->fillForm([
            'academic_year_id' => $this->yearA->id,
            'name' => 'X-2',
            'grade_level' => 10,
            'homeroom_teacher_id' => $this->teacher->id,
        ])
        ->call('create')
        ->assertHasNoFormErrors();

    $class = SchoolClass::where('name', 'X-2')->sole();
    expect($class->school_id)->toBe($this->a->id)->and($class->homeroom_teacher_id)->toBe($this->teacher->id);
});

it('enrolls a student once per academic year', function () {
    openAcademicPanel($this->a);
    $other = SchoolClass::factory()->for($this->yearA)->create(['name' => 'X-2']);

    Livewire::test(EnrollmentsRelationManager::class, ['ownerRecord' => $this->classA, 'pageClass' => EditSchoolClass::class])
        ->callAction(TestAction::make('create')->table(), ['student_id' => $this->student->id])
        ->assertHasNoActionErrors();

    Livewire::test(EnrollmentsRelationManager::class, ['ownerRecord' => $other, 'pageClass' => EditSchoolClass::class])
        ->callAction(TestAction::make('create')->table(), ['student_id' => $this->student->id])
        ->assertHasActionErrors(['student_id']);

    $enrollment = ClassEnrollment::sole();
    expect($enrollment->class_id)->toBe($this->classA->id)->and($enrollment->school_id)->toBe($this->a->id);
});

it('rejects a teacher as an enrolled student', function () {
    openAcademicPanel($this->a);

    Livewire::test(EnrollmentsRelationManager::class, ['ownerRecord' => $this->classA, 'pageClass' => EditSchoolClass::class])
        ->callAction(TestAction::make('create')->table(), ['student_id' => $this->teacher->id])
        ->assertHasActionErrors(['student_id']);
});

it('rejects reassigning a teacher into a conflicting slot', function () {
    openAcademicPanel($this->a);
    $other = SchoolClass::factory()->for($this->yearA)->create(['name' => 'X-2']);
    $otherMath = ClassSubject::create(['class_id' => $other->id, 'subject_id' => $this->mathA->id]);
    Schedule::create(['class_subject_id' => $otherMath->id, 'day_of_week' => 1, 'starts_at' => '07:30', 'ends_at' => '08:30']);

    Livewire::test(ClassSubjectsRelationManager::class, ['ownerRecord' => $other, 'pageClass' => EditSchoolClass::class])
        ->callAction(TestAction::make('edit')->table($otherMath), ['teacher_id' => $this->teacher->id])
        ->assertHasActionErrors(['teacher_id']);

    expect($otherMath->refresh()->teacher_id)->toBeNull();
});

it('rejects an overlapping schedule', function () {
    openAcademicPanel($this->a);

    Livewire::test(CreateSchedule::class)
        ->fillForm([
            'class_subject_id' => $this->classMath->id,
            'day_of_week' => 1,
            'starts_at' => '07:30',
            'ends_at' => '09:00',
        ])
        ->call('create')
        ->assertHasFormErrors(['ends_at']);

    expect(Schedule::count())->toBe(1);
});

it('saves a back-to-back schedule', function () {
    openAcademicPanel($this->a);

    Livewire::test(CreateSchedule::class)
        ->fillForm([
            'class_subject_id' => $this->classMath->id,
            'day_of_week' => 1,
            'starts_at' => '08:00',
            'ends_at' => '09:00',
            'room' => 'R-101',
        ])
        ->call('create')
        ->assertHasNoFormErrors();

    $slot = Schedule::where('starts_at', '08:00')->sole();
    expect($slot->school_id)->toBe($this->a->id)->and($slot->room)->toBe('R-101');
});

it('uppercases subject codes and keeps them unique per school', function () {
    openAcademicPanel($this->a);

    Livewire::test(CreateSubject::class)
        ->fillForm(['code' => 'mtk', 'name' => 'Matematika Wajib'])
        ->call('create')
        ->assertHasFormErrors(['code']);

    Livewire::test(CreateSubject::class)
        ->fillForm(['code' => 'fis', 'name' => 'Fisika'])
        ->call('create')
        ->assertHasNoFormErrors();

    $subject = Subject::where('school_id', $this->a->id)->where('code', 'FIS')->sole();

    expect(AuditLog::where('subject_type', Subject::class)->where('subject_id', $subject->id)->where('action', 'created')->where('school_id', $this->a->id)->exists())
        ->toBeTrue();
});
