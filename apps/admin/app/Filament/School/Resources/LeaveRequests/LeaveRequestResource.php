<?php

namespace App\Filament\School\Resources\LeaveRequests;

use App\Enums\LeaveKind;
use App\Enums\LeaveStatus;
use App\Filament\School\Resources\LeaveRequests\Pages\ListLeaveRequests;
use App\Filament\School\Resources\LeaveRequests\Pages\ViewLeaveRequest;
use App\Models\Attachment;
use App\Models\LeaveRequest;
use BackedEnum;
use Filament\Actions\ViewAction;
use Filament\Infolists\Components\RepeatableEntry;
use Filament\Infolists\Components\TextEntry;
use Filament\Resources\Resource;
use Filament\Schemas\Components\Section;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Model;
use UnitEnum;

/**
 * Surat izin: read only. Parents and students submit them and homeroom
 * teachers review them in the mobile app.
 */
class LeaveRequestResource extends Resource
{
    protected static ?string $model = LeaveRequest::class;

    protected static ?string $slug = 'leave-requests';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'leaveRequests';

    protected static ?string $modelLabel = 'surat izin';

    protected static ?string $pluralModelLabel = 'surat izin';

    protected static string|UnitEnum|null $navigationGroup = 'Presensi';

    protected static ?int $navigationSort = 5;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedEnvelope;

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
        return $table
            ->columns([
                TextColumn::make('student.name')->label('Siswa')->searchable()->wrap(),
                TextColumn::make('kind')->label('Jenis')->badge(),
                TextColumn::make('starts_on')->label('Mulai')->date('d M Y'),
                TextColumn::make('ends_on')->label('Sampai')->date('d M Y')->toggleable(),
                TextColumn::make('status')->label('Status')->badge(),
                TextColumn::make('requester.name')->label('Diajukan oleh')->toggleable(),
            ])
            ->defaultSort('created_at', 'desc')
            ->filters([
                SelectFilter::make('status')->label('Status')->options(LeaveStatus::class),
                SelectFilter::make('kind')->label('Jenis')->options(LeaveKind::class),
            ])
            ->recordActions([ViewAction::make()]);
    }

    public static function infolist(Schema $schema): Schema
    {
        return $schema->components([
            Section::make('Surat izin')->columns(2)->schema([
                TextEntry::make('student.name')->label('Siswa'),
                TextEntry::make('requester.name')->label('Diajukan oleh')->placeholder('—'),
                TextEntry::make('kind')->label('Jenis')->badge(),
                TextEntry::make('status')->label('Status')->badge(),
                TextEntry::make('starts_on')->label('Mulai')->date('d M Y'),
                TextEntry::make('ends_on')->label('Sampai')->date('d M Y'),
                TextEntry::make('reason')->label('Alasan')->columnSpanFull(),
                TextEntry::make('reviewer.name')->label('Ditinjau oleh')->placeholder('—'),
                TextEntry::make('reviewed_at')->label('Ditinjau')->dateTime('d M Y H:i')->placeholder('—'),
                TextEntry::make('review_note')->label('Catatan peninjau')->placeholder('—')->columnSpanFull(),
            ]),
            Section::make('Lampiran')->schema([
                RepeatableEntry::make('attachments')->hiddenLabel()->placeholder('Tidak ada lampiran')->schema([
                    TextEntry::make('filename')->label('File'),
                    TextEntry::make('size')->label('Ukuran')
                        ->state(fn (Attachment $record) => $record->sizeLabel()),
                ])->columns(2),
            ]),
        ]);
    }

    public static function getPages(): array
    {
        return [
            'index' => ListLeaveRequests::route('/'),
            'view' => ViewLeaveRequest::route('/{record}'),
        ];
    }
}
