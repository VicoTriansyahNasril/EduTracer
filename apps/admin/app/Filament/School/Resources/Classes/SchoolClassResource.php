<?php

namespace App\Filament\School\Resources\Classes;

use App\Filament\School\Resources\Classes\Pages\CreateSchoolClass;
use App\Filament\School\Resources\Classes\Pages\EditSchoolClass;
use App\Filament\School\Resources\Classes\Pages\ListSchoolClasses;
use App\Filament\School\Resources\Classes\RelationManagers\ClassSubjectsRelationManager;
use App\Filament\School\Resources\Classes\RelationManagers\EnrollmentsRelationManager;
use App\Filament\School\Resources\Classes\Schemas\SchoolClassForm;
use App\Filament\School\Resources\Classes\Tables\SchoolClassesTable;
use App\Models\SchoolClass;
use BackedEnum;
use Filament\Resources\Resource;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Builder;
use UnitEnum;

/** Classes (rombel) of the tenant school, with students and teaching assignments. */
class SchoolClassResource extends Resource
{
    protected static ?string $model = SchoolClass::class;

    protected static ?string $slug = 'classes';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'classes';

    protected static ?string $modelLabel = 'kelas';

    protected static ?string $pluralModelLabel = 'kelas';

    protected static string|UnitEnum|null $navigationGroup = 'Akademik';

    protected static ?int $navigationSort = 3;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedUserGroup;

    public static function form(Schema $schema): Schema
    {
        return SchoolClassForm::configure($schema);
    }

    public static function table(Table $table): Table
    {
        return SchoolClassesTable::configure($table);
    }

    public static function getEloquentQuery(): Builder
    {
        return parent::getEloquentQuery()->with(['academicYear', 'homeroomTeacher']);
    }

    public static function getRelations(): array
    {
        return [EnrollmentsRelationManager::class, ClassSubjectsRelationManager::class];
    }

    public static function getPages(): array
    {
        return [
            'index' => ListSchoolClasses::route('/'),
            'create' => CreateSchoolClass::route('/create'),
            'edit' => EditSchoolClass::route('/{record}/edit'),
        ];
    }
}
