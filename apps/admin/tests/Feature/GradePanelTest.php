<?php

use App\Enums\GradeKind;
use App\Enums\ReportCardStatus;
use App\Enums\SchoolRole;
use App\Filament\School\Resources\GradeItems\Pages\ListGradeItems;
use App\Filament\School\Resources\GradeItems\Pages\ViewGradeItem;
use App\Filament\School\Resources\GradeItems\RelationManagers\GradesRelationManager;
use App\Filament\School\Resources\ReportCards\Pages\ListReportCards;
use App\Models\GradeItem;
use App\Models\ReportCard;
use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;
use App\Storage\S3Presigner;
use Filament\Actions\Testing\TestAction;
use Filament\Facades\Filament;
use Illuminate\Support\Facades\DB;
use Livewire\Livewire;

beforeEach(function () {
    $this->a = School::factory()->create(['slug' => 'nilai-a']);
    $this->b = School::factory()->create(['slug' => 'nilai-b']);
    $this->admin = User::factory()->create();
    SchoolMembership::create(['school_id' => $this->a->id, 'user_id' => $this->admin->id, 'role' => SchoolRole::SchoolAdmin->value, 'status' => 'active']);

    $this->chainA = attendanceChain($this->a);
    $this->chainB = attendanceChain($this->b);
    User::query()->whereKey($this->chainA['student'])->update(['name' => 'Siswa Sekolah A']);
    User::query()->whereKey($this->chainB['student'])->update(['name' => 'Siswa Sekolah B']);
    $this->termA = termRow($this->a, $this->chainA['year'], ['name' => 'Ganjil']);
    $this->termB = termRow($this->b, $this->chainB['year'], ['name' => 'Ganjil']);

    $this->itemA = GradeItem::find(gradeItemRow($this->a, $this->chainA['classSubject'], $this->termA, ['title' => 'UTS Sekolah A', 'kind' => 'midterm']));
    $this->itemB = GradeItem::find(gradeItemRow($this->b, $this->chainB['classSubject'], $this->termB, ['title' => 'UTS Sekolah B']));
    gradeRow($this->a, $this->itemA->id, $this->chainA['student'], ['score' => 77]);
    gradeRow($this->b, $this->itemB->id, $this->chainB['student'], ['score' => 66]);

    $this->cardA = ReportCard::find(reportCardRow($this->a, $this->chainA['student'], $this->chainA['class'], $this->termA, [
        'data' => json_encode([
            'average' => 81.25,
            'attendance' => ['present' => 10, 'late' => 1, 'sick' => 0, 'excused' => 2, 'absent' => 0],
            'subjects' => [['code' => 'MTK', 'name' => 'Matematika', 'teacher' => 'Rina', 'average' => 81.25, 'items' => 2]],
        ]),
        'pdf_key' => "{$this->a->id}/report_card/x/v1.pdf",
        'version' => 1,
        'rendered_at' => now(),
    ]));
    $this->cardB = ReportCard::find(reportCardRow($this->b, $this->chainB['student'], $this->chainB['class'], $this->termB));

    $this->actingAs($this->admin);
    Filament::setCurrentPanel('school');
    Filament::setTenant($this->a);
    Filament::bootCurrentPanel();
});

it('opens the grade and report card pages of the own school only', function () {
    $this->get('/admin/nilai-a/grade-items')->assertOk();
    $this->get('/admin/nilai-b/grade-items')->assertNotFound();
    $this->get("/admin/nilai-a/grade-items/{$this->itemA->id}")->assertOk();
    $this->get("/admin/nilai-a/grade-items/{$this->itemB->id}")->assertNotFound();
    $this->get('/admin/nilai-a/report-cards')->assertOk();
    $this->get("/admin/nilai-a/report-cards/{$this->cardA->id}")->assertOk();
    $this->get("/admin/nilai-a/report-cards/{$this->cardB->id}")->assertNotFound();
    $this->get('/admin/nilai-a/grade-items/create')->assertNotFound();
});

