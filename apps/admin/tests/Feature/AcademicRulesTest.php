<?php

use App\Academic\AcademicRules;
use App\Enums\SchoolRole;
use App\Models\AcademicYear;
use App\Models\ClassEnrollment;
use App\Models\ClassSubject;
use App\Models\Schedule;
use App\Models\School;
use App\Models\SchoolClass;
use App\Models\SchoolMembership;
use App\Models\Subject;
use App\Models\Term;
use App\Models\User;

function activeMember(School $school, SchoolRole $role, string $status = 'active'): User
{
    $user = User::factory()->create();
    SchoolMembership::create(['school_id' => $school->id, 'user_id' => $user->id, 'role' => $role->value, 'status' => $status]);

    return $user;
}

function slot(ClassSubject $cs, int $day, string $from, string $to): Schedule
{
    return Schedule::create(['class_subject_id' => $cs->id, 'day_of_week' => $day, 'starts_at' => $from, 'ends_at' => $to]);
}

beforeEach(function () {
    $this->rules = new AcademicRules;
    $this->school = School::factory()->create();
    $this->year = AcademicYear::factory()->for($this->school)->create();
    $this->teacher = activeMember($this->school, SchoolRole::Teacher);
    $this->otherTeacher = activeMember($this->school, SchoolRole::Teacher);
    $this->x1 = SchoolClass::factory()->for($this->year)->create(['name' => 'X-1']);
    $this->x2 = SchoolClass::factory()->for($this->year)->create(['name' => 'X-2']);
    $this->math = Subject::factory()->for($this->school)->create(['code' => 'MTK', 'name' => 'Matematika']);
    $this->physics = Subject::factory()->for($this->school)->create(['code' => 'FIS', 'name' => 'Fisika']);
    $this->x1Math = ClassSubject::create(['class_id' => $this->x1->id, 'subject_id' => $this->math->id, 'teacher_id' => $this->teacher->id]);
    $this->x1Physics = ClassSubject::create(['class_id' => $this->x1->id, 'subject_id' => $this->physics->id, 'teacher_id' => $this->otherTeacher->id]);
    $this->x2Math = ClassSubject::create(['class_id' => $this->x2->id, 'subject_id' => $this->math->id, 'teacher_id' => $this->teacher->id]);
    slot($this->x1Math, 1, '07:00', '08:30');
});

it('derives school_id from the parent row', function () {
    $term = Term::create(['academic_year_id' => $this->year->id, 'name' => 'Ganjil', 'starts_on' => '2026-07-13', 'ends_on' => '2026-12-19']);
    $student = activeMember($this->school, SchoolRole::Student);
    $enrollment = ClassEnrollment::create(['class_id' => $this->x1->id, 'student_id' => $student->id]);

    expect($term->school_id)->toBe($this->school->id)
        ->and($this->x1->school_id)->toBe($this->school->id)
        ->and($this->x1Math->school_id)->toBe($this->school->id)
        ->and($enrollment->school_id)->toBe($this->school->id)
        ->and($enrollment->academic_year_id)->toBe($this->year->id)
        ->and(Schedule::first()->school_id)->toBe($this->school->id);
});

it('rejects overlapping slots for a class', function () {
    expect($this->rules->scheduleConflict($this->x1Physics, 1, '08:00', '09:00'))
        ->toContain('X-1')->toContain('Matematika');
});

it('rejects overlapping slots for a teacher', function () {
    expect($this->rules->scheduleConflict($this->x2Math, 1, '08:00', '09:30'))
        ->toContain($this->teacher->name)->toContain('X-1');
});

it('accepts back-to-back slots', function () {
    expect($this->rules->scheduleConflict($this->x1Physics, 1, '08:30', '10:00'))->toBeNull()
        ->and($this->rules->scheduleConflict($this->x2Math, 1, '06:00', '07:00'))->toBeNull();
});

