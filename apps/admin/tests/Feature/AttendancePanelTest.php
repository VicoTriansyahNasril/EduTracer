<?php

use App\Enums\SchoolRole;
use App\Filament\School\Pages\AttendanceRecapPage;
use App\Filament\School\Resources\AttendanceSessions\Pages\ListAttendanceSessions;
use App\Filament\School\Resources\AttendanceSessions\Pages\ViewAttendanceSession;
use App\Filament\School\Resources\AttendanceSessions\RelationManagers\RecordsRelationManager;
use App\Models\AttendanceSession;
use App\Models\School;
use App\Models\SchoolMembership;
use App\Models\User;
use Filament\Facades\Filament;
use Livewire\Livewire;

beforeEach(function () {
    $this->a = School::factory()->create(['slug' => 'presensi-a']);
    $this->b = School::factory()->create(['slug' => 'presensi-b']);
    $this->admin = User::factory()->create();
    SchoolMembership::create(['school_id' => $this->a->id, 'user_id' => $this->admin->id, 'role' => SchoolRole::SchoolAdmin->value, 'status' => 'active']);

    $this->chainA = attendanceChain($this->a);
    $this->chainB = attendanceChain($this->b);
    User::query()->whereKey($this->chainA['student'])->update(['name' => 'Siswa Sekolah A']);
    User::query()->whereKey($this->chainB['student'])->update(['name' => 'Siswa Sekolah B']);
    $today = now('Asia/Jakarta')->toDateString();
    $this->sessionA = AttendanceSession::find(sessionRow($this->a, $this->chainA['classSubject'], ['session_date' => $today]));
    $this->sessionB = AttendanceSession::find(sessionRow($this->b, $this->chainB['classSubject'], ['session_date' => $today]));
    recordRow($this->a, $this->sessionA->id, $this->chainA['student'], ['status' => 'late', 'source' => 'qr']);
    recordRow($this->b, $this->sessionB->id, $this->chainB['student']);

    $this->actingAs($this->admin);
    Filament::setCurrentPanel('school');
    Filament::setTenant($this->a);
    Filament::bootCurrentPanel();
});

it('opens the attendance pages of the own school only', function (string $path) {
    $this->get("/admin/presensi-a/{$path}")->assertOk();
    $this->get("/admin/presensi-b/{$path}")->assertNotFound();
})->with(['attendance-sessions', 'attendance-recap']);

it('has no create or edit pages for sessions', function () {
    $this->get('/admin/presensi-a/attendance-sessions/create')->assertNotFound();
    $this->get("/admin/presensi-a/attendance-sessions/{$this->sessionA->id}/edit")->assertNotFound();
});

it('lists only sessions of the current school with status counts', function () {
    Livewire::test(ListAttendanceSessions::class)
        ->assertCanSeeTableRecords([$this->sessionA])
        ->assertCanNotSeeTableRecords([$this->sessionB])
        ->assertTableColumnStateSet('late_count', 1, $this->sessionA);
});

it('shows the records of a session', function () {
    $this->get("/admin/presensi-a/attendance-sessions/{$this->sessionA->id}")->assertOk();
    $this->get("/admin/presensi-a/attendance-sessions/{$this->sessionB->id}")->assertNotFound();

    Livewire::test(RecordsRelationManager::class, [
        'ownerRecord' => $this->sessionA,
        'pageClass' => ViewAttendanceSession::class,
    ])->assertSee('Siswa Sekolah A')->assertSee('Terlambat');
});

it('shows the recap of a selected class', function () {
    Livewire::test(AttendanceRecapPage::class)
        ->filterTable('recap', ['class_id' => $this->chainA['class'], 'from' => '2026-01-01', 'to' => '2027-12-31'])
        ->assertSee('Siswa Sekolah A')
        ->assertDontSee('Siswa Sekolah B');
});

it('shows nothing for a class of another school in the recap', function () {
    Livewire::test(AttendanceRecapPage::class)
        ->filterTable('recap', ['class_id' => $this->chainB['class'], 'from' => '2026-01-01', 'to' => '2027-12-31'])
        ->assertDontSee('Siswa Sekolah B')
        ->assertSee('Pilih kelas dan rentang tanggal');
});
