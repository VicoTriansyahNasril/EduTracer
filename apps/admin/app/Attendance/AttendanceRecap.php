<?php

namespace App\Attendance;

use App\Enums\AttendanceStatus;
use App\Models\User;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Query\Builder as QueryBuilder;
use Illuminate\Support\Facades\DB;

/**
 * Per-student attendance counts of one class over a date range (inclusive),
 * across the sessions of every subject of the class. Every enrolled student
 * is listed, also those without records (all zeros). The class must belong
 * to $schoolId, otherwise the result is empty.
 */
final class AttendanceRecap
{
    /** @return Builder<User> students with columns present, late, sick, excused, absent, total */
    public static function query(string $schoolId, ?string $classId, ?string $from, ?string $to): Builder
    {
        $query = User::query()->select('users.id', 'users.name');
        if ($classId === null || $from === null || $to === null) {
            return $query->whereRaw('false');
        }

        $query->whereIn('users.id', DB::table('class_enrollments')
            ->select('student_id')
            ->where('school_id', $schoolId)
            ->where('class_id', $classId));

        $records = fn (?AttendanceStatus $status) => function (QueryBuilder $q) use ($schoolId, $classId, $from, $to, $status) {
            $q->from('attendance_records as r')
                ->join('attendance_sessions as s', 's.id', '=', 'r.session_id')
                ->join('class_subjects as cs', 'cs.id', '=', 's.class_subject_id')
                ->selectRaw('count(*)')
                ->whereColumn('r.student_id', 'users.id')
                ->where('r.school_id', $schoolId)
                ->where('cs.class_id', $classId)
                ->whereBetween('s.session_date', [$from, $to])
                ->when($status, fn (QueryBuilder $q, AttendanceStatus $s) => $q->where('r.status', $s->value));
        };

        foreach (AttendanceStatus::cases() as $status) {
            $query->selectSub($records($status), $status->value);
        }

        return $query->selectSub($records(null), 'total')->orderBy('users.name')->orderBy('users.id');
    }
}
