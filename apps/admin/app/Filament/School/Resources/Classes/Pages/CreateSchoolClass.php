<?php

namespace App\Filament\School\Resources\Classes\Pages;

use App\Filament\School\Resources\Classes\SchoolClassResource;
use Filament\Resources\Pages\CreateRecord;

class CreateSchoolClass extends CreateRecord
{
    protected static string $resource = SchoolClassResource::class;

    protected function getRedirectUrl(): string
    {
        // Straight to the class so students and subjects can be added.
        return $this->getResource()::getUrl('edit', ['record' => $this->getRecord()]);
    }
}
