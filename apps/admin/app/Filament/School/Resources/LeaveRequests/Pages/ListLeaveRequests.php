<?php

namespace App\Filament\School\Resources\LeaveRequests\Pages;

use App\Filament\School\Resources\LeaveRequests\LeaveRequestResource;
use Filament\Resources\Pages\ListRecords;

class ListLeaveRequests extends ListRecords
{
    protected static string $resource = LeaveRequestResource::class;
}
