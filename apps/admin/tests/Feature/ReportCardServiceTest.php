<?php

use App\Enums\ReportCardStatus;
use App\Models\ReportCard;
use App\Models\School;
use App\Models\User;
use App\ReportCards\ReportCardService;
use Illuminate\Support\Facades\DB;

/*
 * Report card workflow: drafts per enrolled student, publishing and
 * reverting, each queueing exactly one render job in the same transaction.
 */

beforeEach(function () {
    $this->a = School::factory()->create();
    $this->b = School::factory()->create();
    $this->chainA = attendanceChain($this->a);
    $this->chainB = attendanceChain($this->b);
    $this->second = User::factory()->create()->id;
    DB::table('class_enrollments')->insert([
        'school_id' => $this->a->id, 'academic_year_id' => $this->chainA['year'],
        'class_id' => $this->chainA['class'], 'student_id' => $this->second,
    ]);
    $this->termA = termRow($this->a, $this->chainA['year']);
    $this->termB = termRow($this->b, $this->chainB['year']);
    $this->service = app(ReportCardService::class);
    $this->admin = User::factory()->create();
});

function renderJobs(): array
{
    return DB::table('outbox_jobs')->where('kind', 'report_card.render')->orderBy('created_at')->orderBy('id')
        ->get()->map(fn ($j) => json_decode($j->payload, true) + ['school_id' => $j->school_id])->all();
}

it('creates a draft per enrolled student and queues their rendering', function () {
    $count = $this->service->createDrafts($this->a, $this->chainA['class'], $this->termA);

    $cards = ReportCard::query()->where('school_id', $this->a->id)->get();
    expect($count)->toBe(2)
        ->and($cards)->toHaveCount(2)
        ->and($cards->pluck('status')->unique()->all())->toBe([ReportCardStatus::Draft])
        ->and($cards->pluck('student_id')->sort()->values()->all())
        ->toBe(collect([$this->chainA['student'], $this->second])->sort()->values()->all());

    $jobs = renderJobs();
    expect($jobs)->toHaveCount(2)
        ->and(collect($jobs)->pluck('report_card_id')->sort()->values()->all())->toBe($cards->pluck('id')->sort()->values()->all())
        ->and(collect($jobs)->pluck('school_id')->unique()->all())->toBe([$this->a->id])
        ->and($jobs[0]['refresh'])->toBeTrue();
});

it('is idempotent and leaves published cards alone', function () {
    $this->service->createDrafts($this->a, $this->chainA['class'], $this->termA);
    $published = ReportCard::query()->where('student_id', $this->second)->sole();
    $this->service->publish($published, $this->admin);

    $count = $this->service->createDrafts($this->a, $this->chainA['class'], $this->termA);

    expect($count)->toBe(1)
        ->and(ReportCard::query()->count())->toBe(2)
        ->and($published->refresh()->status)->toBe(ReportCardStatus::Published);
});

it('rejects classes and terms of another school or year', function (string $case) {
    match ($case) {
        'foreign class' => $this->service->createDrafts($this->a, $this->chainB['class'], $this->termA),
        'foreign term' => $this->service->createDrafts($this->a, $this->chainA['class'], $this->termB),
        'term of another year' => $this->service->createDrafts($this->a, $this->chainA['class'], termRow($this->a,
            DB::table('academic_years')->insertGetId([
                'school_id' => $this->a->id, 'name' => '2027/2028', 'starts_on' => '2027-07-12', 'ends_on' => '2028-06-30',
            ], 'id'), ['starts_on' => '2027-07-12', 'ends_on' => '2027-12-18'])),
        'not a uuid' => $this->service->createDrafts($this->a, 'x', $this->termA),
    };
})->with(['foreign class', 'foreign term', 'term of another year', 'not a uuid'])
    ->throws(InvalidArgumentException::class);

it('publishes a draft with a refreshing render job', function () {
    $this->service->createDrafts($this->a, $this->chainA['class'], $this->termA);
    DB::table('outbox_jobs')->delete();
    $card = ReportCard::query()->where('student_id', $this->second)->sole();

    $this->service->publish($card, $this->admin);

    expect($card->status)->toBe(ReportCardStatus::Published)
        ->and($card->published_at)->not->toBeNull()
        ->and($card->published_by)->toBe($this->admin->id)
        ->and(renderJobs())->toEqual([['report_card_id' => $card->id, 'refresh' => true, 'school_id' => $this->a->id]]);

    expect(fn () => $this->service->publish($card, $this->admin))->toThrow(LogicException::class);
});

it('reverts a published card to draft and clears the notification mark', function () {
    $card = ReportCard::find(reportCardRow($this->a, $this->second, $this->chainA['class'], $this->termA, [
        'status' => 'published', 'published_at' => now(), 'notified_at' => now(),
    ]));

    $this->service->revertToDraft($card);

    expect($card->status)->toBe(ReportCardStatus::Draft)
        ->and($card->published_at)->toBeNull()
        ->and($card->notified_at)->toBeNull()
        ->and(renderJobs())->toHaveCount(1);
});

it('queues a plain re-render', function () {
    $card = ReportCard::find(reportCardRow($this->a, $this->second, $this->chainA['class'], $this->termA));

    $this->service->rerender($card);

    expect(renderJobs())->toEqual([['report_card_id' => $card->id, 'refresh' => false, 'school_id' => $this->a->id]]);
});
