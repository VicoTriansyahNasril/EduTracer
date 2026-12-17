<?php

namespace App\Filament\School\Resources\Members\Pages;

use App\Actions\UpsertMember;
use App\Enums\SchoolRole;
use App\Filament\School\Resources\Members\MemberResource;
use App\Filament\School\Resources\Members\Schemas\MemberForm;
use Filament\Facades\Filament;
use Filament\Resources\Pages\CreateRecord;
use Filament\Schemas\Schema;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Validation\ValidationException;

class CreateMember extends CreateRecord
{
    protected static string $resource = MemberResource::class;

    public function form(Schema $schema): Schema
    {
        return MemberForm::create($schema);
    }

    protected function handleRecordCreation(array $data): Model
    {
        try {
            return app(UpsertMember::class)->handle(
                Filament::getTenant(),
                $data,
                $data['role'] instanceof SchoolRole ? $data['role'] : SchoolRole::from($data['role']),
            );
        } catch (ValidationException $e) {
            // Show the action's errors on the matching form fields.
            throw ValidationException::withMessages(
                collect($e->errors())->mapWithKeys(fn ($messages, $key) => ["data.{$key}" => $messages])->all(),
            );
        }
    }
}
