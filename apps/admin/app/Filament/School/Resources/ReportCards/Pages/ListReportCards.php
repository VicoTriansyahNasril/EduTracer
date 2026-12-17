<?php

namespace App\Filament\School\Resources\ReportCards\Pages;

use App\Filament\School\Pages\AttendanceRecapPage;
use App\Filament\School\Resources\GradeItems\GradeItemResource;
use App\Filament\School\Resources\ReportCards\ReportCardResource;
use App\Filament\School\Support\TenantOptions;
use App\ReportCards\ReportCardService;
use Filament\Actions\Action;
use Filament\Forms\Components\Select;
use Filament\Notifications\Notification;
use Filament\Resources\Pages\ListRecords;
use Illuminate\Validation\ValidationException;
use InvalidArgumentException;

class ListReportCards extends ListRecords
{
    protected static string $resource = ReportCardResource::class;

    protected function getHeaderActions(): array
    {
        return [
            Action::make('createDrafts')
                ->label('Buat draf rapot')
                ->icon('heroicon-o-document-plus')
                ->modalDescription('Membuat atau memperbarui draf rapot untuk setiap siswa kelas. Rapot yang sudah terbit tidak diubah.')
                ->schema([
                    Select::make('class_id')->label('Kelas')->required()
                        ->options(fn () => AttendanceRecapPage::classOptions()),
                    Select::make('term_id')->label('Semester')->required()
                        ->options(fn () => GradeItemResource::termOptions()),
                ])
                ->action(function (array $data) {
                    try {
                        $count = app(ReportCardService::class)
                            ->createDrafts(TenantOptions::school(), (string) $data['class_id'], (string) $data['term_id']);
                    } catch (InvalidArgumentException $e) {
                        throw ValidationException::withMessages(['mountedActions.0.data.term_id' => $e->getMessage()]);
                    }
                    Notification::make()
                        ->title("{$count} draf rapot dijadwalkan")
                        ->body('PDF dibuat di latar belakang.')
                        ->success()
                        ->send();
                }),
        ];
    }
}
