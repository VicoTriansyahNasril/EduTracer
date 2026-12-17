<?php

use App\Models\School;
use Illuminate\Support\Facades\DB;

/*
 * Raw-SQL seed helpers shared by the grade and report card tests (owner
 * connection, RLS bypassed). Builds on attendanceChain() for the class
 * structure.
 */

/** A term of the chain's academic year. */
function termRow(School $school, string $year, array $attrs = []): string
{
    return DB::table('terms')->insertGetId(array_merge([
        'school_id' => $school->id,
        'academic_year_id' => $year,
        'name' => 'Semester '.str()->random(6),
        'starts_on' => '2026-07-13',
        'ends_on' => '2026-12-19',
    ], $attrs), 'id');
}

function gradeItemRow(School $school, string $classSubject, string $term, array $attrs = []): string
{
    return DB::table('grade_items')->insertGetId(array_merge([
        'school_id' => $school->id,
        'class_subject_id' => $classSubject,
        'term_id' => $term,
        'kind' => 'quiz',
        'title' => 'Kuis 1',
    ], $attrs), 'id');
}

function gradeRow(School $school, string $item, string $student, array $attrs = []): string
{
    return DB::table('grades')->insertGetId(array_merge([
        'school_id' => $school->id,
        'grade_item_id' => $item,
        'student_id' => $student,
        'score' => 80,
    ], $attrs), 'id');
}

function reportCardRow(School $school, string $student, string $class, string $term, array $attrs = []): string
{
    return DB::table('report_cards')->insertGetId(array_merge([
        'school_id' => $school->id,
        'student_id' => $student,
        'class_id' => $class,
        'term_id' => $term,
    ], $attrs), 'id');
}
