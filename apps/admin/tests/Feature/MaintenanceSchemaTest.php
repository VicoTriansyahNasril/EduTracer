<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

/*
 * Deleted files are queued for object-storage cleanup by triggers, academic
 * changes bump the school's schedule cache version, and assignments can be
 * marked as reminded.
 */
function queuedKeys(): array
{
    return DB::table('storage_deletions')->orderBy('created_at')->pluck('object_key')->all();
}

function scheduleVersion(School $school): int
{
    return (int) DB::table('cache_versions')->where('school_id', $school->id)->value('schedule');
}

beforeEach(function () {
    $this->school = School::factory()->create();
    $this->chain = attendanceChain($this->school);
});

it('queues the object of a deleted attachment', function () {
    $file = attachmentRow($this->school, 'assignment');
    $key = DB::table('attachments')->where('id', $file)->value('object_key');

    DB::table('attachments')->where('id', $file)->delete();

    expect(queuedKeys())->toBe([$key])
        ->and(DB::table('storage_deletions')->value('school_id'))->toBe($this->school->id);
});

it('queues objects deleted by the api role', function () {
    $user = User::factory()->create()->id;
    $file = attachmentRow($this->school, 'submission', ['uploaded_by' => $user]);
    $key = DB::table('attachments')->where('id', $file)->value('object_key');

    asApiUser($this->school->id, $user, fn () => DB::table('attachments')->where('id', $file)->delete());

    expect(queuedKeys())->toBe([$key]);
});

it('queues replaced and deleted report card pdfs', function () {
    $term = termRow($this->school, $this->chain['year']);
    $card = reportCardRow($this->school, $this->chain['student'], $this->chain['class'], $term);
    DB::table('report_cards')->where('id', $card)->update(['pdf_key' => 'k/v1.pdf', 'version' => 1]);
    DB::table('report_cards')->where('id', $card)->update(['pdf_key' => 'k/v2.pdf', 'version' => 2]);
    DB::table('report_cards')->where('id', $card)->update(['render_error' => null]);
    DB::table('report_cards')->where('id', $card)->delete();

    expect(queuedKeys())->toBe(['k/v1.pdf', 'k/v2.pdf']);
});

it('keeps maintenance tables away from the api role', function () {
    attachmentRow($this->school, 'assignment');
    asApiUser($this->school->id, null, fn () => DB::table('storage_deletions')->count());
})->throws(QueryException::class);

it('lets the api role read only its own cache version', function () {
    $other = School::factory()->create();
    attendanceChain($other);

    $versions = asApiUser($this->school->id, null, fn () => DB::table('cache_versions')->pluck('school_id')->all());

    expect($versions)->toBe([$this->school->id]);
});

it('bumps the schedule version on academic changes of that school only', function (string $change) {
    $other = School::factory()->create();
    $otherChain = attendanceChain($other);
    $before = scheduleVersion($this->school);
    $otherBefore = scheduleVersion($other);
    $c = $this->chain;

    match ($change) {
        'slot' => DB::table('schedules')->where('id', $c['slot'])->update(['starts_at' => '07:15']),
        'slot deleted' => DB::table('schedules')->where('id', $c['slot'])->delete(),
        'class subject' => DB::table('class_subjects')->where('id', $c['classSubject'])
            ->update(['teacher_id' => User::factory()->create()->id]),
        'class' => DB::table('classes')->where('id', $c['class'])->update(['name' => 'X-2']),
        'enrollment' => DB::table('class_enrollments')->where('class_id', $c['class'])->delete(),
        'subject' => DB::table('subjects')->where('id', $c['subject'])->update(['name' => 'Matematika Wajib']),
        'year' => DB::table('academic_years')->where('id', $c['year'])->update(['is_active' => false]),
        'term' => termRow($this->school, $c['year']),
    };

    expect(scheduleVersion($this->school))->toBeGreaterThan($before)
        ->and(scheduleVersion($other))->toBe($otherBefore);
})->with(['slot', 'slot deleted', 'class subject', 'class', 'enrollment', 'subject', 'year', 'term']);

it('lets assignments be marked as reminded', function () {
    $a = assignmentRow($this->school, $this->chain['classSubject']);
    DB::table('assignments')->where('id', $a)->update(['reminded_at' => now()]);

    expect(DB::table('assignments')->where('id', $a)->value('reminded_at'))->not->toBeNull();
});
