<?php

use App\Models\User;

it('redirects the root to the school admin panel', function () {
    $this->get('/')->assertRedirect('/admin');
});

it('hashes passwords with argon2id so the Rust API can verify them', function () {
    $user = User::factory()->create(['password' => 'secret-password']);

    expect($user->getAuthPassword())->toStartWith('$argon2id$');
});
