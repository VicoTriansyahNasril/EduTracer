<?php

namespace App\Filament\School\Resources\Members\Pages;

use App\Filament\School\Resources\Members\MemberResource;
use Filament\Resources\Pages\EditRecord;

/** Only the membership status is editable; memberships are never deleted (audit trail). */
class EditMember extends EditRecord
{
    protected static string $resource = MemberResource::class;
}
