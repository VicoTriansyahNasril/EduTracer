<?php

namespace App\Filament\School\Resources\AttendanceSessions\Pages;

use App\Filament\School\Resources\AttendanceSessions\AttendanceSessionResource;
use Filament\Resources\Pages\ListRecords;

class ListAttendanceSessions extends ListRecords
{
    protected static string $resource = AttendanceSessionResource::class;
}
