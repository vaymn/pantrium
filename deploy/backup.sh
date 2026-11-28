#!/usr/bin/env bash
# Daily PostgreSQL dump (custom format), keeping the last 14. Run by pantrium-backup.timer.
# Dumps contain password hashes and the food diary: owner-only permissions.
set -euo pipefail
umask 077
dir=/var/backups/pantrium
pg_dump -Fc --dbname="$DATABASE_URL" -f "$dir/pantrium-$(date +%F).dump"
ls -1t "$dir"/pantrium-*.dump | tail -n +15 | xargs -r rm --
