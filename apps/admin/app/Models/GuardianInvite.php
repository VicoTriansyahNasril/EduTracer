<?php

namespace App\Models;

use App\Enums\GuardianRelationship;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

/**
 * A single-use parent invite code for one student. Only the SHA-256 hash of
 * the normalized code is stored (App\Guardians\InviteCodes); the parent
 * redeems it in the mobile app (Rust API).
 */
class GuardianInvite extends Model
{
    use HasUuids;

    protected $hidden = ['code_hash'];

    protected function casts(): array
    {
        return [
            'relationship' => GuardianRelationship::class,
            'expires_at' => 'datetime',
            'used_at' => 'datetime',
            'revoked_at' => 'datetime',
        ];
    }

    public function isOpen(): bool
    {
        return $this->used_at === null && $this->revoked_at === null && $this->expires_at->isFuture();
    }

    /** Indonesian state label for the panel. */
    public function stateLabel(): string
    {
        return match (true) {
            $this->used_at !== null => 'Dipakai',
            $this->revoked_at !== null => 'Dibatalkan',
            $this->expires_at->isPast() => 'Kedaluwarsa',
            default => 'Aktif',
        };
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

    /** @return BelongsTo<User, $this> */
    public function usedBy(): BelongsTo
    {
        return $this->belongsTo(User::class, 'used_by');
    }
}
