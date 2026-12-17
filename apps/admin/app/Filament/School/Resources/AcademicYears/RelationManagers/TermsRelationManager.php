<?php

namespace App\Filament\School\Resources\AcademicYears\RelationManagers;

use App\Academic\AcademicRules;
use App\Filament\School\Support\TenantOptions;
use App\Models\AcademicYear;
use Filament\Actions\CreateAction;
use Filament\Actions\DeleteAction;
use Filament\Actions\EditAction;
use Filament\Forms\Components\DatePicker;
use Filament\Forms\Components\TextInput;
use Filament\Resources\RelationManagers\RelationManager;
use Filament\Schemas\Components\Utilities\Get;
use Filament\Schemas\Schema;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Table;
use Illuminate\Validation\Rules\Unique;

/** Semesters of an academic year; dates must stay inside the year (also a DB trigger). */
class TermsRelationManager extends RelationManager
{
    protected static string $relationship = 'terms';

    protected static ?string $title = 'Semester';

    public function form(Schema $schema): Schema
    {
        return $schema->components([
            TextInput::make('name')->label('Nama')->placeholder('Ganjil')->required()->maxLength(32)
                ->unique(ignoreRecord: true, modifyRuleUsing: fn (Unique $rule) => $rule->where('academic_year_id', $this->getOwnerRecord()->getKey())),
            DatePicker::make('starts_on')->label('Mulai')->required(),
            DatePicker::make('ends_on')->label('Selesai')->required()->after('starts_on')
                ->rule(TenantOptions::check(fn (mixed $value, Get $get) => filled($get('starts_on')) && filled($value)
                    ? app(AcademicRules::class)->termOutsideYear($this->year(), (string) $get('starts_on'), (string) $value)
                    : null)),
        ]);
    }

    public function table(Table $table): Table
    {
        return $table
            ->modelLabel('semester')
            ->pluralModelLabel('semester')
            ->columns([
                TextColumn::make('name')->label('Nama'),
                TextColumn::make('starts_on')->label('Mulai')->date('d/m/Y'),
                TextColumn::make('ends_on')->label('Selesai')->date('d/m/Y'),
            ])
            ->headerActions([CreateAction::make()->label('Tambah semester')])
            ->recordActions([EditAction::make(), DeleteAction::make()]);
    }

    private function year(): AcademicYear
    {
        /** @var AcademicYear */
        return $this->getOwnerRecord();
    }
}
