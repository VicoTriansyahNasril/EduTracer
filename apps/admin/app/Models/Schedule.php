<?php

namespace App\Models;

use App\Academic\Weekday;
use Illuminate\Database\Eloquent\Attributes\Fillable;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

/**
 * A weekly slot: ISO weekday plus wall-clock times in the school's timezone,
 * half-open [starts_at, ends_at).
 */
#[Fillable(['class_subject_id', 'day_of_week', 'starts_at', 'ends_at', 'room'])]
class Schedule extends Model
{
    use HasUuids;

    protected static function booted(): void
    {
        static::saving(function (self $schedule) {
            $schedule->school_id ??= $schedule->classSubject->school_id;
        });
    }

    protected function casts(): array
    {
        return ['day_of_week' => Weekday::class];
    }

    /** @return BelongsTo<School, $this> */
    public function school(): BelongsTo
    {
        return $this->belongsTo(School::class);
    }

    /** @return BelongsTo<ClassSubject, $this> */
    public function classSubject(): BelongsTo
    {
        return $this->belongsTo(ClassSubject::class);
    }
}
