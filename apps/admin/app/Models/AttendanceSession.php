<?php

namespace App\Models;

use App\Enums\AttendanceMethod;
use App\Enums\AttendanceSessionStatus;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Database\Eloquent\Relations\HasMany;

/**
 * An attendance session of a class subject on one day. Sessions are opened,
 * filled and closed by teachers in the mobile app (Rust API); the admin
 * panel only reads them. qr_secret never leaves the API.
 */
class AttendanceSession extends Model
{
    use HasUuids;

    protected $hidden = ['qr_secret'];

    protected function casts(): array
    {
        return [
            'session_date' => 'date',
            'method' => AttendanceMethod::class,
            'status' => AttendanceSessionStatus::class,
            'opened_at' => 'datetime',
            'late_after' => 'datetime',
            'closed_at' => 'datetime',
        ];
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

    /** @return BelongsTo<Schedule, $this> */
    public function schedule(): BelongsTo
    {
        return $this->belongsTo(Schedule::class);
    }

    /** @return BelongsTo<User, $this> */
    public function openedBy(): BelongsTo
    {
        return $this->belongsTo(User::class, 'opened_by');
    }

    /** @return HasMany<AttendanceRecord, $this> */
    public function records(): HasMany
    {
        return $this->hasMany(AttendanceRecord::class, 'session_id');
    }
}
