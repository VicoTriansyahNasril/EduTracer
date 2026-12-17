<?php

namespace App\Enums;

use Filament\Support\Contracts\HasColor;
use Filament\Support\Contracts\HasLabel;

/** Status kehadiran (attendance_records.status). Must match the CHECK constraint and the Rust enum in services/domain. */
enum AttendanceStatus: string implements HasColor, HasLabel
{
    case Present = 'present';
    case Late = 'late';
    case Sick = 'sick';
    case Excused = 'excused';
    case Absent = 'absent';

    public function getLabel(): string
    {
        return match ($this) {
            self::Present => 'Hadir',
            self::Late => 'Terlambat',
            self::Sick => 'Sakit',
            self::Excused => 'Izin',
            self::Absent => 'Alpa',
        };
    }

    public function getColor(): string
    {
        return match ($this) {
            self::Present => 'success',
            self::Late => 'warning',
            self::Sick => 'info',
            self::Excused => 'gray',
            self::Absent => 'danger',
        };
    }
}
