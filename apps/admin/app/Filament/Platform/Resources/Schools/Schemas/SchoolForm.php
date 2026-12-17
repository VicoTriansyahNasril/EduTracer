<?php

namespace App\Filament\Platform\Resources\Schools\Schemas;

use DateTimeZone;
use Filament\Forms\Components\Select;
use Filament\Forms\Components\Textarea;
use Filament\Forms\Components\TextInput;
use Filament\Forms\Components\Toggle;
use Filament\Schemas\Components\Utilities\Set;
use Filament\Schemas\Schema;
use Illuminate\Support\Str;

class SchoolForm
{
    public static function configure(Schema $schema): Schema
    {
        $timezones = collect(DateTimeZone::listIdentifiers(DateTimeZone::ASIA))
            ->mapWithKeys(fn (string $tz) => [$tz => $tz])
            ->all();

        return $schema
            ->components([
                TextInput::make('name')
                    ->label('Nama sekolah')
                    ->required()
                    ->maxLength(255)
                    ->live(onBlur: true)
                    ->afterStateUpdated(function (?string $state, ?string $old, Set $set, $get) {
                        if (blank($get('slug')) || $get('slug') === Str::slug((string) $old)) {
                            $set('slug', Str::slug((string) $state));
                        }
                    }),
                TextInput::make('slug')
                    ->label('Slug (alamat panel)')
                    ->helperText('Dipakai di URL panel admin sekolah, misalnya /admin/sman-1-bandung.')
                    ->required()
                    ->maxLength(100)
                    ->alphaDash()
                    ->unique(ignoreRecord: true),
                Select::make('timezone')
                    ->label('Zona waktu')
                    ->options($timezones)
                    ->default('Asia/Jakarta')
                    ->searchable()
                    ->required(),
                Textarea::make('address')
                    ->label('Alamat')
                    ->rows(3)
                    ->columnSpanFull(),
                Toggle::make('is_active')
                    ->label('Aktif')
                    ->helperText('Sekolah nonaktif tidak bisa dipakai login di aplikasi.')
                    ->default(true),
            ]);
    }
}
