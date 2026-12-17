<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Attributes\Fillable;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

/** Semester inside an academic year; school_id follows the year. */
#[Fillable(['academic_year_id', 'name', 'starts_on', 'ends_on'])]
class Term extends Model
{
    use HasUuids;

    protected static function booted(): void
    {
        static::creating(function (self $term) {
            $term->school_id ??= $term->academicYear->school_id;
        });
    }

    protected function casts(): array
    {
        return ['starts_on' => 'date', 'ends_on' => 'date'];
    }

    /** @return BelongsTo<AcademicYear, $this> */
    public function academicYear(): BelongsTo
    {
        return $this->belongsTo(AcademicYear::class);
    }
}
