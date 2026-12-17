<?php

namespace App\Announcements;

use App\Enums\AnnouncementAudience;
use App\Models\Announcement;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;

/**
 * Publishes an announcement: sets `published_at` and, in the same
 * transaction, writes one `user_notifications` row per active member of the
 * audience plus one `push.notify` outbox job (same payload shape as the
 * Rust API's `notifications::queue`). Publishing twice does nothing.
 */
final class AnnouncementPublisher
{
    /** Must match domain::job_kind::PUSH_NOTIFY. */
    public const PUSH_JOB = 'push.notify';

    public const KIND = 'announcement.published';

    /** Returns the number of people notified. */
    public function publish(Announcement $announcement): int
    {
        return DB::transaction(function () use ($announcement) {
            $row = DB::table('announcements')->where('id', $announcement->id)->lockForUpdate()->first();
            if ($row === null || $row->published_at !== null) {
                return 0;
            }
            $now = now();
            DB::table('announcements')->where('id', $row->id)
                ->update(['published_at' => $now, 'updated_at' => $now]);

            $users = $this->audience($row->school_id, AnnouncementAudience::from($row->audience));
            $title = Str::limit($row->title, 157);
            $body = Str::limit(preg_replace('/\s+/', ' ', $row->body) ?? '', 140);
            $items = [];
            $rows = [];
            foreach ($users as $userId) {
                $id = (string) Str::uuid7();
                $data = ['announcement_id' => $row->id];
                $rows[] = [
                    'id' => $id,
                    'school_id' => $row->school_id,
                    'user_id' => $userId,
                    'kind' => self::KIND,
                    'title' => $title,
                    'body' => $body,
                    'data' => json_encode($data),
                    'created_at' => $now,
                ];
                $items[] = [
                    'user_id' => $userId,
                    'title' => $title,
                    'body' => $body,
                    'data' => $data + [
                        'kind' => self::KIND,
                        'notification_id' => $id,
                        'school_id' => $row->school_id,
                    ],
                ];
            }
            foreach (array_chunk($rows, 500) as $chunk) {
                DB::table('user_notifications')->insert($chunk);
            }
            if ($items !== []) {
                DB::table('outbox_jobs')->insert([
                    'school_id' => $row->school_id,
                    'kind' => self::PUSH_JOB,
                    'payload' => json_encode(['items' => $items]),
                    'created_at' => $now,
                    'updated_at' => $now,
                ]);
            }
            $announcement->refresh();

            return count($users);
        });
    }

    /** @return list<string> active members of the audience, each once */
    private function audience(string $schoolId, AnnouncementAudience $audience): array
    {
        $roles = match ($audience) {
            AnnouncementAudience::All => ['school_admin', 'teacher', 'student', 'parent'],
            AnnouncementAudience::Parents => ['parent'],
            AnnouncementAudience::Students => ['student'],
            AnnouncementAudience::Teachers => ['teacher'],
        };

        return DB::table('school_memberships')
            ->where('school_id', $schoolId)
            ->where('status', 'active')
            ->whereIn('role', $roles)
            ->distinct()
            ->orderBy('user_id')
            ->pluck('user_id')
            ->all();
    }
}
