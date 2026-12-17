<?php

namespace App\Filament\School\Imports;

use App\Actions\UpsertMember;
use App\Enums\SchoolRole;
use App\Models\School;
use App\Models\SchoolMembership;
use Filament\Actions\Imports\Exceptions\RowImportFailedException;
use Filament\Actions\Imports\ImportColumn;
use Filament\Actions\Imports\Importer;
use Filament\Actions\Imports\Models\Import;
use Illuminate\Support\Number;
use Illuminate\Support\Str;
use Illuminate\Validation\ValidationException;

/**
 * CSV import of school members. Each row goes through UpsertMember, so the
 * same rules apply as in the form: new emails need a password; existing
 * accounts are attached without being modified.
 *
 * Options: ['school_id' => uuid] (set by the import action from the tenant).
 */
class MemberImporter extends Importer
{
    protected static ?string $model = SchoolMembership::class;

    /** Accepted spellings (lowercased, spaces/dashes → underscores). */
    private const ROLE_ALIASES = [
        'school_admin' => SchoolRole::SchoolAdmin,
        'admin_sekolah' => SchoolRole::SchoolAdmin,
        'admin' => SchoolRole::SchoolAdmin,
        'teacher' => SchoolRole::Teacher,
        'guru' => SchoolRole::Teacher,
        'student' => SchoolRole::Student,
        'siswa' => SchoolRole::Student,
        'parent' => SchoolRole::Parent,
        'orang_tua' => SchoolRole::Parent,
        'orangtua' => SchoolRole::Parent,
        'wali' => SchoolRole::Parent,
    ];

    public static function getColumns(): array
    {
        return [
            ImportColumn::make('name')->label('Nama')->example('Rina Wulandari'),
            ImportColumn::make('email')->label('Email')->requiredMapping()->example('rina@sekolah.sch.id'),
            ImportColumn::make('phone')->label('Telepon')->example('081234567890'),
            ImportColumn::make('role')->label('Peran')->requiredMapping()
                ->example('guru')
                ->helperText('guru, siswa, orang_tua atau admin_sekolah'),
            ImportColumn::make('password')->label('Kata sandi awal')
                ->example('minimal-8-karakter')
                ->helperText('Wajib untuk email yang belum terdaftar'),
        ];
    }

    public function resolveRecord(): ?SchoolMembership
    {
        $school = School::findOrFail($this->options['school_id'] ?? null);
        $role = self::parseRole((string) ($this->data['role'] ?? ''));

        try {
            return app(UpsertMember::class)->handle($school, [
                'name' => $this->data['name'] ?? null,
                'email' => $this->data['email'] ?? null,
                'phone' => $this->data['phone'] ?? null,
                'password' => $this->data['password'] ?? null,
            ], $role);
        } catch (ValidationException $e) {
            throw new RowImportFailedException(collect($e->errors())->flatten()->implode(' '));
        }
    }

    /** UpsertMember already validated and saved the membership. */
    public function fillRecord(): void {}

    public function saveRecord(): void {}

    public static function parseRole(string $value): SchoolRole
    {
        $key = Str::of($value)->trim()->lower()->replaceMatches('/[\s\-]+/', '_')->toString();

        return self::ROLE_ALIASES[$key]
            ?? throw new RowImportFailedException("Peran \"{$value}\" tidak dikenal. Gunakan guru, siswa, orang_tua atau admin_sekolah.");
    }

    public static function getCompletedNotificationBody(Import $import): string
    {
        $body = 'Impor anggota selesai: '.Number::format($import->successful_rows).' baris berhasil.';

        if ($failed = $import->getFailedRowsCount()) {
            $body .= ' '.Number::format($failed).' baris gagal; unduh berkasnya untuk melihat alasannya.';
        }

        return $body;
    }
}
