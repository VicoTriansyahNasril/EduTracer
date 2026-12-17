<?php

namespace App\Console\Commands;

use Carbon\CarbonImmutable;
use Illuminate\Console\Command;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Hash;
use Illuminate\Support\Str;

/**
 * Dataset for the k6 "pagi" scenario (loadtest/pagi.js): one school with
 * N classes × M students, one teacher per class (homeroom and the only
 * subject), one parent per student and a slot today for every class.
 *
 * Accounts: guru{n}@{slug}.test, siswa{n}@{slug}.test, ortu{n}@{slug}.test
 * (n from 1), all with the password given on the command line. Re-running
 * with the same slug updates the same rows. Refuses to run in production.
 */
class SeedLoadTest extends Command
{
    protected $signature = 'edutracer:seed-load
        {--slug=uji-beban : School slug (also the e-mail domain)}
        {--password= : Password for every account (min. 8 characters)}
        {--classes=30 : Number of classes (one teacher each)}
        {--students=10 : Students per class (one parent each)}';

    protected $description = 'Create the load-test school for loadtest/pagi.js (never in production)';

    public function handle(): int
    {
        if (app()->isProduction()) {
            $this->error('Refusing to seed load-test data in production.');

            return self::FAILURE;
        }
        $password = (string) $this->option('password');
        if (strlen($password) < 8) {
            $this->error('--password must have at least 8 characters.');

            return self::FAILURE;
        }
        $slug = Str::slug((string) $this->option('slug'));
        $classes = max(1, (int) $this->option('classes'));
        $perClass = max(1, (int) $this->option('students'));

        $counts = DB::transaction(fn () => $this->seed($slug, Hash::make($password), $classes, $perClass));

        $this->info(sprintf(
            'School %s: %d teachers, %d classes, %d students, %d parents, %d slots on ISO day %d.',
            $slug, $counts['teachers'], $classes, $counts['students'], $counts['parents'], $classes, $counts['day'],
        ));

        return self::SUCCESS;
    }

