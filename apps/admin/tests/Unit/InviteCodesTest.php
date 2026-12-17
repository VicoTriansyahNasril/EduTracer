<?php

use App\Guardians\InviteCodes;

it('normalizes, formats and hashes codes', function () {
    expect(InviteCodes::normalize(' abcd-2345 '))->toBe('ABCD2345')
        ->and(InviteCodes::format('abcd2345'))->toBe('ABCD-2345')
        ->and(InviteCodes::hash('abcd-2345'))->toBe(hash('sha256', 'ABCD2345'))
        ->and(InviteCodes::hash('ABCD 2345'))->toBe(InviteCodes::hash('abcd2345'));
});
