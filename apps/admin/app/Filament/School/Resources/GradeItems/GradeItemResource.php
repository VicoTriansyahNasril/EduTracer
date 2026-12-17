<?php

namespace App\Filament\School\Resources\GradeItems;

use App\Enums\GradeKind;
use App\Filament\School\Resources\GradeItems\Pages\ListGradeItems;
use App\Filament\School\Resources\GradeItems\Pages\ViewGradeItem;
use App\Filament\School\Resources\GradeItems\RelationManagers\GradesRelationManager;
use App\Filament\School\Support\TenantOptions;
use App\Models\GradeItem;
use App\Models\SchoolClass;
use App\Models\Term;
use BackedEnum;
use Filament\Actions\ViewAction;
use Filament\Infolists\Components\TextEntry;
use Filament\Resources\Resource;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Model;
use UnitEnum;

/**
 * Grade items (tugas, kuis, UTS, UAS) and their scores, read only: teachers
 * enter them in the mobile app.
 */
class GradeItemResource extends Resource
{
    protected static ?string $model = GradeItem::class;

    protected static ?string $slug = 'grade-items';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'gradeItems';

    protected static ?string $modelLabel = 'item nilai';

    protected static ?string $pluralModelLabel = 'item nilai';

    protected static string|UnitEnum|null $navigationGroup = 'Nilai';

    protected static ?int $navigationSort = 1;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedCalculator;

    protected static ?string $recordTitleAttribute = 'title';

    public static function canCreate(): bool
    {
        return false;
    }

    public static function canEdit(Model $record): bool
    {
        return false;
    }

    public static function canDelete(Model $record): bool
    {
        return false;
    }

    public static function canDeleteAny(): bool
    {
        return false;
    }

    /** Terms of the tenant, newest year first, labelled with the year. @return array<string, string> */
    public static function termOptions(): array
    {
        return Term::query()
            ->where('terms.school_id', TenantOptions::school()->getKey())
            ->join('academic_years', 'academic_years.id', '=', 'terms.academic_year_id')
            ->orderByDesc('academic_years.starts_on')
            ->orderBy('terms.starts_on')
            ->select('terms.*', 'academic_years.name as year_name')
            ->get()
            ->mapWithKeys(fn (Term $t) => [$t->id => "{$t->name} · {$t->getAttribute('year_name')}"])
            ->all();
    }

    public static function table(Table $table): Table
    {
        return $table
            ->modifyQueryUsing(fn (Builder $query) => $query->withCount('grades'))
            ->columns([
                TextColumn::make('title')->label('Judul')->searchable()->wrap(),
                TextColumn::make('kind')->label('Jenis')->badge(),
                TextColumn::make('classSubject.schoolClass.name')->label('Kelas'),
                TextColumn::make('classSubject.subject.name')->label('Mapel'),
                TextColumn::make('term.name')->label('Semester')->toggleable(),
                TextColumn::make('weight')->label('Bobot'),
                TextColumn::make('max_score')->label('Maks.')->toggleable(),
                TextColumn::make('grades_count')->label('Dinilai'),
            ])
            ->defaultSort('created_at', 'desc')
            ->filters([
                SelectFilter::make('class')->label('Kelas')
                    ->options(fn () => SchoolClass::query()
                        ->where('school_id', TenantOptions::school()->getKey())
                        ->with('academicYear')->orderBy('name')->get()
                        ->mapWithKeys(fn (SchoolClass $c) => [$c->id => "{$c->name} · {$c->academicYear->name}"])
                        ->all())
                    ->query(fn (Builder $query, array $data) => $query->when($data['value'] ?? null,
                        fn (Builder $q, string $classId) => $q->whereHas('classSubject', fn (Builder $cs) => $cs->where('class_id', $classId)))),
                SelectFilter::make('subject')->label('Mapel')
                    ->options(fn () => TenantOptions::subjects())
                    ->query(fn (Builder $query, array $data) => $query->when($data['value'] ?? null,
                        fn (Builder $q, string $subjectId) => $q->whereHas('classSubject', fn (Builder $cs) => $cs->where('subject_id', $subjectId)))),
                SelectFilter::make('term_id')->label('Semester')->options(fn () => self::termOptions()),
                SelectFilter::make('kind')->label('Jenis')->options(GradeKind::class),
            ])
            ->recordActions([ViewAction::make()]);
    }

    public static function infolist(Schema $schema): Schema
    {
        return $schema->columns(['default' => 1, 'md' => 3])->components([
            TextEntry::make('title')->label('Judul')->columnSpanFull(),
            TextEntry::make('kind')->label('Jenis')->badge(),
            TextEntry::make('classSubject.schoolClass.name')->label('Kelas'),
            TextEntry::make('classSubject.subject.name')->label('Mapel'),
            TextEntry::make('term.name')->label('Semester'),
            TextEntry::make('weight')->label('Bobot'),
            TextEntry::make('max_score')->label('Nilai maksimum'),
            TextEntry::make('assignment.title')->label('Dari tugas')->placeholder('—'),
            TextEntry::make('createdBy.name')->label('Dibuat oleh')->placeholder('—'),
        ]);
    }

    public static function getEloquentQuery(): Builder
    {
        return parent::getEloquentQuery()->with(['classSubject.schoolClass', 'classSubject.subject', 'term', 'assignment', 'createdBy']);
    }

    public static function getRelations(): array
    {
        return [GradesRelationManager::class];
    }

    public static function getPages(): array
    {
        return [
            'index' => ListGradeItems::route('/'),
            'view' => ViewGradeItem::route('/{record}'),
        ];
    }
}
