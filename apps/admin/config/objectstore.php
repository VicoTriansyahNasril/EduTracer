<?php

/*
 * S3-compatible object storage, used by the panel only to presign downloads
 * of report card PDFs (the API and worker read the same variables). Without
 * S3_ENDPOINT the download action is hidden. Never commit real keys.
 */
return [
    // Endpoint the admin's browser reaches (signed into the URL).
    'endpoint' => env('S3_PUBLIC_ENDPOINT', env('S3_ENDPOINT')),
    'region' => env('S3_REGION', 'us-east-1'),
    'bucket' => env('S3_BUCKET', 'edutracer'),
    'access_key' => env('S3_ACCESS_KEY'),
    'secret_key' => env('S3_SECRET_KEY'),
    'url_ttl' => (int) env('UPLOAD_URL_TTL_SECS', 900),
];
