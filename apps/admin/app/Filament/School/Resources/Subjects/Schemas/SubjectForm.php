<?php

namespace App\Filament\School\Resources\Subjects\Schemas;

use App\Filament\School\Support\TenantOptions;
use App\Models\Subject;
use Filament\Forms\Components\TextInput;
use Filament\Schemas\Schema;
use Illuminate\Support\Str;

class SubjectForm
{
    public static function configure(Schema $schema): Schema
    {
        return $schema->components([
            // Codes are stored uppercased, so uniqueness is checked on the
            // normalized value ("mtk" collides with "MTK").
            TextInput::make('code')->label('Kode')->placeholder('MTK')->required()->maxLength(16)
                ->dehydrateStateUsing(fn (?string $state) => self::normalizeCode($state))
                ->rule(TenantOptions::check(fn (mixed $value, ?Subject $record) => Subject::query()
                    ->where('school_id', TenantOptions::school()->getKey())
                    ->where('code', self::normalizeCode((string) $value))
                    ->when($record, fn ($q) => $q->whereKeyNot($record->getKey()))
                    ->exists() ? 'Kode mapel sudah dipakai di sekolah ini.' : null)),
            TextInput::make('name')->label('Nama')->placeholder('Matematika')->required()->maxLength(128),
        ]);
    }

    public static function normalizeCode(?string $code): string
    {
        return Str::upper(trim((string) $code));
    }
}
