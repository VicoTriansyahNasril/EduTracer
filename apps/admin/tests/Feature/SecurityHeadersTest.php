<?php

use App\Models\User;

function expectSecurityHeaders($response): void
{
    $response->assertHeader('X-Content-Type-Options', 'nosniff');
    $response->assertHeader('X-Frame-Options', 'SAMEORIGIN');
    $response->assertHeader('Referrer-Policy', 'strict-origin-when-cross-origin');
    $response->assertHeader('Permissions-Policy', 'camera=(), microphone=(), geolocation=()');
}

it('sends security headers on the login pages', function () {
    foreach (['/admin/login', '/platform/login'] as $uri) {
        $response = $this->get($uri)->assertOk();
        expectSecurityHeaders($response);
        $response->assertHeaderMissing('Strict-Transport-Security');
    }
});

it('sends security headers on panel pages and redirects', function () {
    $admin = User::factory()->platformAdmin()->create();
    expectSecurityHeaders($this->actingAs($admin)->get('/platform/schools')->assertOk());
    expectSecurityHeaders($this->get('/')->assertRedirect('/admin'));
});

it('sends HSTS only over HTTPS', function () {
    $response = $this->get('https://localhost/admin/login')->assertOk();
    $response->assertHeader('Strict-Transport-Security', 'max-age=31536000; includeSubDomains');
});
