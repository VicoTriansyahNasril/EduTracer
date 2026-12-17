<?php

namespace App\Filament\School\Resources\GradeItems\RelationManagers;

use Filament\Resources\RelationManagers\RelationManager;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Model;

/** Scores of one grade item, read only. */
class GradesRelationManager extends RelationManager
{
    protected static string $relationship = 'grades';

    protected static ?string $title = 'Nilai siswa';

    public function isReadOnly(): bool
    {
        return true;
    }

    public static function canViewForRecord(Model $ownerRecord, string $pageClass): bool
    {
        return true;
    }

    public function table(Table $table): Table
    {
        return $table
            ->modelLabel('nilai')
            ->pluralModelLabel('nilai')
            ->modifyQueryUsing(fn ($query) => $query->with(['student', 'gradedBy']))
            ->columns([
                TextColumn::make('student.name')->label('Siswa')->searchable()->sortable(),
                TextColumn::make('score')->label('Nilai')->sortable(),
                TextColumn::make('gradedBy.name')->label('Dinilai oleh')->placeholder('—')->toggleable(),
                TextColumn::make('updated_at')->label('Diperbarui')->dateTime('d M Y H:i')->toggleable(),
            ]);
    }
}
