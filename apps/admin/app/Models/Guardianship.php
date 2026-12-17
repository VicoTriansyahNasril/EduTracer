<?php

namespace App\Models;

use App\Enums\GuardianRelationship;
use App\Enums\GuardianshipStatus;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

/** A parent ↔ student link created by redeeming an invite code. */
class Guardianship extends Model
{
    use HasUuids;

    protected function casts(): array
    {
        return [
            'relationship' => GuardianRelationship::class,
            'status' => GuardianshipStatus::class,
        ];
    }

    /** @return BelongsTo<School, $this> */
    public function school(): BelongsTo
    {
        return $this->belongsTo(School::class);
    }

    /** @return BelongsTo<User, $this> */
    public function parent(): BelongsTo
    {
        return $this->belongsTo(User::class, 'parent_id');
    }

    /** @return BelongsTo<User, $this> */
    public function student(): BelongsTo
    {
        return $this->belongsTo(User::class, 'student_id');
    }
}
