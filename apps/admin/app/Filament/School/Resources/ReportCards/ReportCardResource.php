<?php

namespace App\Filament\School\Resources\ReportCards;

use App\Enums\ReportCardStatus;
use App\Filament\School\Pages\AttendanceRecapPage;
use App\Filament\School\Resources\GradeItems\GradeItemResource;
use App\Filament\School\Resources\ReportCards\Pages\ListReportCards;
use App\Filament\School\Resources\ReportCards\Pages\ViewReportCard;
use App\Models\ReportCard;
use App\ReportCards\ReportCardService;
use App\Storage\S3Presigner;
use BackedEnum;
use Filament\Actions\Action;
use Filament\Actions\BulkAction;
use Filament\Actions\ViewAction;
use Filament\Forms\Components\Textarea;
use Filament\Infolists\Components\RepeatableEntry;
use Filament\Infolists\Components\TextEntry;
use Filament\Notifications\Notification;
use Filament\Resources\Resource;
use Filament\Schemas\Components\Section;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Columns\IconColumn;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Collection;
use Illuminate\Database\Eloquent\Model;
use UnitEnum;

/**
 * Rapot: drafts per class and term, homeroom note, publishing and PDF
 * download. The worker fills the snapshot and renders the PDF.
 */
class ReportCardResource extends Resource
{
    protected static ?string $model = ReportCard::class;

    protected static ?string $slug = 'report-cards';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'reportCards';

    protected static ?string $modelLabel = 'rapot';

    protected static ?string $pluralModelLabel = 'rapot';

    protected static string|UnitEnum|null $navigationGroup = 'Nilai';

