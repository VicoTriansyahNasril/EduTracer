<?php

namespace App\Filament\School\Resources\AcademicYears\Pages;

use App\Filament\School\Resources\AcademicYears\AcademicYearResource;
use Filament\Resources\Pages\CreateRecord;

/** New years start inactive; use "Jadikan aktif" to switch. */
class CreateAcademicYear extends CreateRecord
{
    protected static string $resource = AcademicYearResource::class;
}