    /** @return array{teachers: int, students: int, parents: int, day: int} */
    private function seed(string $slug, string $hash, int $classes, int $perClass): array
    {
        $now = now();
        $schoolId = $this->upsertReturningId('schools', ['slug' => $slug], [
            'name' => 'Sekolah Uji Beban',
            'timezone' => 'Asia/Jakarta',
        ]);
        $today = CarbonImmutable::now('Asia/Jakarta');
        $yearId = $this->upsertReturningId('academic_years', ['school_id' => $schoolId, 'name' => 'Uji Beban'], [
            'starts_on' => $today->subMonths(3)->toDateString(),
            'ends_on' => $today->addMonths(6)->toDateString(),
            'is_active' => true,
        ]);
        $this->upsertReturningId('terms', ['academic_year_id' => $yearId, 'name' => 'Semester Uji'], [
            'school_id' => $schoolId,
            'starts_on' => $today->subMonths(1)->toDateString(),
            'ends_on' => $today->addMonths(3)->toDateString(),
        ]);
        $subjectId = $this->upsertReturningId('subjects', ['school_id' => $schoolId, 'code' => 'MTK'], [
            'name' => 'Matematika',
        ]);

        $users = function (string $prefix, string $label, int $count) use ($slug, $hash, $now): array {
            $rows = [];
            for ($n = 1; $n <= $count; $n++) {
                $rows[] = [
                    'email' => "{$prefix}{$n}@{$slug}.test",
                    'name' => "{$label} {$n}",
                    'password' => $hash,
                    'is_active' => true,
                    'created_at' => $now,
                    'updated_at' => $now,
                ];
            }
            // Emails are unique case-insensitively (expression index), so no ON CONFLICT here.
            $emails = array_column($rows, 'email');
            DB::table('users')->whereIn('email', $emails)
                ->update(['password' => $hash, 'is_active' => true, 'updated_at' => $now]);
            $existing = DB::table('users')->whereIn('email', $emails)->pluck('email')->flip();
            $missing = array_values(array_filter($rows, fn (array $row) => ! $existing->has($row['email'])));
            foreach (array_chunk($missing, 500) as $chunk) {
                DB::table('users')->insert($chunk);
            }

            return DB::table('users')->whereIn('email', array_column($rows, 'email'))
                ->pluck('id', 'email')
                ->sortKeys(SORT_NATURAL)
                ->values()
                ->all();
        };
        $students = $classes * $perClass;
        $teacherIds = $users('guru', 'Guru', $classes);
        $studentIds = $users('siswa', 'Siswa', $students);
        $parentIds = $users('ortu', 'Orang Tua', $students);

        $memberships = [];
        foreach ([['teacher', $teacherIds], ['student', $studentIds], ['parent', $parentIds]] as [$role, $ids]) {
            foreach ($ids as $id) {
                $memberships[] = [
                    'school_id' => $schoolId, 'user_id' => $id, 'role' => $role, 'status' => 'active',
                    'created_at' => $now, 'updated_at' => $now,
                ];
            }
        }
        foreach (array_chunk($memberships, 500) as $chunk) {
            DB::table('school_memberships')->upsert($chunk, ['school_id', 'user_id', 'role'], ['status', 'updated_at']);
        }

        $day = $today->dayOfWeekIso;
        for ($c = 0; $c < $classes; $c++) {
            $classId = $this->upsertReturningId('classes', ['academic_year_id' => $yearId, 'name' => 'Kelas '.($c + 1)], [
                'school_id' => $schoolId,
                'grade_level' => 10 + $c % 3,
                'homeroom_teacher_id' => $teacherIds[$c],
            ]);
            $classSubjectId = $this->upsertReturningId('class_subjects', ['class_id' => $classId, 'subject_id' => $subjectId], [
                'school_id' => $schoolId,
                'teacher_id' => $teacherIds[$c],
            ]);
            DB::table('schedules')->where('class_subject_id', $classSubjectId)->delete();
            DB::table('schedules')->insert([
                'school_id' => $schoolId, 'class_subject_id' => $classSubjectId, 'day_of_week' => $day,
                'starts_at' => '07:00', 'ends_at' => '08:30', 'created_at' => $now, 'updated_at' => $now,
            ]);
            $enrollments = [];
            $links = [];
            for ($s = $c * $perClass; $s < ($c + 1) * $perClass; $s++) {
                $enrollments[] = [
                    'school_id' => $schoolId, 'academic_year_id' => $yearId, 'class_id' => $classId,
                    'student_id' => $studentIds[$s], 'created_at' => $now, 'updated_at' => $now,
                ];
                $links[] = [
                    'school_id' => $schoolId, 'parent_id' => $parentIds[$s], 'student_id' => $studentIds[$s],
                    'relationship' => 'guardian', 'status' => 'active', 'created_at' => $now, 'updated_at' => $now,
                ];
            }
            DB::table('class_enrollments')->upsert($enrollments, ['academic_year_id', 'student_id'], ['class_id', 'updated_at']);
            DB::table('guardianships')->upsert($links, ['parent_id', 'student_id'], ['status', 'updated_at']);
        }

        return [
            'teachers' => count($teacherIds),
            'students' => count($studentIds),
            'parents' => count($parentIds),
            'day' => $day,
        ];
    }

    /** Inserts or updates one row by `$keys` and returns its id. */
    private function upsertReturningId(string $table, array $keys, array $values): string
    {
        $now = now();
        $existing = DB::table($table)->where($keys)->value('id');
        if ($existing) {
            DB::table($table)->where('id', $existing)->update($values + ['updated_at' => $now]);

            return $existing;
        }

        return DB::table($table)->insertGetId($keys + $values + ['created_at' => $now, 'updated_at' => $now]);
    }
}
