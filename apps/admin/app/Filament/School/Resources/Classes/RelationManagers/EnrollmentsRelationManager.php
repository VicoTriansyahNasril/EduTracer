<?php

namespace App\Filament\School\Resources\Classes\RelationManagers;

use App\Academic\AcademicRules;
use App\Enums\SchoolRole;
use App\Filament\School\Support\TenantOptions;
use App\Models\SchoolClass;
use Filament\Actions\CreateAction;
use Filament\Actions\DeleteAction;
use Filament\Forms\Components\Select;
use Filament\Resources\RelationManagers\RelationManager;
use Filament\Schemas\Schema;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Table;

/** Students of a class. A student is in at most one class per academic year. */
class EnrollmentsRelationManager extends RelationManager
{
    protected static string $relationship = 'enrollments';

    protected static ?string $title = 'Siswa';

    public function form(Schema $schema): Schema
    {
        return $schema->components([
            Select::make('student_id')->label('Siswa')
                ->options(fn () => TenantOptions::members(SchoolRole::Student))
                ->searchable()
                ->required()
                ->rule(TenantOptions::check(fn (mixed $value) => app(AcademicRules::class)
                    ->notActiveMember(TenantOptions::school()->getKey(), (string) $value, SchoolRole::Student)
                    ?? app(AcademicRules::class)->studentAlreadyEnrolled($this->schoolClass(), (string) $value))),
        ]);
    }

    public function table(Table $table): Table
    {
        return $table
            ->modelLabel('siswa')
            ->pluralModelLabel('siswa')
            ->modifyQueryUsing(fn ($query) => $query->with('student'))
            ->columns([
                TextColumn::make('student.name')->label('Nama')->searchable(),
                TextColumn::make('student.email')->label('Email'),
            ])
            ->headerActions([CreateAction::make()->label('Tambah siswa')->createAnother(false)])
            ->recordActions([
                DeleteAction::make()->label('Keluarkan')->modalHeading('Keluarkan siswa dari kelas'),
            ]);
    }

    private function schoolClass(): SchoolClass
    {
        /** @var SchoolClass */
        return $this->getOwnerRecord();
    }
}
