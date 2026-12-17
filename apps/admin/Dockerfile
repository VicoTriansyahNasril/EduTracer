# syntax=docker/dockerfile:1
# Laravel 13 + Filament 5 on FrankenPHP (PHP 8.5)
FROM dunglas/frankenphp:1-php8.5-alpine AS base
RUN install-php-extensions pdo_pgsql pgsql intl zip bcmath opcache pcntl redis exif gd
COPY --from=composer:2 /usr/bin/composer /usr/bin/composer
ENV COMPOSER_ALLOW_SUPERUSER=1 \
    SERVER_NAME=":8080"
WORKDIR /app

FROM base AS dev
# Source is bind-mounted in docker compose; dependencies installed on start.
# Overridden by infra/docker-compose.yml (installs deps, migrates, seeds, serves).
CMD ["frankenphp", "php-server", "--listen", ":8080", "--root", "public/"]

FROM base AS prod
COPY composer.json composer.lock ./
RUN composer install --no-dev --no-interaction --no-scripts --prefer-dist --optimize-autoloader
COPY . .
RUN composer dump-autoload --optimize --no-dev \
 && php artisan filament:assets \
 && chown -R www-data:www-data storage bootstrap/cache
ENV APP_ENV=production APP_DEBUG=false
CMD ["php", "artisan", "octane:frankenphp", "--host=0.0.0.0", "--port=8080"]
