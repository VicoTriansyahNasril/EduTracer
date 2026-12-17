<?php

namespace App\Filament\School\Resources\AcademicYears\Pages;

use App\Filament\School\Resources\AcademicYears\AcademicYearResource;
use Filament\Resources\Pages\EditRecord;

/** Years are not deleted from the panel: classes reference them (RESTRICT). */
class EditAcademicYear extends EditRecord
{
    protected static string $resource = AcademicYearResource::class;
}
