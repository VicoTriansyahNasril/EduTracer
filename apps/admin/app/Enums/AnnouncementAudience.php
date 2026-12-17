<?php

namespace App\Enums;

use Filament\Support\Contracts\HasColor;
use Filament\Support\Contracts\HasLabel;

/** Penerima pengumuman (announcements.audience). Must match the CHECK constraint and the Rust enum in services/domain. */
enum AnnouncementAudience: string implements HasColor, HasLabel
{
    case All = 'all';
    case Parents = 'parents';
    case Students = 'students';
    case Teachers = 'teachers';

    public function getLabel(): string
    {
        return match ($this) {
            self::All => 'Semua',
            self::Parents => 'Orang tua',
            self::Students => 'Siswa',
            self::Teachers => 'Guru',
        };
    }

    public function getColor(): string
    {
        return match ($this) {
            self::All => 'primary',
            self::Parents => 'info',
            self::Students => 'info',
            self::Teachers => 'info',
        };
    }
}
