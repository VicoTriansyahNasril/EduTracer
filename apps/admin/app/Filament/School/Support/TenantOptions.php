<?php

namespace App\Filament\School\Support;

use App\Enums\SchoolRole;
use App\Models\AcademicYear;
use App\Models\ClassSubject;
use App\Models\School;
use App\Models\Subject;
use App\Models\User;
use Closure;
use Filament\Facades\Filament;
use Filament\Forms\Components\Field;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;

/**
 * Select options and validation helpers for the school panel. Every option
 * list is scoped to the current tenant; forms additionally validate the
 * submitted ids server-side (a crafted payload must not reference another
 * school), and composite foreign keys back that up in the database.
 */
final class TenantOptions
{
    public static function school(): School
    {
        return Filament::getTenant();
    }

    /** @return array<string, string> */
    public static function academicYears(): array
    {
        return AcademicYear::query()
            ->where('school_id', self::school()->id)
            ->orderByDesc('starts_on')
            ->pluck('name', 'id')
            ->all();
    }

    public static function activeAcademicYearId(): ?string
    {
        return AcademicYear::query()
            ->where('school_id', self::school()->id)
            ->where('is_active', true)
            ->value('id');
    }

    /** Active members with $role in the tenant school, by name. @return array<string, string> */
    public static function members(SchoolRole $role): array
    {
        return User::query()
            ->whereIn('id', DB::table('school_memberships')
                ->select('user_id')
                ->where('school_id', self::school()->id)
                ->where('role', $role->value)
                ->where('status', 'active'))
            ->orderBy('name')
            ->pluck('name', 'id')
            ->all();
    }

    /** @return array<string, string> */
    public static function subjects(): array
    {
        return Subject::query()
            ->where('school_id', self::school()->id)
            ->orderBy('code')
            ->get()
            ->mapWithKeys(fn (Subject $s) => [$s->id => "{$s->code} — {$s->name}"])
            ->all();
    }

    /** Teaching assignments, labelled "X-1 — Matematika (Guru)". @return array<string, string> */
    public static function classSubjects(): array
    {
        return ClassSubject::query()
            ->where('school_id', self::school()->id)
            ->with(['schoolClass.academicYear', 'subject', 'teacher'])
            ->get()
            ->sortBy(fn (ClassSubject $cs) => [$cs->schoolClass->academicYear->starts_on->timestamp * -1, $cs->schoolClass->name, $cs->subject->name])
            ->mapWithKeys(fn (ClassSubject $cs) => [$cs->id => $cs->label().' · '.$cs->schoolClass->academicYear->name])
            ->all();
    }

    /**
     * Wraps a rule check (returns an error message or null) as a Filament
     * validation closure. $check is evaluated by Filament, so it may ask
     * for $value, $get, $record, $livewire, ...
     */
    public static function check(Closure $check): Closure
    {
        return fn (Field $component) => function (string $attribute, mixed $value, Closure $fail) use ($check, $component): void {
            $message = $component->evaluate($check, ['value' => $value]);
            if ($message !== null) {
                $fail($message);
            }
        };
    }

    /** `exists` rule for an id column of a tenant table. */
    public static function existsInSchool(string $table): Closure
    {
        return fn () => function (string $attribute, mixed $value, Closure $fail) use ($table): void {
            if ($value === null) {
                return;
            }
            if (! Str::isUuid((string) $value) || ! DB::table($table)->where('id', $value)->where('school_id', self::school()->id)->exists()) {
                $fail('Pilihan tidak valid untuk sekolah ini.');
            }
        };
    }
}
