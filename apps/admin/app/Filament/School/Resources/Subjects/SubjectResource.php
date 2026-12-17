<?php

namespace App\Filament\School\Resources\Subjects;

use App\Filament\School\Resources\Subjects\Pages\CreateSubject;
use App\Filament\School\Resources\Subjects\Pages\EditSubject;
use App\Filament\School\Resources\Subjects\Pages\ListSubjects;
use App\Filament\School\Resources\Subjects\Schemas\SubjectForm;
use App\Filament\School\Resources\Subjects\Tables\SubjectsTable;
use App\Models\Subject;
use BackedEnum;
use Filament\Resources\Resource;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Table;
use UnitEnum;

/** Mata pelajaran of the tenant school. */
class SubjectResource extends Resource
{
    protected static ?string $model = Subject::class;

    protected static ?string $slug = 'subjects';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'subjects';

    protected static ?string $modelLabel = 'mapel';

    protected static ?string $pluralModelLabel = 'mapel';

    protected static string|UnitEnum|null $navigationGroup = 'Akademik';

    protected static ?int $navigationSort = 2;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedBookOpen;

    public static function form(Schema $schema): Schema
    {
        return SubjectForm::configure($schema);
    }

    public static function table(Table $table): Table
    {
        return SubjectsTable::configure($table);
    }

    public static function getPages(): array
    {
        return [
            'index' => ListSubjects::route('/'),
            'create' => CreateSubject::route('/create'),
            'edit' => EditSubject::route('/{record}/edit'),
        ];
    }
}
