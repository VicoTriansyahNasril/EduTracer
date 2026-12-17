<?php

namespace App\Filament\School\Resources\GuardianInvites;

use App\Enums\GuardianRelationship;
use App\Enums\SchoolRole;
use App\Filament\School\Resources\GuardianInvites\Pages\ListGuardianInvites;
use App\Filament\School\Support\TenantOptions;
use App\Guardians\InviteCodes;
use App\Models\GuardianInvite;
use BackedEnum;
use Filament\Actions\Action;
use Filament\Forms\Components\Select;
use Filament\Notifications\Notification;
use Filament\Resources\Resource;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Validation\ValidationException;
use InvalidArgumentException;
use UnitEnum;

/**
 * Kode undangan orang tua: issue a single-use code for a student (shown
 * once), list issued codes and cancel unused ones.
 */
class GuardianInviteResource extends Resource
{
    protected static ?string $model = GuardianInvite::class;

    protected static ?string $slug = 'guardian-invites';

    protected static ?string $tenantOwnershipRelationshipName = 'school';

    protected static ?string $tenantRelationshipName = 'guardianInvites';

    protected static ?string $modelLabel = 'kode undangan';

    protected static ?string $pluralModelLabel = 'kode undangan';

    protected static string|UnitEnum|null $navigationGroup = 'Orang tua';

    protected static ?int $navigationSort = 1;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedKey;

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
                TextColumn::make('relationship')->label('Untuk')->badge(),
                TextColumn::make('state')->label('Status')->badge()
                    ->state(fn (GuardianInvite $record) => $record->stateLabel()),
                TextColumn::make('expires_at')->label('Berlaku sampai')->dateTime('d M Y H:i')->toggleable(),
                TextColumn::make('usedBy.name')->label('Dipakai oleh')->placeholder('—')->toggleable(),
            ])
            ->defaultSort('created_at', 'desc')
            ->recordActions([
                Action::make('revoke')
                    ->label('Batalkan')
                    ->icon('heroicon-o-x-circle')
                    ->color('danger')
                    ->requiresConfirmation()
                    ->visible(fn (GuardianInvite $record) => $record->isOpen())
                    ->action(fn (GuardianInvite $record) => app(InviteCodes::class)->revokeInvite($record)),
            ]);
    }

    /** Header action: issue a code and show it once. */
    public static function issueAction(): Action
    {
        return Action::make('issue')
            ->label('Terbitkan kode undangan')
            ->icon('heroicon-o-key')
            ->modalDescription('Kode berlaku '.InviteCodes::VALID_DAYS.' hari dan hanya bisa dipakai satu orang tua. Kode hanya ditampilkan sekali.')
            ->schema([
                Select::make('student_id')->label('Siswa')->required()->searchable()
                    ->options(fn () => TenantOptions::members(SchoolRole::Student)),
                Select::make('relationship')->label('Untuk')->required()
                    ->options(GuardianRelationship::class)->default(GuardianRelationship::Mother->value),
            ])
            ->action(function (array $data) {
                try {
                    [$invite, $code] = app(InviteCodes::class)->issue(
                        TenantOptions::school(),
                        (string) $data['student_id'],
                        $data['relationship'] instanceof GuardianRelationship
                            ? $data['relationship']
                            : GuardianRelationship::from($data['relationship']),
                        auth()->user(),
                    );
                } catch (InvalidArgumentException $e) {
                    throw ValidationException::withMessages(['mountedActions.0.data.student_id' => $e->getMessage()]);
                }
                Notification::make()
                    ->title("Kode undangan: {$code}")
                    ->body("Untuk {$invite->student->name}. Berlaku sampai {$invite->expires_at->format('d M Y H:i')}. Berikan kode ini ke orang tua; kode tidak ditampilkan lagi.")
                    ->success()
                    ->persistent()
                    ->send();
            });
    }

    public static function getPages(): array
    {
        return [
            'index' => ListGuardianInvites::route('/'),
        ];
    }
}
