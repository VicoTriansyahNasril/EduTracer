<?php

namespace App\Guardians;

use App\Enums\GuardianRelationship;
use App\Enums\GuardianshipStatus;
use App\Models\GuardianInvite;
use App\Models\Guardianship;
use App\Models\School;
use App\Models\User;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;
use InvalidArgumentException;

/**
 * Parent invite codes: `XXXX-XXXX` from an alphabet without look-alike
 * characters, valid for 7 days, single use. Only sha256(normalized code)
 * is stored; the plain code is returned once to be shown to the admin.
 * Must stay in sync with the Rust API (`guardians::normalize_code`).
 */
final class InviteCodes
{
    public const ALPHABET = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';

    public const LENGTH = 8;

    public const VALID_DAYS = 7;

    /**
     * Issues a code for an active student of the school.
     *
     * @return array{0: GuardianInvite, 1: string} the invite and the plain code
     */
    public function issue(School $school, string $studentId, GuardianRelationship $relationship, ?User $by): array
    {
        if (! Str::isUuid($studentId) || ! $this->isActiveStudent($school, $studentId)) {
            throw new InvalidArgumentException('Siswa tidak ditemukan di sekolah ini.');
        }
        $code = $this->generate();
        $invite = new GuardianInvite;
        $invite->forceFill([
            'school_id' => $school->id,
            'student_id' => $studentId,
            'relationship' => $relationship,
            'code_hash' => self::hash($code),
            'expires_at' => now()->addDays(self::VALID_DAYS),
            'created_by' => $by?->id,
        ])->save();

        return [$invite, self::format($code)];
    }

    /** Cancels an unused invite. */
    public function revokeInvite(GuardianInvite $invite): void
    {
        if ($invite->used_at === null && $invite->revoked_at === null) {
            $invite->forceFill(['revoked_at' => now()])->save();
        }
    }

    /** Ends a parent's access to the student. */
    public function revokeGuardianship(Guardianship $link): void
    {
        $link->forceFill(['status' => GuardianshipStatus::Revoked])->save();
    }

    /** Uppercase, without separators and spaces. */
    public static function normalize(string $code): string
    {
        return strtoupper(preg_replace('/[^A-Za-z0-9]/', '', $code) ?? '');
    }

    public static function hash(string $code): string
    {
        return hash('sha256', self::normalize($code));
    }

    /** `ABCD2345` → `ABCD-2345`. */
    public static function format(string $code): string
    {
        $code = self::normalize($code);

        return substr($code, 0, 4).'-'.substr($code, 4);
    }

    private function generate(): string
    {
        $max = strlen(self::ALPHABET) - 1;
        $code = '';
        for ($i = 0; $i < self::LENGTH; $i++) {
            $code .= self::ALPHABET[random_int(0, $max)];
        }

        return $code;
    }

    private function isActiveStudent(School $school, string $studentId): bool
    {
        return DB::table('school_memberships')
            ->where('school_id', $school->id)
            ->where('user_id', $studentId)
            ->where('role', 'student')
            ->where('status', 'active')
            ->exists();
    }
}
