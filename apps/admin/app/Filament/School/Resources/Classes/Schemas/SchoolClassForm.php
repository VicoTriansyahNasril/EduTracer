<?php

namespace App\Filament\School\Resources\Classes\Schemas;

use App\Academic\AcademicRules;
use App\Enums\SchoolRole;
use App\Filament\School\Support\TenantOptions;
use App\Models\SchoolClass;
use Filament\Forms\Components\Select;
use Filament\Forms\Components\TextInput;
use Filament\Schemas\Components\Utilities\Get;
use Filament\Schemas\Schema;

class SchoolClassForm
{
    public static function configure(Schema $schema): Schema
    {
        return $schema->components([
            // Fixed after creation: enrollments carry the class's year in a composite key.
            Select::make('academic_year_id')->label('Tahun ajaran')
                ->options(fn () => TenantOptions::academicYears())
                ->default(fn () => TenantOptions::activeAcademicYearId())
                ->required()
                ->disabledOn('edit')
                ->rule(TenantOptions::existsInSchool('academic_years')),
            TextInput::make('name')->label('Nama kelas')->placeholder('X-1')->required()->maxLength(64)
                ->rule(TenantOptions::check(fn (mixed $value, Get $get, ?SchoolClass $record) => SchoolClass::query()
                    ->where('school_id', TenantOptions::school()->getKey())
                    ->where('academic_year_id', $record?->academic_year_id ?? $get('academic_year_id'))
                    ->where('name', $value)
                    ->when($record, fn ($q) => $q->whereKeyNot($record->getKey()))
                    ->exists() ? 'Nama kelas sudah dipakai di tahun ajaran ini.' : null)),
            Select::make('grade_level')->label('Tingkat')
                ->options(array_combine(range(1, 12), range(1, 12)))
                ->required(),
            Select::make('homeroom_teacher_id')->label('Wali kelas')
                ->options(fn () => TenantOptions::members(SchoolRole::Teacher))
                ->searchable()
                ->rule(TenantOptions::check(fn (mixed $value) => filled($value)
                    ? app(AcademicRules::class)->notActiveMember(TenantOptions::school()->getKey(), (string) $value, SchoolRole::Teacher)
                    : null)),
        ]);
    }
}
