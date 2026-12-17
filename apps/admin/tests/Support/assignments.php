<?php

use App\Models\School;
use App\Models\User;
use Illuminate\Support\Facades\DB;

/*
 * Raw-SQL seed helpers shared by the assignment tests (owner connection,
 * RLS bypassed). Builds on attendanceChain() for the class structure.
 */

function assignmentRow(School $school, string $classSubject, array $attrs = []): string
{
    return DB::table('assignments')->insertGetId(array_merge([
        'school_id' => $school->id,
        'class_subject_id' => $classSubject,
        'title' => 'Latihan Bab 1',
        'due_at' => now()->addWeek(),
    ], $attrs), 'id');
}

function submissionRow(School $school, string $assignment, string $student, array $attrs = []): string
{
    return DB::table('submissions')->insertGetId(array_merge([
        'school_id' => $school->id,
        'assignment_id' => $assignment,
        'student_id' => $student,
        'submitted_at' => now(),
    ], $attrs), 'id');
}

function attachmentRow(School $school, string $purpose, array $attrs = []): string
{
    $uploader = $attrs['uploaded_by'] ?? User::factory()->create()->id;
    $key = (string) str()->uuid();

    return DB::table('attachments')->insertGetId(array_merge([
        'school_id' => $school->id,
        'uploaded_by' => $uploader,
        'purpose' => $purpose,
        'object_key' => "{$school->id}/{$purpose}/{$key}",
        'filename' => 'tugas.pdf',
        'content_type' => 'application/pdf',
        'size_bytes' => 1024,
    ], $attrs), 'id');
}
