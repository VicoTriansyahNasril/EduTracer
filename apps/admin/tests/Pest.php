<?php

use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

pest()->extend(TestCase::class)
    ->use(RefreshDatabase::class)
    ->in('Feature');

require_once __DIR__.'/Support/attendance.php';
require_once __DIR__.'/Support/assignments.php';
require_once __DIR__.'/Support/grades.php';
require_once __DIR__.'/Support/guardians.php';
