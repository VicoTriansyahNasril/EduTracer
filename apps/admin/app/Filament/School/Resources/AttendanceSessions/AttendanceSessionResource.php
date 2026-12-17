<?php

namespace App\Filament\School\Resources\AttendanceSessions;

use App\Filament\School\Resources\AttendanceSessions\Pages\ListAttendanceSessions;
use App\Filament\School\Resources\AttendanceSessions\Pages\ViewAttendanceSession;
use App\Filament\School\Resources\AttendanceSessions\RelationManagers\RecordsRelationManager;
use App\Filament\School\Resources\AttendanceSessions\Tables\AttendanceSessionsTable;
use App\Models\AttendanceSession;
use BackedEnum;
use Filament\Infolists\Components\TextEntry;
use Filament\Resources\Resource;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Model;
use UnitEnum;

/**
 * Attendance sessions of the tenant school, read only: sessions are opened,
 * filled and closed by teachers in the mobile app.
 */
class AttendanceSessionResource extends Resource
{
    protected static ?string $model = AttendanceSession::class;

    protected static ?string $slug = 'attendance-sessions';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'attendanceSessions';

    protected static ?string $modelLabel = 'sesi presensi';

    protected static ?string $pluralModelLabel = 'sesi presensi';

    protected static string|UnitEnum|null $navigationGroup = 'Presensi';

    protected static ?int $navigationSort = 1;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedClipboardDocumentCheck;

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
        return AttendanceSessionsTable::configure($table);
    }

    public static function infolist(Schema $schema): Schema
    {
        return $schema->columns(3)->components([
            TextEntry::make('session_date')->label('Tanggal')->date('l, d M Y'),
            TextEntry::make('classSubject.schoolClass.name')->label('Kelas'),
            TextEntry::make('classSubject.subject.name')->label('Mapel'),
            TextEntry::make('openedBy.name')->label('Dibuka oleh')->placeholder('—'),
            TextEntry::make('method')->label('Cara')->badge(),
            TextEntry::make('status')->label('Status')->badge(),
            TextEntry::make('opened_at')->label('Dibuka')->dateTime('d M Y H:i'),
            TextEntry::make('late_after')->label('Terlambat setelah')->dateTime('H:i'),
            TextEntry::make('closed_at')->label('Ditutup')->dateTime('d M Y H:i')->placeholder('—'),
        ]);
    }

    public static function getEloquentQuery(): Builder
    {
        return parent::getEloquentQuery()->with(['classSubject.schoolClass', 'classSubject.subject', 'classSubject.teacher', 'openedBy']);
    }

    public static function getRelations(): array
    {
        return [RecordsRelationManager::class];
    }

    public static function getPages(): array
    {
        return [
            'index' => ListAttendanceSessions::route('/'),
            'view' => ViewAttendanceSession::route('/{record}'),
        ];
    }
}
