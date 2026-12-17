<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * In-app notification history for mobile users and their push device tokens.
 *
 * - user_notifications (not `notifications`: Laravel's database notifications
 *   for the admin panel already use that name). The API inserts rows for any
 *   user of the current school (e.g. a teacher's action notifies a student)
 *   but each user only reads and marks read their own rows; only read_at is
 *   updatable.
 * - device_tokens are owned by a user, not a school: one device receives the
 *   pushes of every school its user belongs to (payloads carry school_id).
 *   Registration goes through register_device_token() (SECURITY DEFINER) so a
 *   token that moves to another account is reassigned without app_api ever
 *   seeing other users' rows. The worker (owner role) reads all tokens.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('user_notifications', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->foreignUuid('user_id')->constrained()->cascadeOnDelete();
            $table->string('kind', 64);
            $table->string('title', 160);
            $table->text('body');
            $table->jsonb('data')->default('{}');
            $table->timestampTz('read_at')->nullable();
            $table->timestampTz('created_at')->useCurrent();

            $table->index(['user_id', 'school_id', 'id']);
            $table->index('school_id');
        });

        Schema::create('device_tokens', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('user_id')->constrained()->cascadeOnDelete();
            $table->string('token', 4096)->unique();
            $table->string('platform', 16);
            $table->timestampTz('last_seen_at')->useCurrent();
            $table->timestampsTz();

            $table->index('user_id');
        });

        DB::unprepared(<<<'SQL'
            ALTER TABLE device_tokens ADD CONSTRAINT device_tokens_platform_check
                CHECK (platform IN ('android', 'ios', 'web'));

            ALTER TABLE user_notifications ENABLE ROW LEVEL SECURITY;
            GRANT SELECT, INSERT ON user_notifications TO app_api;
            GRANT UPDATE (read_at) ON user_notifications TO app_api;
            CREATE POLICY api_user_notifications_select ON user_notifications FOR SELECT TO app_api
                USING (school_id = app_current_school() AND user_id = app_current_user());
            CREATE POLICY api_user_notifications_update ON user_notifications FOR UPDATE TO app_api
                USING (school_id = app_current_school() AND user_id = app_current_user())
                WITH CHECK (school_id = app_current_school() AND user_id = app_current_user());
            CREATE POLICY api_user_notifications_insert ON user_notifications FOR INSERT TO app_api
                WITH CHECK (school_id = app_current_school());

            ALTER TABLE device_tokens ENABLE ROW LEVEL SECURITY;
            GRANT SELECT, DELETE ON device_tokens TO app_api;
            CREATE POLICY api_device_tokens_own ON device_tokens FOR ALL TO app_api
                USING (user_id = app_current_user()) WITH CHECK (user_id = app_current_user());

            CREATE OR REPLACE FUNCTION register_device_token(p_token text, p_platform text) RETURNS void
                LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path = public
                AS $f$
                DECLARE
                    v_user uuid := app_current_user();
                BEGIN
                    IF v_user IS NULL THEN
                        RAISE EXCEPTION 'register_device_token: app.user_id is not set'
                            USING ERRCODE = 'insufficient_privilege';
                    END IF;
                    INSERT INTO device_tokens (user_id, token, platform, last_seen_at, created_at, updated_at)
                    VALUES (v_user, p_token, p_platform, now(), now(), now())
                    ON CONFLICT (token) DO UPDATE
                        SET user_id = EXCLUDED.user_id, platform = EXCLUDED.platform,
                            last_seen_at = now(), updated_at = now();
                END
                $f$;
            REVOKE ALL ON FUNCTION register_device_token(text, text) FROM PUBLIC;
            GRANT EXECUTE ON FUNCTION register_device_token(text, text) TO app_api;
        SQL);
    }

    public function down(): void
    {
        DB::statement('DROP FUNCTION IF EXISTS register_device_token(text, text)');
        Schema::dropIfExists('device_tokens');
        Schema::dropIfExists('user_notifications');
    }
};
