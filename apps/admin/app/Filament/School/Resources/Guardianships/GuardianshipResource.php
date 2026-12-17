<?php

namespace App\Filament\School\Resources\Guardianships;

use App\Enums\GuardianshipStatus;
use App\Filament\School\Resources\Guardianships\Pages\ListGuardianships;
use App\Guardians\InviteCodes;
use App\Models\Guardianship;
use BackedEnum;
use Filament\Actions\Action;
use Filament\Resources\Resource;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Model;
use UnitEnum;

/** Orang tua tertaut: parent ↔ student links, revocable by the admin. */
class GuardianshipResource extends Resource
{
    protected static ?string $model = Guardianship::class;

    protected static ?string $slug = 'guardianships';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'guardianships';

    protected static ?string $modelLabel = 'orang tua tertaut';

    protected static ?string $pluralModelLabel = 'orang tua tertaut';

    protected static string|UnitEnum|null $navigationGroup = 'Orang tua';

    protected static ?int $navigationSort = 2;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedUserGroup;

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
                TextColumn::make('parent.name')->label('Orang tua')->searchable()->wrap(),
                TextColumn::make('student.name')->label('Siswa')->searchable()->wrap(),
                TextColumn::make('relationship')->label('Hubungan')->badge(),
                TextColumn::make('status')->label('Status')->badge(),
                TextColumn::make('created_at')->label('Ditautkan')->dateTime('d M Y')->toggleable(),
            ])
            ->defaultSort('created_at', 'desc')
            ->filters([
                SelectFilter::make('status')->label('Status')->options(GuardianshipStatus::class),
            ])
            ->recordActions([
                Action::make('revoke')
                    ->label('Cabut')
                    ->icon('heroicon-o-no-symbol')
                    ->color('danger')
                    ->requiresConfirmation()
                    ->modalDescription('Orang tua tidak lagi bisa melihat data siswa ini. Tautkan ulang dengan kode undangan baru.')
                    ->visible(fn (Guardianship $record) => $record->status === GuardianshipStatus::Active)
                    ->action(fn (Guardianship $record) => app(InviteCodes::class)->revokeGuardianship($record)),
            ]);
    }

    public static function getPages(): array
    {
        return [
            'index' => ListGuardianships::route('/'),
        ];
    }
}
