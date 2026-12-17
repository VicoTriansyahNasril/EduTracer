# EduTracer task runner. `just` lists recipes.
# Loads the repo-root .env (copy from .env.example) into the environment.
set dotenv-load := true

compose := "docker compose -f infra/docker-compose.yml"
admin_run := compose + " run --rm --no-deps admin"

default:
    @just --list

# Start infrastructure + admin (Postgres, Redis, S3, Mailpit, Laravel)
up:
    {{compose}} up -d --build

# Start everything including the Rust api and worker containers
up-full:
    {{compose}} --profile full up -d --build

# Stop all containers (data volumes are kept)
down:
    {{compose}} --profile full down

# Follow logs (optionally for one service: just logs admin)
logs *service:
    {{compose}} --profile full logs -f {{service}}

# Run the API natively with hot reload-free cargo run (needs `just up`)
dev-api:
    cd services && cargo run -p api

# Run the worker natively (needs `just up`)
dev-worker:
    cd services && cargo run -p worker

# Shell into the running admin container (artisan, composer)
dev-admin:
    {{compose}} exec admin sh

# Run the Flutter app (pass a device: just dev-mobile -d emulator-5554)
dev-mobile *args:
    cd apps/mobile && flutter run --dart-define=API_BASE_URL=${API_BASE_URL:-http://localhost:8100} {{args}}

# Create the attachments bucket in the local S3 (RustFS) once (needs `just up`)
s3-bucket:
    curl -fsS -X PUT --aws-sigv4 "aws:amz:${S3_REGION:-us-east-1}:s3" \
      --user "${S3_ACCESS_KEY:-edutracer}:${S3_SECRET_KEY}" \
      "${S3_PUBLIC_ENDPOINT:-http://localhost:9100}/${S3_BUCKET:-edutracer}" && echo "bucket ${S3_BUCKET:-edutracer} ready"

# Print a fresh Laravel APP_KEY to paste into .env
gen-key:
    @echo "base64:$(openssl rand -base64 32)"

# Run every test suite (needs `just up` for database-backed tests)
test: test-rust test-admin test-mobile

# Rust tests use edutracer_rust_test (migrated by Laravel) as owner and as the API role.
test-rust: migrate-rust-test
    cd services && \
      TEST_DATABASE_URL=postgres://${POSTGRES_USER:-edutracer}:${POSTGRES_PASSWORD}@localhost:55432/edutracer_rust_test \
      TEST_API_DATABASE_URL=postgres://edutracer_api:${API_DB_PASSWORD}@localhost:55432/edutracer_rust_test \
      TEST_REDIS_URL=redis://localhost:56379/15 \
      cargo test --workspace

# Create the API database roles and test databases on an existing volume (idempotent)
db-roles:
    {{compose}} exec -T -e API_DB_PASSWORD postgres sh /docker-entrypoint-initdb.d/02-api-role.sh
    {{compose}} exec -T postgres sh -c 'psql -U "$POSTGRES_USER" -d "$POSTGRES_DB" -tc "SELECT 1 FROM pg_database WHERE datname = '"'"'edutracer_rust_test'"'"'" | grep -q 1 || createdb -U "$POSTGRES_USER" edutracer_rust_test'

# Apply the Laravel migrations to the Rust test database
migrate-rust-test:
    {{compose}} exec -T -e DB_DATABASE=edutracer_rust_test admin php artisan migrate:fresh --force --no-interaction

# Print a fresh ES256 key pair for JWT_PRIVATE_KEY / JWT_PUBLIC_KEY (newlines escaped)
gen-jwt-keys:
    #!/usr/bin/env sh
    set -eu
    key=$(openssl ecparam -name prime256v1 -genkey -noout | openssl pkcs8 -topk8 -nocrypt)
    pub=$(printf '%s\n' "$key" | openssl ec -pubout 2>/dev/null)
    printf 'JWT_PRIVATE_KEY="%s"\n' "$(printf '%s' "$key" | awk '{printf "%s\\n", $0}')"
    printf 'JWT_PUBLIC_KEY="%s"\n' "$(printf '%s' "$pub" | awk '{printf "%s\\n", $0}')"

test-admin:
    {{compose}} exec -e DB_DATABASE=edutracer_test admin php artisan test

test-mobile:
    cd apps/mobile && flutter test

# Format all code
fmt:
    cd services && cargo fmt --all
    {{compose}} exec admin vendor/bin/pint
    cd apps/mobile && dart format lib test

# Lint all code (warnings are errors)
lint:
    cd services && cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
    {{compose}} exec admin vendor/bin/pint --test
    cd apps/mobile && flutter analyze

# Regenerate contracts/openapi.json from the Rust API
gen-api:
    cd services && cargo run -q -p api --bin export-openapi > ../contracts/openapi.json

# Seed the load-test school (local/staging only): just seed-load <password> [slug]
seed-load password slug="uji-beban":
    {{compose}} exec admin php artisan edutracer:seed-load --slug={{slug}} --password={{password}}

# k6 morning-peak scenario against a running API (never production):
# just load-test <password> [base-url] [slug]
load-test password base="http://host.docker.internal:8100" slug="uji-beban":
    docker run --rm -i -v "$PWD/loadtest:/scripts:ro" \
      -e BASE_URL={{base}} -e SLUG={{slug}} -e PASSWORD={{password}} \
      grafana/k6 run /scripts/pagi.js
