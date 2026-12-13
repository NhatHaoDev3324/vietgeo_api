#!/bin/sh
set -eu

urlencode() {
    printf '%s' "$1" | od -An -v -tx1 | tr -d ' \n' | sed 's/../%&/g'
}

if [ -n "${DB_PASSWORD_FILE:-}" ]; then
    if [ -n "${DATABASE_URL:-}" ]; then
        printf '%s\n' 'Set DATABASE_URL or DB_PASSWORD_FILE, not both.' >&2
        exit 1
    fi
    : "${DB_USER:?DB_USER is required}"
    : "${DB_NAME:?DB_NAME is required}"
    password=$(cat "$DB_PASSWORD_FILE")
    if [ -z "$password" ]; then
        printf '%s\n' 'The database password file must not be empty.' >&2
        exit 1
    fi
    DATABASE_URL="postgresql://$(urlencode "$DB_USER"):$(urlencode "$password")@${DB_HOST:-db}:${DB_PORT:-5432}/$(urlencode "$DB_NAME")"
    export DATABASE_URL
    unset password
fi

if [ -z "${DATABASE_URL:-}" ]; then
    printf '%s\n' 'DATABASE_URL or DB_PASSWORD_FILE is required.' >&2
    exit 1
fi

exec "$@"
