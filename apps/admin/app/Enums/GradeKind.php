<?php

namespace App\Enums;

use Filament\Support\Contracts\HasLabel;

/** Jenis item nilai (grade_items.kind). Must match the CHECK constraint and the Rust enum in services/domain. */
enum GradeKind: string implements HasLabel
{
    case Assignment = 'assignment';
    case Quiz = 'quiz';
    case Midterm = 'midterm';
    case Final = 'final';

    public function getLabel(): string
    {
        return match ($this) {
            self::Assignment => 'Tugas',
            self::Quiz => 'Kuis',
            self::Midterm => 'UTS',
            self::Final => 'UAS',
        };
    }
}
