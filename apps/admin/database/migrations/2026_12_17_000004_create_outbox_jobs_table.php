<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * Transactional outbox consumed by services/worker (Rust).
 * Rows are inserted in the same transaction as the data change they belong to.
 * The worker claims rows with FOR UPDATE SKIP LOCKED; an insert trigger sends
 * NOTIFY on channel 'outbox_jobs' so idle workers wake up immediately.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('outbox_jobs', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->nullable()->constrained()->cascadeOnDelete();
            $table->string('kind', 64);
            $table->jsonb('payload')->default('{}');
            $table->string('status', 16)->default('pending');
            $table->integer('attempts')->default(0);
            $table->integer('max_attempts')->default(10);
            $table->timestampTz('run_after')->useCurrent();
            $table->timestampTz('locked_at')->nullable();
            $table->text('last_error')->nullable();
            $table->timestampsTz();
        });

        DB::statement("ALTER TABLE outbox_jobs ADD CONSTRAINT outbox_jobs_status_check
            CHECK (status IN ('pending', 'running', 'done', 'dead'))");
        DB::statement("CREATE INDEX outbox_jobs_due_idx ON outbox_jobs (run_after) WHERE status = 'pending'");
        DB::statement("CREATE INDEX outbox_jobs_running_idx ON outbox_jobs (locked_at) WHERE status = 'running'");

        DB::unprepared(<<<'SQL'
            CREATE OR REPLACE FUNCTION outbox_jobs_notify() RETURNS trigger AS $$
            BEGIN
                PERFORM pg_notify('outbox_jobs', NEW.id::text);
                RETURN NEW;
            END;
            $$ LANGUAGE plpgsql;

            CREATE TRIGGER outbox_jobs_notify_trg
                AFTER INSERT ON outbox_jobs
                FOR EACH ROW EXECUTE FUNCTION outbox_jobs_notify();
        SQL);
    }

    public function down(): void
    {
        DB::unprepared('DROP TRIGGER IF EXISTS outbox_jobs_notify_trg ON outbox_jobs; DROP FUNCTION IF EXISTS outbox_jobs_notify();');
        Schema::dropIfExists('outbox_jobs');
    }
};
