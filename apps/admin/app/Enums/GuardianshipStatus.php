<?php

namespace App\Enums;

use Filament\Support\Contracts\HasColor;
use Filament\Support\Contracts\HasLabel;

/** Status tautan orang tua–siswa (guardianships.status). Must match the CHECK constraint and the Rust enum in services/domain. */
enum GuardianshipStatus: string implements HasColor, HasLabel
{
    case Active = 'active';
    case Revoked = 'revoked';

    public function getLabel(): string
    {
        return match ($this) {
            self::Active => 'Aktif',
            self::Revoked => 'Dicabut',
        };
    }

    public function getColor(): string
    {
        return match ($this) {
            self::Active => 'success',
            self::Revoked => 'gray',
        };
    }
}
