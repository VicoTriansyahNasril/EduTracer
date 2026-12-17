<?php

namespace App\Filament\School\Resources\Assignments\Tables;

use App\Filament\School\Support\TenantOptions;
use App\Models\SchoolClass;
use Filament\Actions\ViewAction;
use Filament\Forms\Components\DatePicker;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\Filter;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Builder;

class AssignmentsTable
{
    public static function configure(Table $table): Table
    {
        return $table
            ->modifyQueryUsing(fn (Builder $query) => $query->withCount([
                'submissions',
                'submissions as graded_count' => fn (Builder $q) => $q->where('status', 'graded'),
            ]))
            ->columns([
                TextColumn::make('title')->label('Judul')->searchable()->wrap(),
                TextColumn::make('classSubject.schoolClass.name')->label('Kelas'),
                TextColumn::make('classSubject.subject.name')->label('Mapel'),
                TextColumn::make('due_at')->label('Tenggat')->dateTime('d M Y H:i')->sortable(),
                TextColumn::make('createdBy.name')->label('Guru')->placeholder('—')->toggleable(),
                TextColumn::make('submissions_count')->label('Dikumpulkan'),
                TextColumn::make('graded_count')->label('Dinilai'),
            ])
            ->defaultSort('due_at', 'desc')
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
                SelectFilter::make('subject')->label('Mapel')
                    ->options(fn () => TenantOptions::subjects())
                    ->query(fn (Builder $query, array $data) => $query->when($data['value'] ?? null,
                        fn (Builder $q, string $subjectId) => $q->whereHas('classSubject', fn (Builder $cs) => $cs->where('subject_id', $subjectId)))),
                Filter::make('due')->label('Tenggat')
                    ->schema([
                        DatePicker::make('from')->label('Dari'),
                        DatePicker::make('to')->label('Sampai'),
                    ])
                    ->query(fn (Builder $query, array $data) => $query
                        ->when($data['from'] ?? null, fn (Builder $q, string $d) => $q->whereDate('due_at', '>=', $d))
                        ->when($data['to'] ?? null, fn (Builder $q, string $d) => $q->whereDate('due_at', '<=', $d))),
            ])
            ->recordActions([ViewAction::make()]);
    }
}
