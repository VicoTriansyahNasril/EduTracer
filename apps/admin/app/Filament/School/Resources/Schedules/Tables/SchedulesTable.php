<?php

namespace App\Filament\School\Resources\Schedules\Tables;

use App\Academic\Weekday;
use App\Enums\SchoolRole;
use App\Filament\School\Support\TenantOptions;
use App\Models\SchoolClass;
use Filament\Actions\DeleteAction;
use Filament\Actions\EditAction;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Builder;

class SchedulesTable
{
    public static function configure(Table $table): Table
    {
        return $table
            ->columns([
                TextColumn::make('day_of_week')->label('Hari')->badge(),
                TextColumn::make('starts_at')->label('Mulai')->formatStateUsing(fn (?string $state) => $state ? substr($state, 0, 5) : null),
                TextColumn::make('ends_at')->label('Selesai')->formatStateUsing(fn (?string $state) => $state ? substr($state, 0, 5) : null),
                TextColumn::make('classSubject.schoolClass.name')->label('Kelas'),
                TextColumn::make('classSubject.subject.name')->label('Mapel'),
                TextColumn::make('classSubject.teacher.name')->label('Guru')->placeholder('—'),
                TextColumn::make('room')->label('Ruang')->placeholder('—'),
            ])
            ->defaultSort(fn (Builder $query) => $query->orderBy('day_of_week')->orderBy('starts_at'))
            ->filters([
                SelectFilter::make('class')->label('Kelas')
                    ->options(fn () => SchoolClass::query()
                        ->where('school_id', TenantOptions::school()->getKey())
                        ->with('academicYear')
                        ->orderBy('name')
                        ->get()
                        ->mapWithKeys(fn (SchoolClass $c) => [$c->id => "{$c->name} · {$c->academicYear->name}"])
                        ->all())
                    ->query(fn (Builder $query, array $data) => $query->when($data['value'] ?? null,
                        fn (Builder $q, string $classId) => $q->whereHas('classSubject', fn (Builder $cs) => $cs->where('class_id', $classId)))),
                SelectFilter::make('teacher')->label('Guru')
                    ->options(fn () => TenantOptions::members(SchoolRole::Teacher))
                    ->query(fn (Builder $query, array $data) => $query->when($data['value'] ?? null,
                        fn (Builder $q, string $teacherId) => $q->whereHas('classSubject', fn (Builder $cs) => $cs->where('teacher_id', $teacherId)))),
                SelectFilter::make('day_of_week')->label('Hari')->options(Weekday::class),
            ])
            ->recordActions([EditAction::make(), DeleteAction::make()]);
    }
}
