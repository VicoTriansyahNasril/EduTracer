<?php

namespace App\Models;

use Database\Factories\AcademicYearFactory;
use Illuminate\Database\Eloquent\Attributes\Fillable;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Factories\HasFactory;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Database\Eloquent\Relations\HasMany;
use Illuminate\Support\Facades\DB;

/** Tahun ajaran. At most one per school is active (partial unique index). */
#[Fillable(['school_id', 'name', 'starts_on', 'ends_on', 'is_active'])]
class AcademicYear extends Model
{
    /** @use HasFactory<AcademicYearFactory> */
    use HasFactory, HasUuids;

    protected $attributes = ['is_active' => false];

    protected function casts(): array
    {
        return [
            'starts_on' => 'date',
            'ends_on' => 'date',
            'is_active' => 'boolean',
        ];
    }

    /** Makes this the school's only active year. */
    public function activate(): void
    {
        DB::transaction(function () {
            static::query()
                ->where('school_id', $this->school_id)
                ->whereKeyNot($this->getKey())
                ->where('is_active', true)
                ->get()
                ->each(fn (self $year) => $year->update(['is_active' => false]));
            $this->update(['is_active' => true]);
        });
    }

    /** @return BelongsTo<School, $this> */
    public function school(): BelongsTo
    {
        return $this->belongsTo(School::class);
    }

    /** @return HasMany<Term, $this> */
    public function terms(): HasMany
    {
        return $this->hasMany(Term::class)->orderBy('starts_on');
    }

    /** @return HasMany<SchoolClass, $this> */
    public function classes(): HasMany
    {
        return $this->hasMany(SchoolClass::class);
    }
}
