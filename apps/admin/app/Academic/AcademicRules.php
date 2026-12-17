<?php

namespace App\Academic;

use App\Enums\SchoolRole;
use App\Models\AcademicYear;
use App\Models\ClassSubject;
use App\Models\SchoolClass;
use Illuminate\Support\Carbon;
use Illuminate\Support\Facades\DB;

/**
 * Cross-row rules of the academic structure that the database does not (or
 * cannot cheaply) enforce. Each method returns an Indonesian error message,
 * or null when the input is valid, so Filament forms can use them as
 * validation closures and tests can call them directly.
 *
 * Schedule slots are half-open [starts_at, ends_at): 07:00–08:00 and
 * 08:00–09:00 do not overlap. Overlaps are only checked within one academic
 * year.
 */
class AcademicRules
{
    public function termOutsideYear(AcademicYear $year, string $startsOn, string $endsOn): ?string
    {
        if (Carbon::parse($startsOn)->lt($year->starts_on) || Carbon::parse($endsOn)->gt($year->ends_on)) {
            return sprintf(
                'Tanggal semester harus di dalam tahun ajaran (%s – %s).',
                $year->starts_on->format('d/m/Y'),
                $year->ends_on->format('d/m/Y'),
            );
        }

        return null;
    }

    /** Editing a year's dates must keep its existing terms inside it. */
    public function yearExcludesTerms(AcademicYear $year, string $startsOn, string $endsOn): ?string
    {
        $term = $year->terms()
            ->where(fn ($q) => $q->where('starts_on', '<', $startsOn)->orWhere('ends_on', '>', $endsOn))
            ->first();

        return $term ? "Semester {$term->name} akan berada di luar tahun ajaran." : null;
    }

    /** The user must hold an active membership with $role in the school. */
    public function notActiveMember(string $schoolId, ?string $userId, SchoolRole $role): ?string
    {
        $ok = $userId !== null && DB::table('school_memberships')
            ->where('school_id', $schoolId)
            ->where('user_id', $userId)
            ->where('role', $role->value)
            ->where('status', 'active')
            ->exists();

        return $ok ? null : "Pilih {$this->roleNoun($role)} aktif dari sekolah ini.";
    }

    public function studentAlreadyEnrolled(SchoolClass $class, string $studentId, ?string $ignoreEnrollmentId = null): ?string
    {
        $other = DB::table('class_enrollments as e')
            ->join('classes as c', 'c.id', '=', 'e.class_id')
            ->where('e.academic_year_id', $class->academic_year_id)
            ->where('e.student_id', $studentId)
            ->when($ignoreEnrollmentId, fn ($q) => $q->where('e.id', '!=', $ignoreEnrollmentId))
            ->value('c.name');

        return $other === null ? null : "Siswa sudah terdaftar di kelas {$other} pada tahun ajaran ini.";
    }

    /** A new or edited slot must not overlap the class's or the teacher's other slots. */
    public function scheduleConflict(ClassSubject $cs, int $day, string $startsAt, string $endsAt, ?string $ignoreScheduleId = null): ?string
    {
        $class = $cs->schoolClass;
        $teacherId = $cs->teacher_id;

        $hit = $this->slotsInYear($class->academic_year_id)
            ->where('s.day_of_week', $day)
            ->where('s.starts_at', '<', $endsAt)
            ->where('s.ends_at', '>', $startsAt)
            ->where(fn ($q) => $q->where('cs.class_id', $class->id)
                ->when($teacherId, fn ($q) => $q->orWhere('cs.teacher_id', $teacherId)))
            ->when($ignoreScheduleId, fn ($q) => $q->where('s.id', '!=', $ignoreScheduleId))
            ->first();

        if ($hit === null) {
            return null;
        }
        $when = $this->when($hit);

        return $hit->class_id === $class->id
            ? "Kelas {$hit->class_name} sudah ada jadwal {$hit->subject_name} pada {$when}."
            : "Guru {$cs->teacher->name} sudah mengajar {$hit->class_name} — {$hit->subject_name} pada {$when}.";
    }

    /** Assigning $teacherId to $cs must not clash with that teacher's other slots. */
    public function teacherConflict(ClassSubject $cs, ?string $teacherId): ?string
    {
        if ($teacherId === null) {
            return null;
        }

        $hit = $this->slotsInYear($cs->schoolClass->academic_year_id)
            ->join('schedules as mine', function ($join) use ($cs) {
                $join->on('mine.day_of_week', '=', 's.day_of_week')
                    ->whereColumn('mine.starts_at', '<', 's.ends_at')
                    ->whereColumn('mine.ends_at', '>', 's.starts_at')
                    ->where('mine.class_subject_id', '=', $cs->id);
            })
            ->where('cs.teacher_id', $teacherId)
            ->where('cs.id', '!=', $cs->id)
            ->first();

        return $hit === null ? null
            : "Guru tersebut sudah mengajar {$hit->class_name} — {$hit->subject_name} pada {$this->when($hit)}.";
    }

    private function slotsInYear(string $academicYearId)
    {
        return DB::table('schedules as s')
            ->join('class_subjects as cs', 'cs.id', '=', 's.class_subject_id')
            ->join('classes as c', 'c.id', '=', 'cs.class_id')
            ->join('subjects as sub', 'sub.id', '=', 'cs.subject_id')
            ->where('c.academic_year_id', $academicYearId)
            ->orderBy('s.starts_at')
            ->select('s.id', 's.day_of_week', 's.starts_at', 's.ends_at', 'cs.class_id',
                'c.name as class_name', 'sub.name as subject_name');
    }

    private function when(object $slot): string
    {
        return sprintf('%s %s–%s', Weekday::from((int) $slot->day_of_week)->getLabel(),
            substr($slot->starts_at, 0, 5), substr($slot->ends_at, 0, 5));
    }

    private function roleNoun(SchoolRole $role): string
    {
        return match ($role) {
            SchoolRole::Teacher => 'guru',
            SchoolRole::Student => 'siswa',
            SchoolRole::Parent => 'orang tua',
            SchoolRole::SchoolAdmin => 'admin sekolah',
        };
    }
}
