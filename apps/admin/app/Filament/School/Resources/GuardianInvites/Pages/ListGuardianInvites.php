<?php

namespace App\Filament\School\Resources\GuardianInvites\Pages;

use App\Filament\School\Resources\GuardianInvites\GuardianInviteResource;
use Filament\Resources\Pages\ListRecords;

class ListGuardianInvites extends ListRecords
{
    protected static string $resource = GuardianInviteResource::class;

    protected function getHeaderActions(): array
    {
        return [GuardianInviteResource::issueAction()];
    }
}
