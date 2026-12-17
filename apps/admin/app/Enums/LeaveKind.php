<?php

namespace App\Enums;

use Filament\Support\Contracts\HasColor;
use Filament\Support\Contracts\HasLabel;

/** Jenis surat izin (leave_requests.kind). Must match the CHECK constraint and the Rust enum in services/domain. */
enum LeaveKind: string implements HasColor, HasLabel
{
    case Sick = 'sick';
    case Excused = 'excused';
    case Other = 'other';

    public function getLabel(): string
    {
        return match ($this) {
            self::Sick => 'Sakit',
            self::Excused => 'Izin',
            self::Other => 'Lainnya',
        };
    }

    public function getColor(): string
    {
        return match ($this) {
            self::Sick => 'warning',
            self::Excused => 'info',
            self::Other => 'gray',
        };
    }
}
