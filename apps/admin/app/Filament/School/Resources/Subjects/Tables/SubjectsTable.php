<?php

namespace App\Filament\School\Resources\Subjects\Tables;

use App\Models\Subject;
use Filament\Actions\DeleteAction;
use Filament\Actions\EditAction;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Table;

class SubjectsTable
{
    public static function configure(Table $table): Table
    {
        return $table
            ->modifyQueryUsing(fn ($query) => $query->withCount('classSubjects'))
            ->columns([
                TextColumn::make('code')->label('Kode')->searchable()->sortable(),
                TextColumn::make('name')->label('Nama')->searchable()->sortable(),
                TextColumn::make('class_subjects_count')->label('Dipakai di kelas'),
            ])
            ->defaultSort('code')
            ->recordActions([
                EditAction::make(),
                // class_subjects reference subjects with RESTRICT.
                DeleteAction::make()->visible(fn (Subject $record) => $record->class_subjects_count === 0),
            ]);
    }
}
