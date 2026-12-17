<?php

namespace App\Filament\School\Resources\Guardianships\Pages;

use App\Filament\School\Resources\GuardianInvites\GuardianInviteResource;
use App\Filament\School\Resources\Guardianships\GuardianshipResource;
use Filament\Resources\Pages\ListRecords;

class ListGuardianships extends ListRecords
{
    protected static string $resource = GuardianshipResource::class;

    protected function getHeaderActions(): array
    {
        return [GuardianInviteResource::issueAction()];
    }
}
