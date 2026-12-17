<?php

namespace App\Filament\School\Resources\Members\Schemas;

use App\Enums\SchoolRole;
use Filament\Forms\Components\Select;
use Filament\Forms\Components\TextInput;
use Filament\Schemas\Components\Text;
use Filament\Schemas\Schema;

class MemberForm
{
    public const STATUSES = [
        'active' => 'Aktif',
        'invited' => 'Diundang',
        'suspended' => 'Nonaktif',
    ];

    /** Edit: the account itself belongs to the user; only the membership is editable. */
    public static function configure(Schema $schema): Schema
    {
        return $schema->components([
            TextInput::make('user.name')->label('Nama')->disabled()->dehydrated(false)
                ->formatStateUsing(fn ($record) => $record?->user?->name),
            TextInput::make('user.email')->label('Email')->disabled()->dehydrated(false)
                ->formatStateUsing(fn ($record) => $record?->user?->email),
            Select::make('role')->label('Peran')->options(SchoolRole::class)->disabled()->dehydrated(false),
            Select::make('status')->label('Status')->options(self::STATUSES)->required(),
        ]);
    }

    /** Create: a new account, or an existing email attached to this school. */
    public static function create(Schema $schema): Schema
    {
        return $schema->components([
            Text::make('Jika email sudah terdaftar, akun tersebut ditambahkan ke sekolah ini tanpa mengubah nama atau kata sandinya.'),
            TextInput::make('name')->label('Nama')->maxLength(255),
            TextInput::make('email')->label('Email')->email()->required()->maxLength(255),
            TextInput::make('phone')->label('Telepon')->tel()->maxLength(32),
            TextInput::make('password')->label('Kata sandi awal')->password()->revealable()
                ->minLength(8)->maxLength(255)
                ->helperText('Wajib untuk email baru. Minimal 8 karakter.'),
            Select::make('role')->label('Peran')->options(SchoolRole::class)->required(),
        ]);
    }
}
