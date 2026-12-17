<?php

namespace App\Filament\School\Resources\Announcements;

use App\Announcements\AnnouncementPublisher;
use App\Enums\AnnouncementAudience;
use App\Filament\School\Resources\Announcements\Pages\CreateAnnouncement;
use App\Filament\School\Resources\Announcements\Pages\EditAnnouncement;
use App\Filament\School\Resources\Announcements\Pages\ListAnnouncements;
use App\Models\Announcement;
use BackedEnum;
use Filament\Actions\Action;
use Filament\Actions\EditAction;
use Filament\Forms\Components\Select;
use Filament\Forms\Components\Textarea;
use Filament\Forms\Components\TextInput;
use Filament\Notifications\Notification;
use Filament\Resources\Resource;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Model;

/**
 * Pengumuman: drafts are edited freely; publishing notifies the audience
 * once and locks the audience.
 */
class AnnouncementResource extends Resource
{
    protected static ?string $model = Announcement::class;

    protected static ?string $slug = 'announcements';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'announcements';

    protected static ?string $modelLabel = 'pengumuman';

    protected static ?string $pluralModelLabel = 'pengumuman';

    protected static ?int $navigationSort = 90;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedMegaphone;

    public static function canDelete(Model $record): bool
    {
        return ! $record->isPublished();
    }

    public static function form(Schema $schema): Schema
    {
        return $schema->components([
            Select::make('audience')->label('Penerima')->required()
                ->options(AnnouncementAudience::class)->default(AnnouncementAudience::All->value)
                ->disabled(fn (?Announcement $record) => $record?->isPublished() ?? false),
            TextInput::make('title')->label('Judul')->required()->maxLength(200),
            Textarea::make('body')->label('Isi')->required()->rows(8)->maxLength(5000)->columnSpanFull(),
        ]);
    }

    public static function table(Table $table): Table
    {
        return $table
            ->columns([
                TextColumn::make('title')->label('Judul')->searchable()->wrap(),
                TextColumn::make('audience')->label('Penerima')->badge(),
                TextColumn::make('published_at')->label('Terbit')->dateTime('d M Y H:i')->placeholder('Draf'),
            ])
            ->defaultSort('created_at', 'desc')
            ->recordActions([
                EditAction::make(),
                self::publishAction(),
            ]);
    }

    public static function publishAction(): Action
    {
        return Action::make('publish')
            ->label('Terbitkan')
            ->icon('heroicon-o-paper-airplane')
            ->color('success')
            ->requiresConfirmation()
            ->modalDescription('Penerima mendapat notifikasi. Penerima tidak bisa diubah setelah terbit.')
            ->visible(fn (Announcement $record) => ! $record->isPublished())
            ->action(function (Announcement $record) {
                $count = app(AnnouncementPublisher::class)->publish($record);
                Notification::make()->title("Pengumuman terbit ke {$count} orang")->success()->send();
            });
    }

    public static function getPages(): array
    {
        return [
            'index' => ListAnnouncements::route('/'),
            'create' => CreateAnnouncement::route('/create'),
            'edit' => EditAnnouncement::route('/{record}/edit'),
        ];
    }
}
