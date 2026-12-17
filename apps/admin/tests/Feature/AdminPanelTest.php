<?php

use App\Models\User;

it('redirects the root to the admin panel', function () {
    $this->get('/')->assertRedirect('/admin');
});

it('shows the admin login page', function () {
    $this->get('/admin/login')->assertOk();
});

it('lets a platform admin open the dashboard', function () {
    $admin = User::factory()->platformAdmin()->create();

    $this->actingAs($admin)->get('/admin')->assertOk();
});

it('forbids non platform admins from the panel', function () {
    $user = User::factory()->create();

    $this->actingAs($user)->get('/admin')->assertForbidden();
});

it('hashes passwords with argon2id so the Rust API can verify them', function () {
    $user = User::factory()->create(['password' => 'secret-password']);

    expect($user->getAuthPassword())->toStartWith('$argon2id$');
});
