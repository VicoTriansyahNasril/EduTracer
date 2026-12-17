<?php

namespace Database\Seeders;

use App\Models\User;
use Illuminate\Database\Seeder;

class DatabaseSeeder extends Seeder
{
    /**
     * Creates the platform admin from ADMIN_EMAIL / ADMIN_PASSWORD (never hardcoded).
     */
    public function run(): void
    {
        $email = env('ADMIN_EMAIL');
        $password = env('ADMIN_PASSWORD');

        if (! $email || ! $password) {
            $this->command?->warn('ADMIN_EMAIL / ADMIN_PASSWORD not set; skipping platform admin.');

            return;
        }

        $user = User::firstOrNew(['email' => strtolower($email)]);
        $user->forceFill([
            'name' => $user->name ?? 'Platform Admin',
            'password' => $password,
            'is_platform_admin' => true,
            'email_verified_at' => now(),
        ])->save();
    }
}
