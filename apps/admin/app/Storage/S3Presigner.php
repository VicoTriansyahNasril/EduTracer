<?php

namespace App\Storage;

use DateTimeImmutable;
use DateTimeInterface;
use DateTimeZone;
use InvalidArgumentException;
use SensitiveParameter;

/**
 * AWS Signature Version 4 query-string presigning of GET requests for
 * S3-compatible stores (path-style), mirroring services/objstore (Rust) so
 * the panel can hand out download links without the AWS SDK. Only URLs are
 * produced; the panel never talks to the store. The secret key is never
 * part of the output or of debug dumps.
 */
final class S3Presigner
{
    /** Longest validity S3 accepts (7 days). */
    public const MAX_TTL = 7 * 86400;

    private string $origin;

    private string $host;

    private string $prefix;

    public function __construct(
        string $endpoint,
        private string $region,
        private string $bucket,
        private string $accessKey,
        #[SensitiveParameter] private string $secretKey,
    ) {
        $endpoint = rtrim(trim($endpoint), '/');
        if (! preg_match('#^(https?)://([^/]+)(/.*)?$#', $endpoint, $m)) {
            throw new InvalidArgumentException('S3 endpoint must start with http:// or https:// and name a host');
        }
        [$scheme, $authority, $prefix] = [$m[1], $m[2], $m[3] ?? ''];
        $host = $authority;
        if (($scheme === 'http' && str_ends_with($authority, ':80')) || ($scheme === 'https' && str_ends_with($authority, ':443'))) {
            $host = substr($authority, 0, strrpos($authority, ':'));
        }
        foreach (['bucket' => $bucket, 'region' => $region, 'access key' => $accessKey, 'secret key' => $secretKey] as $name => $value) {
            if (trim($value) === '') {
                throw new InvalidArgumentException("S3 {$name} is required");
            }
        }
        $this->origin = "{$scheme}://{$host}";
        $this->host = $host;
        $this->prefix = rtrim($prefix, '/');
    }

    /** From config/objectstore.php; null when storage is not configured. */
    public static function fromConfig(): ?self
    {
        $c = config('objectstore');
        if (blank($c['endpoint'] ?? null) || blank($c['access_key'] ?? null) || blank($c['secret_key'] ?? null)) {
            return null;
        }

        return new self($c['endpoint'], $c['region'], $c['bucket'], $c['access_key'], $c['secret_key']);
    }

    /** Presigned GET of $key, saved by browsers as $filename. */
    public function presignGet(string $key, string $filename, int $ttl, ?DateTimeInterface $now = null): string
    {
        $now = DateTimeImmutable::createFromInterface($now ?? new DateTimeImmutable)->setTimezone(new DateTimeZone('UTC'));
        $ttl = max(1, min($ttl, self::MAX_TTL));
        $amzDate = $now->format('Ymd\THis\Z');
        $date = $now->format('Ymd');
        $scope = "{$date}/{$this->region}/s3/aws4_request";

        $params = [
            'response-content-disposition' => self::contentDisposition($filename),
            'X-Amz-Algorithm' => 'AWS4-HMAC-SHA256',
            'X-Amz-Credential' => "{$this->accessKey}/{$scope}",
            'X-Amz-Date' => $amzDate,
            'X-Amz-Expires' => (string) $ttl,
            'X-Amz-SignedHeaders' => 'host',
        ];
        $encoded = [];
        foreach ($params as $k => $v) {
            $encoded[] = [self::uriEncode($k, true), self::uriEncode($v, true)];
        }
        sort($encoded);
        $query = implode('&', array_map(fn ($kv) => "{$kv[0]}={$kv[1]}", $encoded));
        $path = $this->prefix.'/'.self::uriEncode($this->bucket, true).'/'.self::uriEncode($key, false);

        $canonical = "GET\n{$path}\n{$query}\nhost:{$this->host}\n\nhost\nUNSIGNED-PAYLOAD";
        $toSign = "AWS4-HMAC-SHA256\n{$amzDate}\n{$scope}\n".hash('sha256', $canonical);
        $key = hash_hmac('sha256', $date, 'AWS4'.$this->secretKey, true);
        $key = hash_hmac('sha256', $this->region, $key, true);
        $key = hash_hmac('sha256', 's3', $key, true);
        $key = hash_hmac('sha256', 'aws4_request', $key, true);
        $signature = hash_hmac('sha256', $toSign, $key);

        return "{$this->origin}{$path}?{$query}&X-Amz-Signature={$signature}";
    }

    /** RFC 3986 encoding as SigV4 requires; `/` kept unless $encodeSlash. */
    public static function uriEncode(string $s, bool $encodeSlash): string
    {
        $out = '';
        foreach (str_split($s) as $c) {
            if (ctype_alnum($c) || in_array($c, ['-', '_', '.', '~'], true) || ($c === '/' && ! $encodeSlash)) {
                $out .= $c;
            } elseif ($c !== '') {
                $out .= sprintf('%%%02X', ord($c));
            }
        }

        return $out;
    }

    /** `attachment` disposition with the UTF-8 name and an ASCII fallback (RFC 6266). */
    public static function contentDisposition(string $filename): string
    {
        $ascii = '';
        foreach (mb_str_split($filename) as $c) {
            $printable = strlen($c) === 1 && ord($c) > 32 && ord($c) < 127 && $c !== '"' && $c !== '\\';
            $ascii .= ($printable || $c === ' ') ? $c : '_';
        }

        return "attachment; filename=\"{$ascii}\"; filename*=UTF-8''".self::uriEncode($filename, true);
    }

    public function __debugInfo(): array
    {
        return ['origin' => $this->origin, 'bucket' => $this->bucket, 'region' => $this->region, 'secret_key' => '<redacted>'];
    }
}
