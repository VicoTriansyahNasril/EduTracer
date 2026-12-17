<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;

it('generates uuid v7 primary keys in the database', function () {
    $id = DB::table('schools')->insertGetId(['name' => 'SMA 1', 'slug' => 'sma-1'], 'id');

    expect(DB::scalar('select uuid_extract_version(?::uuid)', [$id]))->toBe(7);
});

it('rejects unknown membership roles', function () {
    $school = School::factory()->create();
    $user = User::factory()->create();

    DB::table('school_memberships')->insert([
        'school_id' => $school->id,
        'user_id' => $user->id,
        'role' => 'janitor',
    ]);
})->throws(QueryException::class);

it('treats emails case-insensitively', function () {
    User::factory()->create(['email' => 'Guru@Example.com']);
    User::factory()->create(['email' => 'guru@example.com']);
})->throws(QueryException::class);

it('queues outbox jobs as pending by default', function () {
    $id = DB::table('outbox_jobs')->insertGetId(['kind' => 'push.notify', 'payload' => '{"a":1}'], 'id');

    $job = DB::table('outbox_jobs')->find($id);
    expect($job->status)->toBe('pending')->and($job->attempts)->toBe(0);
});
