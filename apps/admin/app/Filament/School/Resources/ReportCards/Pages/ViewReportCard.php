<?php

namespace App\Filament\School\Resources\ReportCards\Pages;

use App\Filament\School\Resources\ReportCards\ReportCardResource;
use Filament\Resources\Pages\ViewRecord;

class ViewReportCard extends ViewRecord
{
    protected static string $resource = ReportCardResource::class;

    protected function getHeaderActions(): array
    {
        return [ReportCardResource::downloadAction()];
    }
}
