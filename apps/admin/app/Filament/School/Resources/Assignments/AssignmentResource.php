<?php

namespace App\Filament\School\Resources\Assignments;

use App\Filament\School\Resources\Assignments\Pages\ListAssignments;
use App\Filament\School\Resources\Assignments\Pages\ViewAssignment;
use App\Filament\School\Resources\Assignments\RelationManagers\SubmissionsRelationManager;
use App\Filament\School\Resources\Assignments\Tables\AssignmentsTable;
use App\Models\Assignment;
use App\Models\Attachment;
use BackedEnum;
use Filament\Infolists\Components\IconEntry;
use Filament\Infolists\Components\RepeatableEntry;
use Filament\Infolists\Components\TextEntry;
use Filament\Resources\Resource;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Model;
use UnitEnum;

/**
 * Assignments of the tenant school, read only: teachers create, edit and
 * grade them in the mobile app. Files are listed by name and size; they are
 * stored in object storage and not downloadable from the panel.
 */
class AssignmentResource extends Resource
{
    protected static ?string $model = Assignment::class;

    protected static ?string $slug = 'assignments';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'assignments';

    protected static ?string $modelLabel = 'tugas';

    protected static ?string $pluralModelLabel = 'tugas';

    protected static string|UnitEnum|null $navigationGroup = 'Tugas';

    protected static ?int $navigationSort = 1;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedDocumentText;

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

    public static function table(Table $table): Table
    {
        return AssignmentsTable::configure($table);
    }

    public static function infolist(Schema $schema): Schema
    {
        return $schema->columns(['default' => 1, 'md' => 3])->components([
            TextEntry::make('title')->label('Judul')->columnSpanFull(),
            TextEntry::make('classSubject.schoolClass.name')->label('Kelas'),
            TextEntry::make('classSubject.subject.name')->label('Mapel'),
            TextEntry::make('createdBy.name')->label('Dibuat oleh')->placeholder('—'),
            TextEntry::make('due_at')->label('Tenggat')->dateTime('d M Y H:i'),
            TextEntry::make('max_score')->label('Nilai maksimum'),
            IconEntry::make('allow_late')->label('Terima terlambat')->boolean(),
            TextEntry::make('description')->label('Deskripsi')->placeholder('—')->columnSpanFull(),
            RepeatableEntry::make('attachments')->label('Lampiran')
                ->schema([
                    TextEntry::make('filename')->label('Nama file'),
                    TextEntry::make('content_type')->label('Jenis'),
                    TextEntry::make('size_bytes')->label('Ukuran')
                        ->formatStateUsing(fn (Attachment $record) => $record->sizeLabel()),
                ])
                ->columns(['default' => 1, 'sm' => 3])
                ->placeholder('Tidak ada lampiran')
                ->columnSpanFull(),
        ]);
    }

    public static function getEloquentQuery(): Builder
    {
        return parent::getEloquentQuery()->with(['classSubject.schoolClass', 'classSubject.subject', 'createdBy', 'attachments']);
    }

    public static function getRelations(): array
    {
        return [SubmissionsRelationManager::class];
    }

    public static function getPages(): array
    {
        return [
            'index' => ListAssignments::route('/'),
            'view' => ViewAssignment::route('/{record}'),
        ];
    }
}
