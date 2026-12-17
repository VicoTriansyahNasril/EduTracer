<?php

namespace App\Models;

use App\Enums\SchoolRole;
use Database\Factories\UserFactory;
use Filament\Models\Contracts\FilamentUser;
use Filament\Models\Contracts\HasTenants;
use Filament\Panel;
use Illuminate\Database\Eloquent\Attributes\Fillable;
use Illuminate\Database\Eloquent\Attributes\Hidden;
use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Factories\HasFactory;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsToMany;
use Illuminate\Database\Eloquent\Relations\HasMany;
use Illuminate\Foundation\Auth\User as Authenticatable;
use Illuminate\Notifications\Notifiable;
use Illuminate\Support\Collection;

#[Fillable(['name', 'email', 'phone', 'password', 'is_active'])]
#[Hidden(['password', 'remember_token'])]
class User extends Authenticatable implements FilamentUser, HasTenants
{
    /** @use HasFactory<UserFactory> */
    use HasFactory, HasUuids, Notifiable;

    /** Mirrors the column defaults so freshly created models are consistent. */
    protected $attributes = [
        'is_active' => true,
        'is_platform_admin' => false,
    ];

    protected function casts(): array
    {
        return [
            'email_verified_at' => 'datetime',
            'last_login_at' => 'datetime',
            'password' => 'hashed',
            'is_platform_admin' => 'boolean',
            'is_active' => 'boolean',
        ];
    }

    /** @return HasMany<SchoolMembership, $this> */
    public function memberships(): HasMany
    {
        return $this->hasMany(SchoolMembership::class);
    }

    /** @return BelongsToMany<School, $this> */
    public function schools(): BelongsToMany
    {
        return $this->belongsToMany(School::class, 'school_memberships')
            ->withPivot(['role', 'status'])
            ->withTimestamps();
    }

    /**
     * platform: active platform admins only.
     * school:   active users who administer at least one active school.
     */
    public function canAccessPanel(Panel $panel): bool
    {
        if (! $this->is_active) {
            return false;
        }

        return match ($panel->getId()) {
            'platform' => $this->is_platform_admin,
            'school' => $this->administeredSchools()->exists(),
            default => false,
        };
    }

    /** @return BelongsToMany<School, $this> */
    public function administeredSchools(): BelongsToMany
    {
        return $this->schools()
            ->wherePivot('role', SchoolRole::SchoolAdmin->value)
            ->wherePivot('status', 'active')
            ->where('schools.is_active', true);
    }

    /** Schools this user may open in the school panel. */
    public function getTenants(Panel $panel): Collection
    {
        return $this->administeredSchools()->orderBy('name')->get();
    }

    public function canAccessTenant(Model $tenant): bool
    {
        return $this->is_active
            && $this->administeredSchools()->whereKey($tenant->getKey())->exists();
    }
}
