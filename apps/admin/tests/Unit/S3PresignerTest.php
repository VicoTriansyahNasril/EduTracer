<?php

use App\Storage\S3Presigner;

/*
 * The PHP presigner must produce exactly what services/objstore (Rust)
 * produces for the same inputs (vector shared with
 * objstore::s3::tests::get_url_matches_the_shared_vector).
 */

function presigner(string $endpoint = 'http://localhost:9100'): S3Presigner
{
    return new S3Presigner($endpoint, 'us-east-1', 'edutracer', 'change-me-access', 'change-me-secret');
}

it('matches the shared sigv4 vector', function () {
    $url = presigner()->presignGet(
        's1/report_card/c1/v1.pdf',
        'rapot-sari-ganjil.pdf',
        900,
        new DateTimeImmutable('2026-12-17T08:30:00Z'),
    );

    expect($url)->toBe('http://localhost:9100/edutracer/s1/report_card/c1/v1.pdf'
        .'?X-Amz-Algorithm=AWS4-HMAC-SHA256'
        .'&X-Amz-Credential=change-me-access%2F20261217%2Fus-east-1%2Fs3%2Faws4_request'
        .'&X-Amz-Date=20261217T083000Z&X-Amz-Expires=900&X-Amz-SignedHeaders=host'
        .'&response-content-disposition=attachment%3B%20filename%3D%22rapot-sari-ganjil.pdf%22%3B%20filename%2A%3DUTF-8%27%27rapot-sari-ganjil.pdf'
        .'&X-Amz-Signature=483dfe24b46514c475727e243328af846306cc492c34d3bca0694f2c393e1ba3');
});

it('drops default ports, keeps path prefixes and clamps the ttl', function () {
    $url = presigner('https://s3.example.test:443/base/')->presignGet('k', 'a.pdf', 30 * 86400);

    expect($url)->toStartWith('https://s3.example.test/base/edutracer/k?')
        ->and($url)->toContain('X-Amz-Expires=604800');
});

it('encodes like sigv4 and keeps utf-8 names', function () {
    expect(S3Presigner::uriEncode('a b/c~d_e.f-g', false))->toBe('a%20b/c~d_e.f-g')
        ->and(S3Presigner::uriEncode('é+=&', true))->toBe('%C3%A9%2B%3D%26')
        ->and(S3Presigner::contentDisposition('Laporan "Akhir" é.pdf'))
        ->toBe("attachment; filename=\"Laporan _Akhir_ _.pdf\"; filename*=UTF-8''Laporan%20%22Akhir%22%20%C3%A9.pdf");
});

it('never exposes the secret key', function () {
    $p = presigner();
    $url = $p->presignGet('k', 'a.pdf', 60);

    expect($url)->not->toContain('change-me-secret')
        ->and(print_r($p, true))->not->toContain('change-me-secret')
        ->and(var_export($p->__debugInfo(), true))->not->toContain('change-me-secret');
});

it('rejects bad endpoints and missing settings', function (string $endpoint, string $secret) {
    new S3Presigner($endpoint, 'us-east-1', 'b', 'a', $secret);
})->with([
    ['localhost:9100', 's'],
    ['ftp://x', 's'],
    ['http://', 's'],
    ['http://x', ' '],
])->throws(InvalidArgumentException::class);
