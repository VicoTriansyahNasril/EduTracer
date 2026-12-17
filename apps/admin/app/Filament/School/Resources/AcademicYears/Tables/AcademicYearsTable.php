<?php

namespace App\Filament\School\Resources\AcademicYears\Tables;

use App\Models\AcademicYear;
use Filament\Actions\Action;
use Filament\Actions\EditAction;
use Filament\Tables\Columns\IconColumn;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Table;

class AcademicYearsTable
{
    public static function configure(Table $table): Table
    {
        return $table
            ->modifyQueryUsing(fn ($query) => $query->withCount('terms'))
            ->columns([
                TextColumn::make('name')->label('Nama')->searchable(),
                TextColumn::make('starts_on')->label('Mulai')->date('d/m/Y')->sortable(),
                TextColumn::make('ends_on')->label('Selesai')->date('d/m/Y'),
                TextColumn::make('terms_count')->label('Semester'),
                IconColumn::make('is_active')->label('Aktif')->boolean(),
            ])
            ->defaultSort('starts_on', 'desc')
            ->recordActions([
                Action::make('activate')
                    ->label('Jadikan aktif')
                    ->icon('heroicon-o-check-circle')
                    ->color('success')
                    ->requiresConfirmation()
                    ->modalDescription('Tahun ajaran aktif lainnya di sekolah ini akan dinonaktifkan.')
                    ->visible(fn (AcademicYear $record) => ! $record->is_active)
                    ->action(fn (AcademicYear $record) => $record->activate()),
                EditAction::make(),
            ]);
    }
}
