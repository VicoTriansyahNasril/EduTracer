<?php

namespace App\Enums;

/** Must match the CHECK constraint on school_memberships.role and domain::SchoolRole in Rust. */
enum SchoolRole: string
{
    case SchoolAdmin = 'school_admin';
    case Teacher = 'teacher';
    case Student = 'student';
    case Parent = 'parent';
}
