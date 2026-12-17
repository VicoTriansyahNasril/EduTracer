<?php

namespace App\Observers;

use App\Models\AuditLog;
use App\Models\School;
use Filament\Facades\Filament;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Facades\Auth;

/**
 * Writes audit_logs for changes made by a signed-in admin. Changes without a
 * user (seeders, the API, console) are not logged here.
 */
class AuditObserver
{
    /** Never persisted in audit logs. */
    private const IGNORED = ['password', 'remember_token', 'updated_at', 'created_at', 'last_login_at'];

    public function created(Model $model): void
    {
        $this->record('created', $model, $model->getAttributes());
    }

    public function updated(Model $model): void
    {
        $this->record('updated', $model, $model->getChanges());
    }

    public function deleted(Model $model): void
    {
        $this->record('deleted', $model, []);
    }

    private function record(string $action, Model $model, array $changes): void
    {
        if (! Auth::check()) {
            return;
        }
        $changes = array_diff_key($changes, array_flip(self::IGNORED));
        if ($action === 'updated' && $changes === []) {
            return;
        }

        AuditLog::create([
            'school_id' => $this->schoolId($model),
            'actor_id' => Auth::id(),
            'action' => $action,
            'subject_type' => $model::class,
            'subject_id' => $model->getKey(),
            'changes' => array_map(fn ($v) => $v instanceof \BackedEnum ? $v->value : $v, $changes),
            'ip' => request()?->ip(),
        ]);
    }

    private function schoolId(Model $model): ?string
    {
        return match (true) {
            $model instanceof School => $model->getKey(),
            filled($model->getAttribute('school_id')) => $model->getAttribute('school_id'),
            default => Filament::getTenant()?->getKey(),
        };
    }
}