it('lists only grade items of the current school with their scores', function () {
    Livewire::test(ListGradeItems::class)
        ->assertCanSeeTableRecords([$this->itemA])
        ->assertCanNotSeeTableRecords([$this->itemB])
        ->assertTableColumnStateSet('grades_count', 1, $this->itemA);

    Livewire::test(GradesRelationManager::class, ['ownerRecord' => $this->itemA, 'pageClass' => ViewGradeItem::class])
        ->assertSee('Siswa Sekolah A')->assertSee('77')->assertDontSee('Siswa Sekolah B');
});

it('shows the report card snapshot without the pdf key', function () {
    $this->get("/admin/nilai-a/report-cards/{$this->cardA->id}")
        ->assertSee('Siswa Sekolah A')
        ->assertSee('Matematika')
        ->assertSee('81.25')
        ->assertDontSee('/report_card/x/v1.pdf');
});

it('creates drafts from the list page', function () {
    $other = User::factory()->create();
    DB::table('class_enrollments')->insert([
        'school_id' => $this->a->id, 'academic_year_id' => $this->chainA['year'],
        'class_id' => $this->chainA['class'], 'student_id' => $other->id,
    ]);

    Livewire::test(ListReportCards::class)
        ->callAction('createDrafts', ['class_id' => $this->chainA['class'], 'term_id' => $this->termA])
        ->assertHasNoActionErrors()
        ->assertNotified('2 draf rapot dijadwalkan');

    expect(ReportCard::query()->where('school_id', $this->a->id)->count())->toBe(2);
});

it('rejects drafts for another school class', function () {
    Livewire::test(ListReportCards::class)
        ->callAction('createDrafts', ['class_id' => $this->chainB['class'], 'term_id' => $this->termA])
        ->assertHasActionErrors();

    expect(ReportCard::query()->where('school_id', $this->a->id)->count())->toBe(1);
});

it('publishes, reverts and edits the note of drafts only', function () {
    Livewire::test(ListReportCards::class)
        ->callAction(TestAction::make('note')->table($this->cardA), ['homeroom_note' => 'Rajin dan teliti.'])
        ->callAction(TestAction::make('publish')->table($this->cardA))
        ->assertActionHidden(TestAction::make('note')->table($this->cardA->refresh()))
        ->assertActionHidden(TestAction::make('publish')->table($this->cardA))
        ->assertActionVisible(TestAction::make('revert')->table($this->cardA));

    $this->cardA->refresh();
    expect($this->cardA->status)->toBe(ReportCardStatus::Published)
        ->and($this->cardA->homeroom_note)->toBe('Rajin dan teliti.')
        ->and($this->cardA->published_by)->toBe($this->admin->id);

    Livewire::test(ListReportCards::class)->callAction(TestAction::make('revert')->table($this->cardA));
    expect($this->cardA->refresh()->status)->toBe(ReportCardStatus::Draft);
});

it('offers a presigned pdf download only when storage is configured', function () {
    Livewire::test(ListReportCards::class)->assertActionHidden(TestAction::make('download')->table($this->cardA));

    config(['objectstore.endpoint' => 'http://localhost:9100', 'objectstore.access_key' => 'change-me', 'objectstore.secret_key' => 'change-me-too']);

    $this->travelTo(now()->startOfSecond());
    $expected = (new S3Presigner('http://localhost:9100', 'us-east-1', 'edutracer', 'change-me', 'change-me-too'))
        ->presignGet("{$this->a->id}/report_card/x/v1.pdf", 'rapot-siswa-sekolah-a-ganjil.pdf', 900);

    Livewire::test(ListReportCards::class)
        ->assertActionVisible(TestAction::make('download')->table($this->cardA))
        ->assertActionHasUrl(TestAction::make('download')->table($this->cardA), $expected);
    expect($expected)->not->toContain('change-me-too');
});

it('labels grade kinds and report card statuses like the domain', function () {
    expect(array_map(fn ($c) => $c->value, GradeKind::cases()))->toBe(['assignment', 'quiz', 'midterm', 'final'])
        ->and(array_map(fn ($c) => $c->value, ReportCardStatus::cases()))->toBe(['draft', 'published'])
        ->and(GradeKind::Midterm->getLabel())->toBe('UTS')
        ->and(ReportCardStatus::Published->getLabel())->toBe('Terbit');
});
