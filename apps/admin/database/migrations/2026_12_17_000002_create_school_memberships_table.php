<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 * A user can belong to several schools, with one or more roles in each.
 * Row-Level Security policies keyed on school_id are added in M1.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::create('school_memberships', function (Blueprint $table) {
            $table->uuid('id')->primary()->default(DB::raw('uuidv7()'));
            $table->foreignUuid('school_id')->constrained()->cascadeOnDelete();
            $table->foreignUuid('user_id')->constrained()->cascadeOnDelete();
            $table->string('role', 32);
            $table->string('status', 16)->default('active');
            $table->timestampsTz();

            $table->unique(['school_id', 'user_id', 'role']);
            $table->index('user_id');
        });

        DB::statement("ALTER TABLE school_memberships ADD CONSTRAINT school_memberships_role_check
            CHECK (role IN ('school_admin', 'teacher', 'student', 'parent'))");
        DB::statement("ALTER TABLE school_memberships ADD CONSTRAINT school_memberships_status_check
            CHECK (status IN ('active', 'invited', 'suspended'))");
    }

    public function down(): void
    {
        Schema::dropIfExists('school_memberships');
    }
};
