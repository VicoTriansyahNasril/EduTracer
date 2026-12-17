<?php

namespace App\Filament\School\Resources\AttendanceSessions\RelationManagers;

use App\Enums\AttendanceStatus;
use Filament\Resources\RelationManagers\RelationManager;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Model;

/** Records of one session, read only. */
class RecordsRelationManager extends RelationManager
{
    protected static string $relationship = 'records';

    protected static ?string $title = 'Kehadiran';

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
            ->modelLabel('catatan')
            ->pluralModelLabel('catatan')
            ->modifyQueryUsing(fn ($query) => $query->with(['student', 'recordedBy']))
            ->columns([
                TextColumn::make('student.name')->label('Siswa')->searchable()->sortable(),
                TextColumn::make('status')->label('Status')->badge(),
                TextColumn::make('source')->label('Asal')->badge(),
                TextColumn::make('recorded_at')->label('Waktu')->dateTime('d M Y H:i'),
                TextColumn::make('recordedBy.name')->label('Dicatat oleh')->placeholder('—'),
                TextColumn::make('note')->label('Catatan')->placeholder('—'),
            ])
            ->filters([SelectFilter::make('status')->label('Status')->options(AttendanceStatus::class)]);
    }
}
