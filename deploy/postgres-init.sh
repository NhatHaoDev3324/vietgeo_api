#!/bin/sh
set -e

if [ "${1:-}" = "start" ]; then
    shift
    : "${POSTGRES_API_PASSWORD_FILE:?POSTGRES_API_PASSWORD_FILE is required}"
    VIETGEO_API_PASSWORD=$(cat "$POSTGRES_API_PASSWORD_FILE")
    if [ -z "$VIETGEO_API_PASSWORD" ]; then
        printf '%s\n' 'The API database password file must not be empty.' >&2
        exit 1
    fi
    export VIETGEO_API_PASSWORD
    exec /usr/local/bin/docker-entrypoint.sh "$@"
fi

: "${VIETGEO_API_PASSWORD:?The API bootstrap password is required}"
psql --no-psqlrc --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" --set=ON_ERROR_STOP=1 <<'SQL'
\getenv api_password VIETGEO_API_PASSWORD
\getenv owner POSTGRES_USER
\getenv db POSTGRES_DB
CREATE ROLE vietgeo_api LOGIN PASSWORD :'api_password';
GRANT CONNECT ON DATABASE :"db" TO vietgeo_api;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO vietgeo_api;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA public GRANT SELECT ON TABLES TO vietgeo_api;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO vietgeo_api;
SQL
unset VIETGEO_API_PASSWORD
