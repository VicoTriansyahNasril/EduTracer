<?php

namespace App\Enums;

use Filament\Support\Contracts\HasColor;
use Filament\Support\Contracts\HasLabel;

/** Status pengumpulan tugas (submissions.status). Must match the CHECK constraint and the Rust enum in services/domain. */
enum SubmissionStatus: string implements HasColor, HasLabel
{
    case Submitted = 'submitted';
    case Graded = 'graded';

    public function getLabel(): string
    {
        return match ($this) {
            self::Submitted => 'Dikumpulkan',
            self::Graded => 'Dinilai',
        };
    }

    public function getColor(): string
    {
        return match ($this) {
            self::Submitted => 'info',
            self::Graded => 'success',
        };
    }
}
