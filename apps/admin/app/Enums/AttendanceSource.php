<?php

namespace App\Enums;

use Filament\Support\Contracts\HasColor;
use Filament\Support\Contracts\HasLabel;

/** Asal catatan kehadiran (attendance_records.source). Must match the CHECK constraint and the Rust enum in services/domain. */
enum AttendanceSource: string implements HasColor, HasLabel
{
    case Manual = 'manual';
    case Qr = 'qr';
    case System = 'system';

    public function getLabel(): string
    {
        return match ($this) {
            self::Manual => 'Guru',
            self::Qr => 'Pindai QR',
            self::System => 'Otomatis saat ditutup',
        };
    }

    public function getColor(): string
    {
        return match ($this) {
            self::Manual => 'gray',
            self::Qr => 'info',
            self::System => 'warning',
        };
    }
}
