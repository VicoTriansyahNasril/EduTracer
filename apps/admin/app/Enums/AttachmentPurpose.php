<?php

namespace App\Enums;

use Filament\Support\Contracts\HasLabel;

/** What a file was uploaded for (attachments.purpose). Must match the CHECK constraint and the Rust enum in services/domain. */
enum AttachmentPurpose: string implements HasLabel
{
    case Assignment = 'assignment';
    case Submission = 'submission';
    case LeaveRequest = 'leave_request';

    public function getLabel(): string
    {
        return match ($this) {
            self::Assignment => 'Lampiran tugas',
            self::Submission => 'Lampiran pengumpulan',
            self::LeaveRequest => 'Lampiran surat izin',
        };
    }
}