    protected static ?int $navigationSort = 2;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedDocumentCheck;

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
                TextColumn::make('student.name')->label('Siswa')->searchable()->sortable()->wrap(),
                TextColumn::make('schoolClass.name')->label('Kelas'),
                TextColumn::make('term.name')->label('Semester')->toggleable(),
                TextColumn::make('status')->label('Status')->badge(),
                TextColumn::make('data.average')->label('Rata-rata')->placeholder('—')->toggleable(),
                IconColumn::make('pdf_ready')->label('PDF')->boolean()
                    ->state(fn (ReportCard $record) => $record->hasPdf()),
                TextColumn::make('published_at')->label('Terbit')->dateTime('d M Y H:i')->placeholder('—')->toggleable(),
            ])
            ->defaultSort('created_at', 'desc')
            ->filters([
                SelectFilter::make('class_id')->label('Kelas')->options(fn () => AttendanceRecapPage::classOptions()),
                SelectFilter::make('term_id')->label('Semester')->options(fn () => GradeItemResource::termOptions()),
                SelectFilter::make('status')->label('Status')->options(ReportCardStatus::class),
            ])
            ->recordActions([
                ViewAction::make(),
                self::downloadAction(),
                Action::make('note')
                    ->label('Catatan wali kelas')
                    ->icon('heroicon-o-pencil-square')
                    ->visible(fn (ReportCard $record) => $record->isDraft())
                    ->fillForm(fn (ReportCard $record) => ['homeroom_note' => $record->homeroom_note])
                    ->schema([Textarea::make('homeroom_note')->label('Catatan')->rows(5)->maxLength(2000)])
                    ->action(function (ReportCard $record, array $data) {
                        if (! $record->isDraft()) {
                            return;
                        }
                        $record->update(['homeroom_note' => $data['homeroom_note'] ?: null]);
                        app(ReportCardService::class)->rerender($record);
                    }),
                Action::make('publish')
                    ->label('Terbitkan')
                    ->icon('heroicon-o-paper-airplane')
                    ->color('success')
                    ->requiresConfirmation()
                    ->modalDescription('Nilai dibekukan dan siswa diberi tahu setelah PDF selesai dibuat.')
                    ->visible(fn (ReportCard $record) => $record->isDraft())
                    ->action(fn (ReportCard $record) => app(ReportCardService::class)->publish($record, auth()->user())),
                Action::make('revert')
                    ->label('Kembalikan ke draf')
                    ->icon('heroicon-o-arrow-uturn-left')
                    ->color('warning')
                    ->requiresConfirmation()
                    ->visible(fn (ReportCard $record) => ! $record->isDraft())
                    ->action(fn (ReportCard $record) => app(ReportCardService::class)->revertToDraft($record)),
                Action::make('rerender')
                    ->label('Buat ulang PDF')
                    ->icon('heroicon-o-arrow-path')
                    ->action(function (ReportCard $record) {
                        app(ReportCardService::class)->rerender($record);
                        Notification::make()->title('PDF dijadwalkan ulang')->success()->send();
                    }),
            ])
            ->toolbarActions([
                BulkAction::make('publishSelected')
                    ->label('Terbitkan')
                    ->icon('heroicon-o-paper-airplane')
                    ->requiresConfirmation()
                    ->action(function (Collection $records) {
                        $service = app(ReportCardService::class);
                        $count = 0;
                        foreach ($records as $record) {
                            if ($record->isDraft()) {
                                $service->publish($record, auth()->user());
                                $count++;
                            }
                        }
                        Notification::make()->title("{$count} rapot diterbitkan")->success()->send();
                    }),
            ]);
    }

    public static function downloadAction(): Action
    {
        return Action::make('download')
            ->label('Unduh PDF')
            ->icon('heroicon-o-arrow-down-tray')
            ->visible(fn (ReportCard $record) => $record->hasPdf() && S3Presigner::fromConfig() !== null)
            ->url(fn (ReportCard $record) => S3Presigner::fromConfig()?->presignGet(
                $record->getRawOriginal('pdf_key'),
                $record->pdfFilename(),
                (int) config('objectstore.url_ttl'),
            ), shouldOpenInNewTab: true);
    }

    public static function infolist(Schema $schema): Schema
    {
        return $schema->columns(['default' => 1, 'md' => 3])->components([
            TextEntry::make('student.name')->label('Siswa'),
            TextEntry::make('schoolClass.name')->label('Kelas'),
            TextEntry::make('term.name')->label('Semester'),
            TextEntry::make('status')->label('Status')->badge(),
            TextEntry::make('published_at')->label('Terbit')->dateTime('d M Y H:i')->placeholder('—'),
            TextEntry::make('rendered_at')->label('PDF dibuat')->dateTime('d M Y H:i')->placeholder('Belum'),
            TextEntry::make('render_error')->label('Galat pembuatan PDF')->placeholder('—')->columnSpanFull()
                ->visible(fn (ReportCard $record) => filled($record->render_error)),
            TextEntry::make('homeroom_note')->label('Catatan wali kelas')->placeholder('—')->columnSpanFull(),
            Section::make('Ringkasan')
                ->columnSpanFull()
                ->columns(['default' => 2, 'md' => 6])
                ->visible(fn (ReportCard $record) => $record->data !== null)
                ->schema([
                    TextEntry::make('data.average')->label('Rata-rata')->placeholder('—'),
                    TextEntry::make('data.attendance.present')->label('Hadir'),
                    TextEntry::make('data.attendance.late')->label('Terlambat'),
                    TextEntry::make('data.attendance.sick')->label('Sakit'),
                    TextEntry::make('data.attendance.excused')->label('Izin'),
                    TextEntry::make('data.attendance.absent')->label('Alpa'),
                    RepeatableEntry::make('data.subjects')->label('Nilai per mapel')
                        ->columnSpanFull()
                        ->columns(['default' => 2, 'sm' => 4])
                        ->schema([
                            TextEntry::make('name')->label('Mapel'),
                            TextEntry::make('teacher')->label('Guru')->placeholder('—'),
                            TextEntry::make('average')->label('Nilai')->placeholder('—'),
                            TextEntry::make('items')->label('Item'),
                        ]),
                ]),
        ]);
    }

    public static function getEloquentQuery(): Builder
    {
        return parent::getEloquentQuery()->with(['student', 'schoolClass', 'term']);
    }

    public static function getPages(): array
    {
        return [
            'index' => ListReportCards::route('/'),
            'view' => ViewReportCard::route('/{record}'),
        ];
    }
}
