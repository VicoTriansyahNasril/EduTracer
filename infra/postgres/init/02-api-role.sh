#!/bin/sh
# Creates the roles used by services/api. Idempotent: runs on first container
# start (docker-entrypoint-initdb.d) and via `just db-roles` on existing volumes.
#   app_api        NOLOGIN group role; migrations grant to it and RLS policies target it.
#   edutracer_api  LOGIN role used by the API process; member of app_api; never owns tables.
set -eu
: "${API_DB_PASSWORD:?API_DB_PASSWORD must be set}"
API_DB_USER="${API_DB_USER:-edutracer_api}"

psql -v ON_ERROR_STOP=1 \
  --username "${POSTGRES_USER}" --dbname "${POSTGRES_DB:-postgres}" \
  -v api_user="${API_DB_USER}" -v api_password="${API_DB_PASSWORD}" <<'SQL'
SELECT 'CREATE ROLE app_api NOLOGIN'
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'app_api') \gexec
SELECT format('CREATE ROLE %I LOGIN', :'api_user')
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = :'api_user') \gexec
ALTER ROLE :"api_user" WITH LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD :'api_password';
GRANT app_api TO :"api_user";
SQL
