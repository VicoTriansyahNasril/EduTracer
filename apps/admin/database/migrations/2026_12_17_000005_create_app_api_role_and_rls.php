<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Support\Facades\DB;

/*
 * Tenant isolation for the Rust API.
 *
 * - `app_api` is a NOLOGIN group role. Every grant and policy targets it; the
 *   API's login role (e.g. `edutracer_api`) is a member of it. The login role is
 *   created by infra (infra/postgres/init/02-api-role.sh), not here, because
 *   its name and password are environment specific.
 * - RLS is enabled but not FORCEd: the table owner (Laravel, the worker)
 *   bypasses it; `app_api` is always filtered.
 * - The API sets `app.user_id` / `app.school_id` with set_config(..., true)
 *   at the start of every transaction. Unset or empty settings match nothing.
 * - Lookups needed before the user is known (login by email) go through
 *   SECURITY DEFINER functions that return only what the API needs.
 */
return new class extends Migration
{
    public function up(): void
    {
        DB::unprepared(<<<'SQL'
            DO $$
            BEGIN
                IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'app_api') THEN
                    CREATE ROLE app_api NOLOGIN;
                END IF;
            END
            $$;

            CREATE OR REPLACE FUNCTION app_current_user() RETURNS uuid
                LANGUAGE sql STABLE
                AS $f$ SELECT nullif(current_setting('app.user_id', true), '')::uuid $f$;

            CREATE OR REPLACE FUNCTION app_current_school() RETURNS uuid
                LANGUAGE sql STABLE
                AS $f$ SELECT nullif(current_setting('app.school_id', true), '')::uuid $f$;

            CREATE OR REPLACE FUNCTION auth_find_user(p_email text)
                RETURNS TABLE (id uuid, password text, is_active boolean)
                LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public
                AS $f$
                    SELECT u.id, u.password::text, u.is_active
                    FROM users u
                    WHERE lower(u.email) = lower(trim(p_email))
                $f$;

            CREATE OR REPLACE FUNCTION auth_touch_login(p_user uuid) RETURNS void
                LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = public
                AS $f$ UPDATE users SET last_login_at = now() WHERE id = p_user $f$;

            REVOKE ALL ON FUNCTION auth_find_user(text) FROM PUBLIC;
            REVOKE ALL ON FUNCTION auth_touch_login(uuid) FROM PUBLIC;
            GRANT EXECUTE ON FUNCTION auth_find_user(text), auth_touch_login(uuid) TO app_api;
            GRANT EXECUTE ON FUNCTION app_current_user(), app_current_school() TO app_api;

            GRANT USAGE ON SCHEMA public TO app_api;
            GRANT SELECT ON schools, school_memberships TO app_api;
            GRANT SELECT (id, name, email, phone, is_active, created_at) ON users TO app_api;
            GRANT SELECT, INSERT, UPDATE ON refresh_tokens TO app_api;

            ALTER TABLE schools ENABLE ROW LEVEL SECURITY;
            ALTER TABLE school_memberships ENABLE ROW LEVEL SECURITY;
            ALTER TABLE users ENABLE ROW LEVEL SECURITY;
            ALTER TABLE outbox_jobs ENABLE ROW LEVEL SECURITY;

            CREATE POLICY api_memberships_select ON school_memberships
                FOR SELECT TO app_api
                USING (school_id = app_current_school() OR user_id = app_current_user());

            CREATE POLICY api_schools_select ON schools
                FOR SELECT TO app_api
                USING (
                    id = app_current_school()
                    OR id IN (SELECT m.school_id FROM school_memberships m WHERE m.user_id = app_current_user())
                );

            CREATE POLICY api_users_select ON users
                FOR SELECT TO app_api
                USING (
                    id = app_current_user()
                    OR EXISTS (
                        SELECT 1 FROM school_memberships m
                        WHERE m.user_id = users.id AND m.school_id = app_current_school()
                    )
                );
        SQL);
    }

    public function down(): void
    {
        DB::unprepared(<<<'SQL'
            DROP POLICY IF EXISTS api_users_select ON users;
            DROP POLICY IF EXISTS api_schools_select ON schools;
            DROP POLICY IF EXISTS api_memberships_select ON school_memberships;

            ALTER TABLE outbox_jobs DISABLE ROW LEVEL SECURITY;
            ALTER TABLE users DISABLE ROW LEVEL SECURITY;
            ALTER TABLE school_memberships DISABLE ROW LEVEL SECURITY;
            ALTER TABLE schools DISABLE ROW LEVEL SECURITY;

            REVOKE ALL ON refresh_tokens, users, schools, school_memberships FROM app_api;
            DROP FUNCTION IF EXISTS auth_touch_login(uuid);
            DROP FUNCTION IF EXISTS auth_find_user(text);
            DROP FUNCTION IF EXISTS app_current_school();
            DROP FUNCTION IF EXISTS app_current_user();
        SQL);
    }
};
