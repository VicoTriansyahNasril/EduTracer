<?php

namespace App\Filament\School\Resources\Members\Pages;

use App\Filament\School\Imports\MemberImporter;
use App\Filament\School\Resources\Members\MemberResource;
use Filament\Actions\CreateAction;
use Filament\Actions\ImportAction;
use Filament\Facades\Filament;
use Filament\Resources\Pages\ListRecords;

class ListMembers extends ListRecords
{
    protected static string $resource = MemberResource::class;

    protected function getHeaderActions(): array
    {
        return [
            ImportAction::make()
                ->label('Impor CSV')
                ->importer(MemberImporter::class)
                ->options(fn () => ['school_id' => Filament::getTenant()->getKey()])
                ->modalDescription('Unggah berkas CSV (dari Excel: Simpan sebagai CSV). Unduh contoh untuk melihat format kolom.'),
            CreateAction::make()->label('Tambah anggota'),
        ];
    }
}
