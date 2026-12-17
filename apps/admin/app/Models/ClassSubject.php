<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Attributes\Fillable;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Database\Eloquent\Relations\HasMany;

/** A subject taught in a class, with its teacher (pengampu). */
#[Fillable(['class_id', 'subject_id', 'teacher_id'])]
class ClassSubject extends Model
{
    use HasUuids;

    protected static function booted(): void
    {
        static::saving(function (self $cs) {
            $cs->school_id ??= $cs->schoolClass->school_id;
        });
    }

    /** "X-1 — Matematika (Rina)" for selects and messages. */
    public function label(): string
    {
        $label = "{$this->schoolClass->name} — {$this->subject->name}";

        return $this->teacher ? "{$label} ({$this->teacher->name})" : $label;
    }

    /** @return BelongsTo<SchoolClass, $this> */
    public function schoolClass(): BelongsTo
    {
        return $this->belongsTo(SchoolClass::class, 'class_id');
    }

    /** @return BelongsTo<Subject, $this> */
    public function subject(): BelongsTo
    {
        return $this->belongsTo(Subject::class);
    }

    /** @return BelongsTo<User, $this> */
    public function teacher(): BelongsTo
    {
        return $this->belongsTo(User::class, 'teacher_id');
    }

    /** @return HasMany<Schedule, $this> */
    public function schedules(): HasMany
    {
        return $this->hasMany(Schedule::class);
    }

    /** @return HasMany<AttendanceSession, $this> */
    public function attendanceSessions(): HasMany
    {
        return $this->hasMany(AttendanceSession::class);
    }

    /** @return HasMany<Assignment, $this> */
    public function assignments(): HasMany
    {
        return $this->hasMany(Assignment::class);
    }

    /** @return HasMany<GradeItem, $this> */
    public function gradeItems(): HasMany
    {
        return $this->hasMany(GradeItem::class);
    }
}
