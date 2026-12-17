<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Attributes\Fillable;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

/** A student in a class; school and academic year follow the class. */
#[Fillable(['class_id', 'student_id'])]
class ClassEnrollment extends Model
{
    use HasUuids;

    protected static function booted(): void
    {
        static::saving(function (self $enrollment) {
            $class = $enrollment->schoolClass;
            $enrollment->school_id ??= $class->school_id;
            $enrollment->academic_year_id = $class->academic_year_id;
        });
    }

    /** @return BelongsTo<SchoolClass, $this> */
    public function schoolClass(): BelongsTo
    {
        return $this->belongsTo(SchoolClass::class, 'class_id');
    }

    /** @return BelongsTo<User, $this> */
    public function student(): BelongsTo
    {
        return $this->belongsTo(User::class, 'student_id');
    }
}
