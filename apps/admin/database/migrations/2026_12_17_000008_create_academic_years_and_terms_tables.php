<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * Academic years (tahun ajaran) and their terms (semester).
 *
 * - One active year per school: partial unique index.
 * - Child tables reference (id, school_id) so a row can never point at
 *   another school's year (composite foreign keys).
 * - A trigger keeps term dates inside the year; the admin panel validates the
 *   same rule first with a friendly message.
 * - RLS: read-only for app_api, scoped to app_current_school().
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('academic_years', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->string('name', 32);
            $table->date('starts_on');
            $table->date('ends_on');
            $table->boolean('is_active')->default(false);
            $table->timestampsTz();

            $table->unique(['school_id', 'name']);
            $table->unique(['id', 'school_id']);
        });

        Schema::create('terms', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->uuid('academic_year_id');
            $table->string('name', 32);
            $table->date('starts_on');
            $table->date('ends_on');
            $table->timestampsTz();

            $table->foreign(['academic_year_id', 'school_id'])
                ->references(['id', 'school_id'])->on('academic_years')->cascadeOnDelete();
            $table->unique(['academic_year_id', 'name']);
            $table->index('school_id');
        });

        DB::unprepared(<<<'SQL'
            ALTER TABLE academic_years ADD CONSTRAINT academic_years_dates_check CHECK (ends_on > starts_on);
            CREATE UNIQUE INDEX academic_years_one_active ON academic_years (school_id) WHERE is_active;

            ALTER TABLE terms ADD CONSTRAINT terms_dates_check CHECK (ends_on > starts_on);

            CREATE OR REPLACE FUNCTION terms_within_academic_year() RETURNS trigger
                LANGUAGE plpgsql AS $f$
                BEGIN
                    IF NOT EXISTS (
                        SELECT 1 FROM academic_years y
                        WHERE y.id = NEW.academic_year_id
                          AND NEW.starts_on >= y.starts_on AND NEW.ends_on <= y.ends_on
                    ) THEN
                        RAISE EXCEPTION 'term % is outside its academic year', NEW.name
                            USING ERRCODE = 'check_violation';
                    END IF;
                    RETURN NEW;
                END
                $f$;

            CREATE TRIGGER terms_within_academic_year
                BEFORE INSERT OR UPDATE OF starts_on, ends_on, academic_year_id ON terms
                FOR EACH ROW EXECUTE FUNCTION terms_within_academic_year();

            -- Shrinking a year must not leave its terms outside it.
            CREATE OR REPLACE FUNCTION academic_years_contain_terms() RETURNS trigger
                LANGUAGE plpgsql AS $f$
                BEGIN
                    IF EXISTS (
                        SELECT 1 FROM terms t
                        WHERE t.academic_year_id = NEW.id
                          AND (t.starts_on < NEW.starts_on OR t.ends_on > NEW.ends_on)
                    ) THEN
                        RAISE EXCEPTION 'academic year % would leave terms outside it', NEW.name
                            USING ERRCODE = 'check_violation';
                    END IF;
                    RETURN NEW;
                END
                $f$;

            CREATE TRIGGER academic_years_contain_terms
                BEFORE UPDATE OF starts_on, ends_on ON academic_years
                FOR EACH ROW EXECUTE FUNCTION academic_years_contain_terms();

            ALTER TABLE academic_years ENABLE ROW LEVEL SECURITY;
            ALTER TABLE terms ENABLE ROW LEVEL SECURITY;
            GRANT SELECT ON academic_years, terms TO app_api;
            CREATE POLICY api_academic_years_select ON academic_years
                FOR SELECT TO app_api USING (school_id = app_current_school());
            CREATE POLICY api_terms_select ON terms
                FOR SELECT TO app_api USING (school_id = app_current_school());
        SQL);
    }

    public function down(): void
    {
        Schema::dropIfExists('terms');
        Schema::dropIfExists('academic_years');
        DB::statement('DROP FUNCTION IF EXISTS terms_within_academic_year()');
        DB::statement('DROP FUNCTION IF EXISTS academic_years_contain_terms()');
    }
};
