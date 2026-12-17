<?php

use Illuminate\Support\Facades\Route;

// The admin app only serves the Filament panels; mobile traffic goes to services/api.
Route::redirect('/', '/admin');
