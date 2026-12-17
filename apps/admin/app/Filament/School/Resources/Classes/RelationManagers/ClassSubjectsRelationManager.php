<?php

namespace App\Filament\School\Resources\Classes\RelationManagers;

use App\Academic\AcademicRules;
use App\Enums\SchoolRole;
use App\Filament\School\Support\TenantOptions;
use App\Models\ClassSubject;
use Filament\Actions\CreateAction;
use Filament\Actions\DeleteAction;
use Filament\Actions\EditAction;
use Filament\Forms\Components\Select;
use Filament\Resources\RelationManagers\RelationManager;
use Filament\Schemas\Schema;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Table;

/** Subjects taught in a class and their teacher (pengampu). */
class ClassSubjectsRelationManager extends RelationManager
{
    protected static string $relationship = 'classSubjects';

    protected static ?string $title = 'Mapel & pengampu';

    public function form(Schema $schema): Schema
    {
        return $schema->components([
            Select::make('subject_id')->label('Mapel')
                ->options(fn () => TenantOptions::subjects())
                ->searchable()
                ->required()
                ->rule(TenantOptions::existsInSchool('subjects'))
                ->rule(TenantOptions::check(fn (mixed $value, ?ClassSubject $record) => ClassSubject::query()
                    ->where('class_id', $this->getOwnerRecord()->getKey())
                    ->where('subject_id', $value)
                    ->when($record, fn ($q) => $q->whereKeyNot($record->getKey()))
                    ->exists() ? 'Mapel ini sudah ada di kelas ini.' : null)),
            Select::make('teacher_id')->label('Guru pengampu')
                ->options(fn () => TenantOptions::members(SchoolRole::Teacher))
                ->searchable()
                ->rule(TenantOptions::check(function (mixed $value, ?ClassSubject $record) {
                    if (blank($value)) {
                        return null;
                    }
                    $rules = app(AcademicRules::class);

                    return $rules->notActiveMember(TenantOptions::school()->getKey(), (string) $value, SchoolRole::Teacher)
                        ?? ($record ? $rules->teacherConflict($record, (string) $value) : null);
                })),
        ]);
    }

    public function table(Table $table): Table
    {
        return $table
            ->modelLabel('mapel')
            ->pluralModelLabel('mapel')
            ->modifyQueryUsing(fn ($query) => $query->with(['subject', 'teacher'])->withCount('schedules'))
            ->columns([
                TextColumn::make('subject.code')->label('Kode'),
                TextColumn::make('subject.name')->label('Mapel'),
                TextColumn::make('teacher.name')->label('Guru')->placeholder('Belum ditentukan'),
                TextColumn::make('schedules_count')->label('Jadwal/minggu'),
            ])
            ->headerActions([CreateAction::make()->label('Tambah mapel')])
            ->recordActions([
                EditAction::make(),
                DeleteAction::make()->modalDescription('Jadwal mapel ini di kelas ini ikut terhapus.'),
            ]);
    }
}
