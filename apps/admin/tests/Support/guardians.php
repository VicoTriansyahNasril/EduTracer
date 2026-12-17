<?php

use App\Models\School;
use Illuminate\Support\Facades\DB;

/*
 * Raw-SQL seed helpers for guardian invites, guardianships, leave requests
 * and announcements (owner connection, RLS bypassed).
 */

function inviteRow(School $school, string $student, array $attrs = []): string
{
    return DB::table('guardian_invites')->insertGetId(array_merge([
        'school_id' => $school->id,
        'student_id' => $student,
        'relationship' => 'mother',
        'code_hash' => hash('sha256', str()->random(16)),
        'expires_at' => now()->addDays(7),
    ], $attrs), 'id');
}

function guardianshipRow(School $school, string $parent, string $student, array $attrs = []): string
{
    return DB::table('guardianships')->insertGetId(array_merge([
        'school_id' => $school->id,
        'parent_id' => $parent,
        'student_id' => $student,
        'relationship' => 'mother',
    ], $attrs), 'id');
}

function leaveRow(School $school, string $student, array $attrs = []): string
{
    return DB::table('leave_requests')->insertGetId(array_merge([
        'school_id' => $school->id,
        'student_id' => $student,
        'kind' => 'sick',
        'starts_on' => '2026-12-14',
        'ends_on' => '2026-12-15',
        'reason' => 'Demam',
    ], $attrs), 'id');
}

function announcementRow(School $school, array $attrs = []): string
{
    return DB::table('announcements')->insertGetId(array_merge([
        'school_id' => $school->id,
        'audience' => 'all',
        'title' => 'Libur semester',
        'body' => 'Sekolah libur mulai 20 Desember.',
        'published_at' => now(),
    ], $attrs), 'id');
}
