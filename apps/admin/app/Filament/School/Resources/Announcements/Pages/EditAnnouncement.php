<?php

namespace App\Filament\School\Resources\Announcements\Pages;

use App\Filament\School\Resources\Announcements\AnnouncementResource;
use Filament\Actions\DeleteAction;
use Filament\Resources\Pages\EditRecord;

class EditAnnouncement extends EditRecord
{
    protected static string $resource = AnnouncementResource::class;

    protected function getHeaderActions(): array
    {
        return [AnnouncementResource::publishAction(), DeleteAction::make()];
    }

    protected function mutateFormDataBeforeSave(array $data): array
    {
        if ($this->getRecord()->isPublished()) {
            unset($data['audience']);
        }

        return $data;
    }
}
