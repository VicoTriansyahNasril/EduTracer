<?php

namespace App\Filament\Platform\Resources\Schools\Tables;

use App\Actions\UpsertMember;
use App\Enums\SchoolRole;
use App\Models\School;
use Filament\Actions\Action;
use Filament\Actions\EditAction;
use Filament\Forms\Components\TextInput;
use Filament\Notifications\Notification;
use Filament\Tables\Columns\IconColumn;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\TernaryFilter;
use Filament\Tables\Table;
use Illuminate\Validation\ValidationException;

class SchoolsTable
{
    public static function configure(Table $table): Table
    {
        return $table
            ->columns([
                TextColumn::make('name')->label('Nama')->searchable()->sortable(),
                TextColumn::make('slug')->searchable(),
                TextColumn::make('timezone')->label('Zona waktu'),
                TextColumn::make('memberships_count')->counts('memberships')->label('Anggota'),
                IconColumn::make('is_active')->label('Aktif')->boolean(),
                TextColumn::make('created_at')->label('Dibuat')->dateTime()->sortable()
                    ->toggleable(isToggledHiddenByDefault: true),
            ])
            ->defaultSort('name')
            ->filters([
                TernaryFilter::make('is_active')->label('Aktif'),
            ])
            ->recordActions([
                self::addSchoolAdminAction(),
                EditAction::make(),
            ]);
        // No delete: removing a school cascades to all of its data. Deactivate instead.
    }

    /** Creates (or attaches) a school administrator for the row's school. */
    public static function addSchoolAdminAction(): Action
    {
        return Action::make('addSchoolAdmin')
            ->label('Tambah admin sekolah')
            ->icon('heroicon-o-user-plus')
            ->modalDescription('Jika email sudah terdaftar, akun yang ada ditambahkan sebagai admin tanpa mengubah nama atau kata sandinya.')
            ->schema([
                TextInput::make('name')->label('Nama')->maxLength(255),
                TextInput::make('email')->label('Email')->email()->required()->maxLength(255),
                TextInput::make('phone')->label('Telepon')->tel()->maxLength(32),
                TextInput::make('password')->label('Kata sandi awal')->password()->revealable()
                    ->minLength(8)->maxLength(255)
                    ->helperText('Wajib untuk email baru. Minimal 8 karakter.'),
            ])
            ->action(function (School $record, array $data, UpsertMember $upsert, Action $action) {
                try {
                    $upsert->handle($record, $data, SchoolRole::SchoolAdmin);
                } catch (ValidationException $e) {
                    Notification::make()->title('Gagal menambahkan admin')
                        ->body(collect($e->errors())->flatten()->implode(' '))
                        ->danger()->send();
                    $action->halt();
                }

                Notification::make()->title('Admin sekolah ditambahkan')->success()->send();
            });
    }
}
