<?php

namespace App\Providers;

use App\Models\AcademicYear;
use App\Models\ClassEnrollment;
use App\Models\ClassSubject;
use App\Models\Schedule;
use App\Models\School;
use App\Models\SchoolClass;
use App\Models\SchoolMembership;
use App\Models\Subject;
use App\Models\Term;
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

        foreach ([AcademicYear::class, Term::class, SchoolClass::class, ClassEnrollment::class,
            Subject::class, ClassSubject::class, Schedule::class] as $model) {
            $model::observe(AuditObserver::class);
        }
    }
}
