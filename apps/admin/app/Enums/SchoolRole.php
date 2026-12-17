<?php

namespace App\Enums;

use Filament\Support\Contracts\HasColor;
use Filament\Support\Contracts\HasLabel;

/** Must match the CHECK constraint on school_memberships.role and domain::SchoolRole in Rust. */
enum SchoolRole: string implements HasColor, HasLabel
{
    case SchoolAdmin = 'school_admin';
    case Teacher = 'teacher';
    case Student = 'student';
    case Parent = 'parent';

    public function getLabel(): string
    {
        return match ($this) {
            self::SchoolAdmin => 'Admin Sekolah',
            self::Teacher => 'Guru',
            self::Student => 'Siswa',
            self::Parent => 'Orang Tua',
        };
    }

    public function getColor(): string
    {
        return match ($this) {
            self::SchoolAdmin => 'danger',
            self::Teacher => 'info',
            self::Student => 'success',
            self::Parent => 'warning',
        };
    }
}
