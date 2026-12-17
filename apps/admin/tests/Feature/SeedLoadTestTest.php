<?php

use App\Models\School;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Hash;

function loadCounts(string $schoolId): array
{
    $count = fn (string $table) => DB::table($table)->where('school_id', $schoolId)->count();

    return [
        'members' => $count('school_memberships'),
        'classes' => $count('classes'),
        'class_subjects' => $count('class_subjects'),
        'schedules' => $count('schedules'),
        'enrollments' => $count('class_enrollments'),
        'guardianships' => $count('guardianships'),
    ];
}

it('creates the load-test school and is idempotent per slug', function () {
    $args = ['--slug' => 'uji-pest', '--password' => 'kata-sandi-uji', '--classes' => 3, '--students' => 2];
    $this->artisan('edutracer:seed-load', $args)->assertSuccessful();

    $school = School::where('slug', 'uji-pest')->sole();
    $expected = [
        'members' => 3 + 6 + 6,
        'classes' => 3,
        'class_subjects' => 3,
        'schedules' => 3,
        'enrollments' => 6,
        'guardianships' => 6,
    ];
    expect(loadCounts($school->id))->toBe($expected);
    $day = now('Asia/Jakarta')->dayOfWeekIso;
    expect(DB::table('schedules')->where('school_id', $school->id)->where('day_of_week', $day)->count())->toBe(3);
    $parent = DB::table('users')->where('email', 'ortu6@uji-pest.test')->first();
    expect(Hash::check('kata-sandi-uji', $parent->password))->toBeTrue();
    expect(DB::table('guardianships')->where('parent_id', $parent->id)->where('status', 'active')->count())->toBe(1);

    $this->artisan('edutracer:seed-load', $args)->assertSuccessful();
    expect(School::where('slug', 'uji-pest')->count())->toBe(1);
    expect(loadCounts($school->id))->toBe($expected);
    expect(DB::table('users')->where('email', 'like', '%@uji-pest.test')->count())->toBe(15);
});

it('needs a password of at least 8 characters', function () {
    $this->artisan('edutracer:seed-load', ['--slug' => 'uji-pendek', '--password' => 'pendek'])->assertFailed();
    expect(School::where('slug', 'uji-pendek')->exists())->toBeFalse();
});

it('refuses to run in production', function () {
    app()->detectEnvironment(fn () => 'production');
    try {
        $this->artisan('edutracer:seed-load', ['--slug' => 'uji-prod', '--password' => 'kata-sandi-uji'])->assertFailed();
    } finally {
        app()->detectEnvironment(fn () => 'testing');
    }
    expect(School::where('slug', 'uji-prod')->exists())->toBeFalse();
});
