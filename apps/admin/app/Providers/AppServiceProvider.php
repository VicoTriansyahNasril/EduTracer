<?php

namespace App\Providers;

use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;
use App\Observers\AuditObserver;
use Illuminate\Support\ServiceProvider;

class AppServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        //
    }

    public function boot(): void
    {
        School::observe(AuditObserver::class);
        SchoolMembership::observe(AuditObserver::class);
        User::observe(AuditObserver::class);
    }
}
