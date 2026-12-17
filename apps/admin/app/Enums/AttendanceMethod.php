<?php

namespace App\Enums;

use Filament\Support\Contracts\HasColor;
use Filament\Support\Contracts\HasLabel;

/** Cara presensi (attendance_sessions.method). Must match the CHECK constraint and the Rust enum in services/domain. */
enum AttendanceMethod: string implements HasColor, HasLabel
{
    case Manual = 'manual';
    case Qr = 'qr';

    public function getLabel(): string
    {
        return match ($this) {
            self::Manual => 'Manual',
            self::Qr => 'QR',
        };
    }

    public function getColor(): string
    {
        return match ($this) {
            self::Manual => 'gray',
            self::Qr => 'info',
        };
    }
}
