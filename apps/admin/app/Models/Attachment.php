<?php

namespace App\Models;

use App\Enums\AttachmentPurpose;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Support\Number;

/**
 * Metadata of a file in object storage (the bytes never pass through the
 * API or the panel). object_key is internal and not shown.
 */
class Attachment extends Model
{
    use HasUuids;

    protected $hidden = ['object_key'];

    protected function casts(): array
    {
        return [
            'purpose' => AttachmentPurpose::class,
            'size_bytes' => 'integer',
        ];
    }

    /** `1.5 MB`. */
    public function sizeLabel(): string
    {
        return Number::fileSize($this->size_bytes, precision: 1);
    }

    /** @return BelongsTo<User, $this> */
    public function uploadedBy(): BelongsTo
    {
        return $this->belongsTo(User::class, 'uploaded_by');
    }
}
