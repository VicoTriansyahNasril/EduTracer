<?php

namespace App\Filament\School\Resources\Classes\Tables;

use App\Filament\School\Support\TenantOptions;
use Filament\Actions\DeleteAction;
use Filament\Actions\EditAction;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;

class SchoolClassesTable
{
    public static function configure(Table $table): Table
    {
        return $table
            ->modifyQueryUsing(fn ($query) => $query->withCount('enrollments'))
            ->columns([
                TextColumn::make('name')->label('Kelas')->searchable()->sortable(),
                TextColumn::make('academicYear.name')->label('Tahun ajaran'),
                TextColumn::make('grade_level')->label('Tingkat')->sortable(),
                TextColumn::make('homeroomTeacher.name')->label('Wali kelas')->placeholder('—'),
                TextColumn::make('enrollments_count')->label('Siswa'),
            ])
            ->defaultSort('name')
            ->filters([
                SelectFilter::make('academic_year_id')->label('Tahun ajaran')
                    ->options(fn () => TenantOptions::academicYears())
                    ->default(fn () => TenantOptions::activeAcademicYearId()),
            ])
            ->recordActions([
                EditAction::make(),
                DeleteAction::make()
                    ->modalDescription('Siswa, mapel dan jadwal kelas ini ikut terhapus.'),
            ]);
    }
}
