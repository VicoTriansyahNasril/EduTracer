<?php

namespace App\ReportCards;

use App\Enums\ReportCardStatus;
use App\Models\ReportCard;
use App\Models\School;
use App\Models\User;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;
use InvalidArgumentException;
use LogicException;

/**
 * Report card workflow of the school panel. Every change queues a
 * `report_card.render` outbox job in the same transaction; the Rust worker
 * computes the snapshot, renders the PDF and (once per publication)
 * notifies the student.
 */
final class ReportCardService
{
    /** Must match domain::job_kind::REPORT_CARD_RENDER. */
    public const RENDER_JOB = 'report_card.render';

    /**
     * Creates (or refreshes) a draft for every student enrolled in the
     * class. Published cards are left alone. Returns the number of drafts
     * queued for rendering.
     */
    public function createDrafts(School $school, string $classId, string $termId): int
    {
        if (! Str::isUuid($classId) || ! Str::isUuid($termId)) {
            throw new InvalidArgumentException('Kelas atau semester tidak valid.');
        }
        $class = DB::table('classes')->where('id', $classId)->where('school_id', $school->id)->first();
        $term = DB::table('terms')->where('id', $termId)->where('school_id', $school->id)->first();
        if ($class === null || $term === null) {
            throw new InvalidArgumentException('Kelas atau semester tidak valid untuk sekolah ini.');
        }
        if ($class->academic_year_id !== $term->academic_year_id) {
            throw new InvalidArgumentException('Semester tidak termasuk tahun ajaran kelas ini.');
        }

        return DB::transaction(function () use ($school, $class, $term) {
            $students = DB::table('class_enrollments')
                ->where('school_id', $school->id)
                ->where('class_id', $class->id)
                ->pluck('student_id');
            $queued = 0;
            foreach ($students as $studentId) {
                $card = DB::table('report_cards')
                    ->where('student_id', $studentId)
                    ->where('term_id', $term->id)
                    ->lockForUpdate()
                    ->first();
                if ($card !== null && $card->status === ReportCardStatus::Published->value) {
                    continue;
                }
                if ($card === null) {
                    $id = DB::table('report_cards')->insertGetId([
                        'school_id' => $school->id,
                        'student_id' => $studentId,
                        'class_id' => $class->id,
                        'term_id' => $term->id,
                        'created_at' => now(),
                        'updated_at' => now(),
                    ], 'id');
                } else {
                    $id = $card->id;
                    DB::table('report_cards')->where('id', $id)
                        ->update(['class_id' => $class->id, 'updated_at' => now()]);
                }
                $this->queue($school->id, $id, true);
                $queued++;
            }

            return $queued;
        });
    }

    /** Publishes a draft; the worker renders the final PDF and notifies the student. */
    public function publish(ReportCard $card, User $by): void
    {
        DB::transaction(function () use ($card, $by) {
            $locked = ReportCard::query()->lockForUpdate()->findOrFail($card->getKey());
            if (! $locked->isDraft()) {
                throw new LogicException('Rapot sudah terbit.');
            }
            DB::table('report_cards')->where('id', $locked->id)->update([
                'status' => ReportCardStatus::Published->value,
                'published_at' => now(),
                'published_by' => $by->id,
                'updated_at' => now(),
            ]);
            $this->queue($locked->school_id, $locked->id, true);
        });
        $card->refresh();
    }

    /** Takes a published card back to draft for corrections (re-publishing notifies again). */
    public function revertToDraft(ReportCard $card): void
    {
        DB::transaction(function () use ($card) {
            DB::table('report_cards')->where('id', $card->id)
                ->where('status', ReportCardStatus::Published->value)
                ->update([
                    'status' => ReportCardStatus::Draft->value,
                    'published_at' => null,
                    'published_by' => null,
                    'notified_at' => null,
                    'updated_at' => now(),
                ]);
            $this->queue($card->school_id, $card->id, true);
        });
        $card->refresh();
    }

    /** Renders again (drafts recompute their snapshot, published cards keep theirs). */
    public function rerender(ReportCard $card): void
    {
        $this->queue($card->school_id, $card->id, false);
    }

    private function queue(string $schoolId, string $cardId, bool $refresh): void
    {
        DB::table('outbox_jobs')->insert([
            'school_id' => $schoolId,
            'kind' => self::RENDER_JOB,
            'payload' => json_encode(['report_card_id' => $cardId, 'refresh' => $refresh]),
            'created_at' => now(),
            'updated_at' => now(),
        ]);
    }
}
