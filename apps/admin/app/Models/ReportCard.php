<?php

namespace App\Models;

use App\Enums\ReportCardStatus;
use Illuminate\Database\Eloquent\Attributes\Fillable;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

/**
 * A student's report card (rapot) for one term. Laravel creates and
 * publishes it (App\ReportCards\ReportCardService); the worker fills the
 * snapshot (`data`) and the PDF (`pdf_key`, internal, never shown).
 */
#[Fillable(['homeroom_note'])]
class ReportCard extends Model
{
    use HasUuids;

    protected $hidden = ['pdf_key'];

    protected function casts(): array
    {
        return [
            'status' => ReportCardStatus::class,
            'data' => 'array',
            'version' => 'integer',
            'rendered_at' => 'datetime',
            'published_at' => 'datetime',
            'notified_at' => 'datetime',
        ];
    }

    public function isDraft(): bool
    {
        return $this->status === ReportCardStatus::Draft;
    }

    public function hasPdf(): bool
    {
        return $this->getRawOriginal('pdf_key') !== null;
    }

    /** `rapot-sari-ganjil.pdf`: the download name. */
    public function pdfFilename(): string
    {
        return 'rapot-'.str($this->student->name)->slug().'-'.str($this->term->name)->slug().'.pdf';
    }

    /** @return BelongsTo<School, $this> */
    public function school(): BelongsTo
    {
        return $this->belongsTo(School::class);
    }

    /** @return BelongsTo<User, $this> */
    public function student(): BelongsTo
    {
        return $this->belongsTo(User::class, 'student_id');
    }

    /** @return BelongsTo<SchoolClass, $this> */
    public function schoolClass(): BelongsTo
    {
        return $this->belongsTo(SchoolClass::class, 'class_id');
    }

    /** @return BelongsTo<Term, $this> */
    public function term(): BelongsTo
    {
        return $this->belongsTo(Term::class);
    }

    /** @return BelongsTo<User, $this> */
    public function publishedBy(): BelongsTo
    {
        return $this->belongsTo(User::class, 'published_by');
    }
}
