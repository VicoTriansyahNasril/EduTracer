<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * Operational tables for M7:
 *
 * - storage_deletions: object keys to delete from S3, queued by triggers
 *   whenever an attachments row is deleted or a report card's PDF key is
 *   replaced/deleted; drained by the worker's maintenance loop. Owner only.
 * - cache_versions: per-school counters bumped by triggers on the academic
 *   tables; the API puts the schedule version into its Redis cache keys, so
 *   writes from Laravel invalidate cached schedules. app_api may read its
 *   own school's row.
 * - assignments.reminded_at: the due-date reminder was sent.
 *
 * Trigger functions are SECURITY DEFINER (the API role deletes attachments
 * but has no grant on storage_deletions).
 */
return new class extends Migration
{
    private const VERSIONED = [
        'academic_years', 'terms', 'classes', 'class_enrollments', 'subjects', 'class_subjects', 'schedules',
    ];

    public function up(): void
    {
        Schema::create('storage_deletions', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->uuid('school_id')->nullable();
            $table->string('object_key', 512);
            $table->string('reason', 32);
            $table->integer('attempts')->default(0);
            $table->text('last_error')->nullable();
            // Microseconds: a rounded-up default would hide a fresh row from `run_after <= now()`.
            $table->timestampTz('run_after', 6)->useCurrent();
            $table->timestampTz('created_at')->useCurrent();

            $table->index('run_after');
        });

        Schema::create('cache_versions', function (Blueprint $table) {
            $table->foreignUuid('school_id')->primary()->constrained()->cascadeOnDelete();
            $table->bigInteger('schedule')->default(0);
            $table->timestampTz('updated_at')->useCurrent();
        });

        Schema::table('assignments', function (Blueprint $table) {
            $table->timestampTz('reminded_at')->nullable();
        });

        DB::unprepared(<<<'SQL'
            ALTER TABLE storage_deletions ENABLE ROW LEVEL SECURITY;
            ALTER TABLE cache_versions ENABLE ROW LEVEL SECURITY;
            GRANT SELECT ON cache_versions TO app_api;
            CREATE POLICY api_cache_versions_select ON cache_versions FOR SELECT TO app_api
                USING (school_id = app_current_school());

            CREATE INDEX assignments_reminder_due_idx ON assignments (due_at) WHERE reminded_at IS NULL;
            CREATE INDEX attachments_unattached_idx ON attachments (created_at)
                WHERE assignment_id IS NULL AND submission_id IS NULL AND leave_request_id IS NULL;
            CREATE INDEX outbox_jobs_finished_idx ON outbox_jobs (updated_at) WHERE status IN ('done', 'dead');
            CREATE INDEX user_notifications_read_idx ON user_notifications (read_at) WHERE read_at IS NOT NULL;
            CREATE INDEX refresh_tokens_expires_idx ON refresh_tokens (expires_at);

            CREATE OR REPLACE FUNCTION queue_attachment_object() RETURNS trigger
                LANGUAGE plpgsql SECURITY DEFINER SET search_path = public AS $$
            BEGIN
                INSERT INTO storage_deletions (school_id, object_key, reason)
                VALUES (OLD.school_id, OLD.object_key, 'attachment');
                RETURN NULL;
            END $$;
            CREATE TRIGGER attachments_queue_object AFTER DELETE ON attachments
                FOR EACH ROW EXECUTE FUNCTION queue_attachment_object();

            CREATE OR REPLACE FUNCTION queue_report_card_pdf() RETURNS trigger
                LANGUAGE plpgsql SECURITY DEFINER SET search_path = public AS $$
            BEGIN
                INSERT INTO storage_deletions (school_id, object_key, reason)
                VALUES (OLD.school_id, OLD.pdf_key, 'report_card');
                RETURN NULL;
            END $$;
            CREATE TRIGGER report_cards_queue_replaced_pdf AFTER UPDATE OF pdf_key ON report_cards
                FOR EACH ROW WHEN (OLD.pdf_key IS NOT NULL AND OLD.pdf_key IS DISTINCT FROM NEW.pdf_key)
                EXECUTE FUNCTION queue_report_card_pdf();
            CREATE TRIGGER report_cards_queue_deleted_pdf AFTER DELETE ON report_cards
                FOR EACH ROW WHEN (OLD.pdf_key IS NOT NULL)
                EXECUTE FUNCTION queue_report_card_pdf();

            CREATE OR REPLACE FUNCTION bump_schedule_version() RETURNS trigger
                LANGUAGE plpgsql SECURITY DEFINER SET search_path = public AS $$
            DECLARE
                sid uuid := CASE WHEN TG_OP = 'DELETE' THEN OLD.school_id ELSE NEW.school_id END;
            BEGIN
                INSERT INTO cache_versions (school_id, schedule, updated_at) VALUES (sid, 1, now())
                ON CONFLICT (school_id) DO UPDATE
                    SET schedule = cache_versions.schedule + 1, updated_at = now();
                RETURN NULL;
            END $$;
        SQL);

        foreach (self::VERSIONED as $table) {
            DB::unprepared("CREATE TRIGGER {$table}_bump_schedule_version AFTER INSERT OR UPDATE OR DELETE ON {$table}
                FOR EACH ROW EXECUTE FUNCTION bump_schedule_version()");
        }
    }

    public function down(): void
    {
        foreach (self::VERSIONED as $table) {
            DB::unprepared("DROP TRIGGER IF EXISTS {$table}_bump_schedule_version ON {$table}");
        }
        DB::unprepared(<<<'SQL'
            DROP TRIGGER IF EXISTS report_cards_queue_deleted_pdf ON report_cards;
            DROP TRIGGER IF EXISTS report_cards_queue_replaced_pdf ON report_cards;
            DROP TRIGGER IF EXISTS attachments_queue_object ON attachments;
            DROP FUNCTION IF EXISTS bump_schedule_version();
            DROP FUNCTION IF EXISTS queue_report_card_pdf();
            DROP FUNCTION IF EXISTS queue_attachment_object();
            DROP INDEX IF EXISTS refresh_tokens_expires_idx;
            DROP INDEX IF EXISTS user_notifications_read_idx;
            DROP INDEX IF EXISTS outbox_jobs_finished_idx;
            DROP INDEX IF EXISTS attachments_unattached_idx;
            DROP INDEX IF EXISTS assignments_reminder_due_idx;
        SQL);
        Schema::table('assignments', function (Blueprint $table) {
            $table->dropColumn('reminded_at');
        });
        Schema::dropIfExists('cache_versions');
        Schema::dropIfExists('storage_deletions');
    }
};
