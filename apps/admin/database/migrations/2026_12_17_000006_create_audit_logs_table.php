<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * Who changed what in the admin panels. Written by App\Observers\AuditObserver.
 * Not granted to app_api; RLS enabled so a future grant cannot leak other schools.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('audit_logs', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->nullable()->constrained()->nullOnDelete();
            $table->foreignUuid('actor_id')->nullable()->constrained('users')->nullOnDelete();
            $table->string('action', 64);
            $table->string('subject_type', 128);
            $table->uuid('subject_id')->nullable();
            $table->jsonb('changes')->default('{}');
            $table->ipAddress('ip')->nullable();
            $table->timestampTz('created_at')->useCurrent();

            $table->index(['subject_type', 'subject_id']);
        });

        DB::statement('CREATE INDEX audit_logs_school_created_idx ON audit_logs (school_id, created_at DESC)');
        DB::statement('ALTER TABLE audit_logs ENABLE ROW LEVEL SECURITY');
    }

    public function down(): void
    {
        Schema::dropIfExists('audit_logs');
    }
};
