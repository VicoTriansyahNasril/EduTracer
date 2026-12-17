<?php

namespace App\Actions;

use App\Enums\SchoolRole;
use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Validator;

/**
 * Adds a person to a school with a role. Used by the admin panels and the CSV importer.
 *
 * - New email: creates the user (password required, min 8).
 * - Existing email: never changes the existing account (name, email, password)
 *   so one school cannot take over an account used in another school.
 * - Existing membership with the same role: reactivated if suspended.
 */
class UpsertMember
{
    /**
     * @param  array{name?: string, email?: string, phone?: ?string, password?: ?string}  $data
     */
    public function handle(School $school, array $data, SchoolRole $role): SchoolMembership
    {
        $data['email'] = strtolower(trim((string) ($data['email'] ?? '')));
        $existing = User::whereRaw('lower(email) = ?', [$data['email']])->first();

        Validator::make($data, [
            'email' => ['required', 'email:rfc', 'max:255'],
            'name' => [$existing ? 'nullable' : 'required', 'string', 'max:255'],
            'phone' => ['nullable', 'string', 'max:32'],
            'password' => [$existing ? 'nullable' : 'required', 'string', 'min:8', 'max:255'],
        ])->validate();

        return DB::transaction(function () use ($school, $data, $role, $existing) {
            $user = $existing ?? User::create([
                'name' => trim($data['name']),
                'email' => $data['email'],
                'phone' => filled($data['phone'] ?? null) ? trim($data['phone']) : null,
                'password' => $data['password'],
            ]);

            $membership = SchoolMembership::firstOrNew([
                'school_id' => $school->id,
                'user_id' => $user->id,
                'role' => $role->value,
            ]);
            $membership->status = 'active';
            $membership->save();

            return $membership;
        });
    }
}
