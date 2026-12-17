<?php

namespace App\Filament\School\Resources\AcademicYears;

use App\Filament\School\Resources\AcademicYears\Pages\CreateAcademicYear;
use App\Filament\School\Resources\AcademicYears\Pages\EditAcademicYear;
use App\Filament\School\Resources\AcademicYears\Pages\ListAcademicYears;
use App\Filament\School\Resources\AcademicYears\RelationManagers\TermsRelationManager;
use App\Filament\School\Resources\AcademicYears\Schemas\AcademicYearForm;
use App\Filament\School\Resources\AcademicYears\Tables\AcademicYearsTable;
use App\Models\AcademicYear;
use BackedEnum;
use Filament\Resources\Resource;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Table;
use UnitEnum;

/** Tahun ajaran of the tenant school, with their terms (semesters). */
class AcademicYearResource extends Resource
{
    protected static ?string $model = AcademicYear::class;

    protected static ?string $slug = 'academic-years';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'academicYears';

    protected static ?string $modelLabel = 'tahun ajaran';

    protected static ?string $pluralModelLabel = 'tahun ajaran';

    protected static string|UnitEnum|null $navigationGroup = 'Akademik';

    protected static ?int $navigationSort = 1;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedCalendarDays;

    public static function form(Schema $schema): Schema
    {
        return AcademicYearForm::configure($schema);
    }

    public static function table(Table $table): Table
    {
        return AcademicYearsTable::configure($table);
    }

    public static function getRelations(): array
    {
        return [TermsRelationManager::class];
    }

    public static function getPages(): array
    {
        return [
            'index' => ListAcademicYears::route('/'),
            'create' => CreateAcademicYear::route('/create'),
            'edit' => EditAcademicYear::route('/{record}/edit'),
        ];
    }
}
