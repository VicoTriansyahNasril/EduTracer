<?php

namespace App\Filament\School\Resources\Schedules\Schemas;

use App\Academic\AcademicRules;
use App\Academic\Weekday;
use App\Filament\School\Support\TenantOptions;
use App\Models\ClassSubject;
use App\Models\Schedule;
use Filament\Forms\Components\Select;
use Filament\Forms\Components\TextInput;
use Filament\Forms\Components\TimePicker;
use Filament\Schemas\Components\Utilities\Get;
use Filament\Schemas\Schema;

class ScheduleForm
{
    public static function configure(Schema $schema): Schema
    {
        return $schema->components([
            Select::make('class_subject_id')->label('Kelas — Mapel (Guru)')
                ->options(fn () => TenantOptions::classSubjects())
                ->searchable()
                ->required()
                ->rule(TenantOptions::existsInSchool('class_subjects')),
            Select::make('day_of_week')->label('Hari')->options(Weekday::class)->required(),
            TimePicker::make('starts_at')->label('Mulai')->seconds(false)->required(),
            // Half-open [starts_at, ends_at): a slot may start when another ends.
            TimePicker::make('ends_at')->label('Selesai')->seconds(false)->required()->after('starts_at')
                ->rule(TenantOptions::check(fn (mixed $value, Get $get, ?Schedule $record) => self::conflict($get, (string) $value, $record))),
            TextInput::make('room')->label('Ruang')->maxLength(64),
        ]);
    }

    private static function conflict(Get $get, string $endsAt, ?Schedule $record): ?string
    {
        $day = $get('day_of_week');
        $day = $day instanceof Weekday ? $day->value : (int) $day;
        $startsAt = (string) $get('starts_at');
        $cs = ClassSubject::query()
            ->where('school_id', TenantOptions::school()->getKey())
            ->find($get('class_subject_id'));

        if ($cs === null || $day < 1 || $day > 7 || $startsAt === '' || $endsAt === '') {
            return null; // reported by the required/exists rules of the other fields
        }

        return app(AcademicRules::class)->scheduleConflict($cs, $day, $startsAt, $endsAt, $record?->getKey());
    }
}
