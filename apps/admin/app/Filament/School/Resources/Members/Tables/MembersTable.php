<?php

namespace App\Filament\School\Resources\Members\Tables;

use App\Enums\SchoolRole;
use App\Filament\School\Resources\Members\Schemas\MemberForm;
use App\Models\SchoolMembership;
use Filament\Actions\Action;
use Filament\Actions\EditAction;
use Filament\Tables\Columns\TextColumn;
use Filament\Tables\Filters\SelectFilter;
use Filament\Tables\Table;
use Illuminate\Support\Facades\Auth;

class MembersTable
{
    public static function configure(Table $table): Table
    {
        return $table
            ->columns([
                TextColumn::make('user.name')->label('Nama')->searchable()->sortable(),
                TextColumn::make('user.email')->label('Email')->searchable(),
                TextColumn::make('role')->label('Peran')->badge(),
                TextColumn::make('status')->label('Status')->badge()
                    ->formatStateUsing(fn (string $state) => MemberForm::STATUSES[$state] ?? $state)
                    ->color(fn (string $state) => $state === 'active' ? 'success' : 'gray'),
                TextColumn::make('created_at')->label('Ditambahkan')->dateTime()->sortable()
                    ->toggleable(isToggledHiddenByDefault: true),
            ])
            ->defaultSort('created_at', 'desc')
            ->filters([
                SelectFilter::make('role')->label('Peran')->options(SchoolRole::class),
                SelectFilter::make('status')->label('Status')->options(MemberForm::STATUSES),
            ])
            ->recordActions([
                Action::make('deactivate')
                    ->label('Nonaktifkan')
                    ->icon('heroicon-o-no-symbol')
                    ->color('danger')
                    ->requiresConfirmation()
                    ->modalDescription('Anggota tidak bisa lagi mengakses sekolah ini di aplikasi.')
                    // An admin cannot lock themselves out of their own school.
                    ->visible(fn (SchoolMembership $record) => $record->status === 'active'
                        && $record->user_id !== Auth::id())
                    ->action(fn (SchoolMembership $record) => $record->update(['status' => 'suspended'])),
                Action::make('activate')
                    ->label('Aktifkan')
                    ->icon('heroicon-o-check-circle')
                    ->color('success')
                    ->visible(fn (SchoolMembership $record) => $record->status !== 'active')
                    ->action(fn (SchoolMembership $record) => $record->update(['status' => 'active'])),
                EditAction::make(),
            ]);
    }
}
