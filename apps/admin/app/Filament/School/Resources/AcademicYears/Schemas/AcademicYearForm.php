<?php

namespace App\Filament\School\Resources\AcademicYears\Schemas;

use App\Academic\AcademicRules;
use App\Filament\School\Support\TenantOptions;
use App\Models\AcademicYear;
use Filament\Forms\Components\DatePicker;
use Filament\Forms\Components\TextInput;
use Filament\Schemas\Components\Utilities\Get;
use Filament\Schemas\Schema;
use Illuminate\Validation\Rules\Unique;

class AcademicYearForm
{
    public static function configure(Schema $schema): Schema
    {
        return $schema->components([
            TextInput::make('name')->label('Nama')->placeholder('2026/2027')->required()->maxLength(32)
                ->unique(ignoreRecord: true, modifyRuleUsing: fn (Unique $rule) => $rule->where('school_id', TenantOptions::school()->getKey())),
            DatePicker::make('starts_on')->label('Mulai')->required(),
            DatePicker::make('ends_on')->label('Selesai')->required()->after('starts_on')
                ->rule(TenantOptions::check(fn (mixed $value, Get $get, ?AcademicYear $record) => $record && filled($get('starts_on'))
                    ? app(AcademicRules::class)->yearExcludesTerms($record, (string) $get('starts_on'), (string) $value)
                    : null)),
        ]);
    }
}