it('ignores other days and other academic years', function () {
    $nextYear = AcademicYear::factory()->for($this->school)->create([
        'name' => '2027/2028', 'starts_on' => '2027-07-12', 'ends_on' => '2028-06-30',
    ]);
    $nextClass = SchoolClass::factory()->for($nextYear)->create(['name' => 'X-1']);
    $nextMath = ClassSubject::create(['class_id' => $nextClass->id, 'subject_id' => $this->math->id, 'teacher_id' => $this->teacher->id]);

    expect($this->rules->scheduleConflict($this->x1Physics, 2, '07:00', '08:30'))->toBeNull()
        ->and($this->rules->scheduleConflict($nextMath, 1, '07:00', '08:30'))->toBeNull();
});

it('does not conflict with itself when editing', function () {
    $own = Schedule::first();

    expect($this->rules->scheduleConflict($this->x1Math, 1, '07:30', '09:00', $own->id))->toBeNull();
});

it('rejects reassigning a teacher into a conflicting slot', function () {
    // x1Physics (otherTeacher) gets a Tuesday slot; teacher teaches x2Math at the same time.
    slot($this->x1Physics, 2, '10:00', '11:00');
    slot($this->x2Math, 2, '10:30', '11:30');

    expect($this->rules->teacherConflict($this->x1Physics, $this->teacher->id))->toContain('X-2')
        ->and($this->rules->teacherConflict($this->x1Physics, $this->otherTeacher->id))->toBeNull()
        ->and($this->rules->teacherConflict($this->x1Physics, null))->toBeNull();
});

it('rejects a term outside its year', function () {
    expect($this->rules->termOutsideYear($this->year, '2026-07-01', '2026-12-19'))->not->toBeNull()
        ->and($this->rules->termOutsideYear($this->year, '2026-07-13', '2026-12-19'))->toBeNull();
});

it('rejects shrinking a year below its terms', function () {
    Term::create(['academic_year_id' => $this->year->id, 'name' => 'Genap', 'starts_on' => '2027-01-04', 'ends_on' => '2027-06-20']);

    expect($this->rules->yearExcludesTerms($this->year, '2026-07-13', '2027-05-31'))->toContain('Genap')
        ->and($this->rules->yearExcludesTerms($this->year, '2026-07-01', '2027-06-30'))->toBeNull();
});

it('rejects non-teachers and teachers of other schools', function () {
    $student = activeMember($this->school, SchoolRole::Student);
    $suspended = activeMember($this->school, SchoolRole::Teacher, 'suspended');
    $foreign = activeMember(School::factory()->create(), SchoolRole::Teacher);

    expect($this->rules->notActiveMember($this->school->id, $this->teacher->id, SchoolRole::Teacher))->toBeNull()
        ->and($this->rules->notActiveMember($this->school->id, $student->id, SchoolRole::Teacher))->not->toBeNull()
        ->and($this->rules->notActiveMember($this->school->id, $suspended->id, SchoolRole::Teacher))->not->toBeNull()
        ->and($this->rules->notActiveMember($this->school->id, $foreign->id, SchoolRole::Teacher))->not->toBeNull();
});

it('rejects a second class for a student in the same year', function () {
    $student = activeMember($this->school, SchoolRole::Student);
    $enrollment = ClassEnrollment::create(['class_id' => $this->x1->id, 'student_id' => $student->id]);

    expect($this->rules->studentAlreadyEnrolled($this->x2, $student->id))->toContain('X-1')
        ->and($this->rules->studentAlreadyEnrolled($this->x1, $student->id, $enrollment->id))->toBeNull();
});

it('activates one academic year at a time', function () {
    $next = AcademicYear::factory()->for($this->school)->create([
        'name' => '2027/2028', 'starts_on' => '2027-07-12', 'ends_on' => '2028-06-30',
    ]);
    $this->year->activate();
    $next->activate();

    expect($this->year->refresh()->is_active)->toBeFalse()
        ->and($next->refresh()->is_active)->toBeTrue();
});
