<?php

namespace Database\Factories;

use App\Models\School;
use Illuminate\Database\Eloquent\Factories\Factory;
use Illuminate\Support\Str;

/** @extends Factory<School> */
class SchoolFactory extends Factory
{
    public function definition(): array
    {
        $name = 'SMA '.fake()->unique()->city();

        return [
            'name' => $name,
            'slug' => Str::slug($name),
            'timezone' => 'Asia/Jakarta',
        ];
    }
}
