<?php

namespace App\Filament\School\Resources\Assignments\RelationManagers;

use App\Enums\SubmissionStatus;
use Filament\Resources\RelationManagers\RelationManager;
use Filament\Tables\Columns\IconColumn;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Model;

/** Submissions of one assignment, read only. */
class SubmissionsRelationManager extends RelationManager
{
    protected static string $relationship = 'submissions';

    protected static ?string $title = 'Pengumpulan';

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
            ->modelLabel('pengumpulan')
            ->pluralModelLabel('pengumpulan')
            ->modifyQueryUsing(fn ($query) => $query->with(['student', 'gradedBy'])->withCount('attachments'))
            ->columns([
                TextColumn::make('student.name')->label('Siswa')->searchable()->sortable(),
                TextColumn::make('status')->label('Status')->badge(),
                TextColumn::make('submitted_at')->label('Dikumpulkan')->dateTime('d M Y H:i')->sortable(),
                IconColumn::make('is_late')->label('Terlambat')->boolean(),
                TextColumn::make('score')->label('Nilai')->placeholder('—'),
                TextColumn::make('attachments_count')->label('Lampiran'),
                TextColumn::make('feedback')->label('Umpan balik')->placeholder('—')->wrap()->toggleable(),
                TextColumn::make('gradedBy.name')->label('Dinilai oleh')->placeholder('—')->toggleable(),
            ])
            ->filters([SelectFilter::make('status')->label('Status')->options(SubmissionStatus::class)]);
    }
}
