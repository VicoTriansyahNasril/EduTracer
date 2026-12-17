<?php

namespace App\Filament\School\Resources\AttendanceSessions\Tables;

use App\Enums\AttendanceSessionStatus;
use App\Enums\AttendanceStatus;
use App\Filament\School\Support\TenantOptions;
use App\Models\SchoolClass;
use Filament\Actions\ViewAction;
use Filament\Forms\Components\DatePicker;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\Filter;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Builder;

class AttendanceSessionsTable
{
    public static function configure(Table $table): Table
    {
        $counts = [];
        foreach (AttendanceStatus::cases() as $status) {
            $counts["records as {$status->value}_count"] = fn (Builder $q) => $q->where('status', $status->value);
        }

        return $table
            ->modifyQueryUsing(fn (Builder $query) => $query->withCount($counts))
            ->columns([
                TextColumn::make('session_date')->label('Tanggal')->date('d M Y')->sortable(),
                TextColumn::make('classSubject.schoolClass.name')->label('Kelas'),
                TextColumn::make('classSubject.subject.name')->label('Mapel'),
                TextColumn::make('openedBy.name')->label('Guru')->placeholder('—'),
                TextColumn::make('method')->label('Cara')->badge(),
                TextColumn::make('status')->label('Status')->badge(),
                ...array_map(fn (AttendanceStatus $s) => TextColumn::make("{$s->value}_count")->label($s->getLabel()),
                    AttendanceStatus::cases()),
            ])
            ->defaultSort(fn (Builder $query) => $query->orderByDesc('session_date')->orderByDesc('opened_at'))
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
                SelectFilter::make('status')->label('Status')->options(AttendanceSessionStatus::class),
                Filter::make('dates')->label('Tanggal')
                    ->schema([
                        DatePicker::make('from')->label('Dari'),
                        DatePicker::make('to')->label('Sampai'),
                    ])
                    ->query(fn (Builder $query, array $data) => $query
                        ->when($data['from'] ?? null, fn (Builder $q, string $d) => $q->whereDate('session_date', '>=', $d))
                        ->when($data['to'] ?? null, fn (Builder $q, string $d) => $q->whereDate('session_date', '<=', $d))),
            ])
            ->recordActions([ViewAction::make()]);
    }
}
