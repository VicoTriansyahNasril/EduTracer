<?php

namespace App\Filament\School\Pages;

use App\Attendance\AttendanceRecap;
use App\Filament\School\Support\TenantOptions;
use App\Models\SchoolClass;
use BackedEnum;
use Filament\Forms\Components\DatePicker;
use Filament\Forms\Components\Select;
use Filament\Pages\Page;
use Filament\Schemas\Components\EmbeddedTable;
use Filament\Schemas\Schema;
use Filament\Support\Icons\Heroicon;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Concerns\InteractsWithTable;
use Filament\Tables\Contracts\HasTable;
use Filament\Tables\Enums\FiltersLayout;
use Filament\Tables\Filters\Filter;
use Filament\Tables\Table;
use Illuminate\Database\Eloquent\Builder;
use UnitEnum;

/**
 * Rekap kehadiran per kelas: every enrolled student with counts per status
 * over a date range (default: this month in the school's timezone).
 */
class AttendanceRecapPage extends Page implements HasTable
{
    use InteractsWithTable;

    protected static ?string $slug = 'attendance-recap';

    protected static ?string $title = 'Rekap Kehadiran';

    protected static ?string $navigationLabel = 'Rekap Kehadiran';

    protected static string|UnitEnum|null $navigationGroup = 'Presensi';

    protected static ?int $navigationSort = 2;

    protected static string|BackedEnum|null $navigationIcon = Heroicon::OutlinedChartBar;

    public function content(Schema $schema): Schema
    {
        return $schema->components([EmbeddedTable::make()]);
    }

    /** Classes of the tenant, active academic year first. @return array<string, string> */
    public static function classOptions(): array
    {
        return SchoolClass::query()
            ->where('classes.school_id', TenantOptions::school()->getKey())
            ->join('academic_years', 'academic_years.id', '=', 'classes.academic_year_id')
            ->orderByDesc('academic_years.is_active')
            ->orderByDesc('academic_years.starts_on')
            ->orderBy('classes.name')
            ->select('classes.*', 'academic_years.name as year_name')
            ->get()
            ->mapWithKeys(fn (SchoolClass $c) => [$c->id => "{$c->name} · {$c->getAttribute('year_name')}"])
            ->all();
    }

    public function table(Table $table): Table
    {
        $today = now(TenantOptions::school()->timezone);

        return $table
            ->query(fn () => $this->recapQuery())
            ->paginated([25, 50, 100])
            ->columns([
                TextColumn::make('name')->label('Siswa'),
                TextColumn::make('present')->label('Hadir'),
                TextColumn::make('late')->label('Terlambat'),
                TextColumn::make('sick')->label('Sakit'),
                TextColumn::make('excused')->label('Izin'),
                TextColumn::make('absent')->label('Alpa'),
                TextColumn::make('total')->label('Total'),
            ])
            ->filters([
                Filter::make('recap')
                    ->schema([
                        Select::make('class_id')->label('Kelas')
                            ->options(fn () => self::classOptions())
                            ->default(fn () => array_key_first(self::classOptions())),
                        DatePicker::make('from')->label('Dari')->default($today->copy()->startOfMonth()->toDateString()),
                        DatePicker::make('to')->label('Sampai')->default($today->toDateString()),
                    ])
                    ->columns(3)
                    // The counts depend on the filter values, so the table query
                    // itself reads them (recapQuery); this filter only holds state.
                    ->query(fn ($query) => $query),
            ], layout: FiltersLayout::AboveContent)
            ->emptyStateHeading('Pilih kelas dan rentang tanggal')
            ->recordUrl(null);
    }

    /** Only classes of the tenant are accepted; anything else yields no rows. */
    private function recapQuery(): Builder
    {
        $state = $this->tableFilters['recap'] ?? [];
        $classId = (string) ($state['class_id'] ?? '');

        return AttendanceRecap::query(
            TenantOptions::school()->getKey(),
            array_key_exists($classId, self::classOptions()) ? $classId : null,
            $state['from'] ?? null,
            $state['to'] ?? null,
        );
    }
}
