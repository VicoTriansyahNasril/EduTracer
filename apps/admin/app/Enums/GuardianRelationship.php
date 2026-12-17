<?php

namespace App\Enums;

use Filament\Support\Contracts\HasColor;
use Filament\Support\Contracts\HasLabel;

/** Hubungan orang tua dengan siswa (guardianships.relationship, guardian_invites.relationship). Must match the CHECK constraint and the Rust enum in services/domain. */
enum GuardianRelationship: string implements HasColor, HasLabel
{
    case Father = 'father';
    case Mother = 'mother';
    case Guardian = 'guardian';

    public function getLabel(): string
    {
        return match ($this) {
            self::Father => 'Ayah',
            self::Mother => 'Ibu',
            self::Guardian => 'Wali',
        };
    }

    public function getColor(): string
    {
        return match ($this) {
            self::Father => 'info',
            self::Mother => 'info',
            self::Guardian => 'gray',
        };
    }
}
