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

# Print a fresh Laravel APP_KEY to paste into .env
gen-key:
    @echo "base64:$(openssl rand -base64 32)"

# Run every test suite (needs `just up` for database-backed tests)
test: test-rust test-admin test-mobile

test-rust:
    cd services && cargo test --workspace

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
