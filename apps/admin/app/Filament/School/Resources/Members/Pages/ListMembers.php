<?php

namespace App\Filament\School\Resources\Members\Pages;

use App\Filament\School\Resources\Members\MemberResource;
use Filament\Actions\CreateAction;
use Filament\Resources\Pages\ListRecords;

class ListMembers extends ListRecords
{
    protected static string $resource = MemberResource::class;

    protected function getHeaderActions(): array
    {
        return [
            CreateAction::make()->label('Tambah anggota'),
        ];
    }
}
