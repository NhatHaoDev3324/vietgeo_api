#!/bin/sh
set -eu

image=${1:?Pass the Docker Hub image digest}
if ! printf '%s\n' "$image" | grep -Eq '^docker\.io/[a-z0-9_-]+/[a-z0-9._-]+@sha256:[a-f0-9]{64}$'; then
    printf '%s\n' 'Expected an immutable Docker Hub image reference.' >&2
    exit 1
fi
export VIETGEO_IMAGE="$image"
unset DATABASE_URL MIGRATION_DATABASE_URL

services=$(docker compose --env-file .env -f docker-compose.yml config --services)
for service in api migrate; do
    if ! printf '%s\n' "$services" | grep -Fxq "$service"; then
        printf 'Missing service %s in docker-compose.yml.\n' "$service" >&2
        exit 1
    fi
done

override=$(mktemp)
trap 'rm -f "$override"' EXIT
printf 'services:\n  api:\n    image: %s\n  migrate:\n    image: %s\n' "$image" "$image" > "$override"

compose() {
    docker compose --env-file .env -f docker-compose.yml -f "$override" "$@"
}

compose pull api migrate
compose run --rm --no-deps --pull never --entrypoint vietgeo-entrypoint migrate migrate_database migrations
compose up -d --no-deps --no-build --pull never --wait --wait-timeout 120 api
compose ps api
