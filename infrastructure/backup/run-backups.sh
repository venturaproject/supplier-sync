#!/bin/sh
set -eu

: "${PGHOST:=postgres}"
: "${PGPORT:=5432}"
: "${PGDATABASE:?PGDATABASE must be set}"
: "${PGUSER:?PGUSER must be set}"
: "${PGPASSWORD:?PGPASSWORD must be set}"
: "${BACKUP_RETENTION_DAYS:=30}"
: "${BACKUP_INTERVAL_HOURS:=24}"
: "${BACKUP_ONCE:=0}"
export PGHOST PGPORT PGDATABASE PGUSER PGPASSWORD

case "$BACKUP_RETENTION_DAYS" in
  ''|*[!0-9]*) echo "BACKUP_RETENTION_DAYS must be a positive integer." >&2; exit 2 ;;
esac
case "$BACKUP_INTERVAL_HOURS" in
  ''|*[!0-9]*) echo "BACKUP_INTERVAL_HOURS must be a positive integer." >&2; exit 2 ;;
esac
if [ "$BACKUP_RETENTION_DAYS" -lt 1 ] || [ "$BACKUP_INTERVAL_HOURS" -lt 1 ]; then
  echo "Backup retention and interval must be at least one." >&2
  exit 2
fi
case "$BACKUP_ONCE" in
  0|1) ;;
  *) echo "BACKUP_ONCE must be 0 or 1." >&2; exit 2 ;;
esac

backup_dir=/backups
umask 077
mkdir -p "$backup_dir"

create_backup() {
  timestamp="$(date -u +%Y%m%dT%H%M%SZ)"
  base="$backup_dir/${PGDATABASE}_${timestamp}"
  while [ -e "${base}.dump" ] || [ -e "${base}.sha256" ]; do
    sleep 1
    timestamp="$(date -u +%Y%m%dT%H%M%SZ)"
    base="$backup_dir/${PGDATABASE}_${timestamp}"
  done
  tmp_dump="${base}.dump.tmp"
  tmp_checksum="${base}.sha256.tmp"
cleanup() {
  rm -f "$tmp_dump" "$tmp_checksum"
  if [ "${verification_created:-0}" -eq 1 ]; then
    dropdb --if-exists --maintenance-db="$PGDATABASE" "$verification_db" >/dev/null || true
    verification_created=0
  fi
}

verify_restore() {
  verification_db="supplier_sync_backup_check_$(date -u +%Y%m%d%H%M%S)_$$"
  verification_created=0
  createdb --maintenance-db="$PGDATABASE" "$verification_db" || {
    echo "Could not create a disposable database for restore verification." >&2
    return 1
  }
  verification_created=1
  pg_restore \
    --exit-on-error \
    --no-owner \
    --no-acl \
    --dbname="$verification_db" \
    "$tmp_dump" || {
      echo "Restore verification failed; refusing to publish this backup." >&2
      return 1
    }
  table_count="$(psql -X -A -t --dbname="$verification_db" \
    -c "SELECT count(*) FROM information_schema.tables WHERE table_schema='public' AND table_type='BASE TABLE'")" || return 1
  migration_count="$(psql -X -A -t --dbname="$verification_db" \
    -c "SELECT count(*) FROM _sqlx_migrations")" || return 1
  case "$table_count:$migration_count" in
    *[!0-9:]*|:*|*:)
      echo "Restore verification returned invalid application table counts." >&2
      return 1
      ;;
  esac
  if [ "$table_count" -lt 1 ] || [ "$migration_count" -lt 1 ]; then
    echo "Restore verification found no application tables or migration records." >&2
    return 1
  fi
  dropdb --if-exists --maintenance-db="$PGDATABASE" "$verification_db" || return 1
  verification_created=0
  echo "Restore verification passed (tables: $table_count, migrations: $migration_count)."
}

trap cleanup EXIT HUP INT TERM
  trap cleanup EXIT HUP INT TERM

  echo "Starting PostgreSQL backup for ${PGDATABASE} at ${timestamp}."
  pg_dump \
    --format=custom \
    --no-owner \
    --no-acl \
    --file="$tmp_dump" || {
      echo "pg_dump failed; the previous backups were left untouched." >&2
      cleanup
      trap - EXIT HUP INT TERM
      return 1
    }
  if [ ! -s "$tmp_dump" ]; then
    echo "PostgreSQL produced an empty backup; refusing to publish it." >&2
    cleanup
    trap - EXIT HUP INT TERM
    return 1
  fi
  pg_restore --list "$tmp_dump" >/dev/null || {
    echo "Backup archive validation failed; refusing to publish it." >&2
    cleanup
    trap - EXIT HUP INT TERM
    return 1
  }
  verify_restore || {
    cleanup
    trap - EXIT HUP INT TERM
    return 1
  }

  checksum_line="$(sha256sum "$tmp_dump")" || {
    cleanup
    trap - EXIT HUP INT TERM
    return 1
  }
  digest="${checksum_line%% *}"
  printf '%s  %s.dump\n' "$digest" "$(basename "$base")" > "$tmp_checksum" || {
    cleanup
    trap - EXIT HUP INT TERM
    return 1
  }
  mv "$tmp_dump" "${base}.dump" || {
    cleanup
    trap - EXIT HUP INT TERM
    return 1
  }
  mv "$tmp_checksum" "${base}.sha256" || {
    rm -f "${base}.dump"
    cleanup
    trap - EXIT HUP INT TERM
    return 1
  }
  chmod 600 "${base}.dump" "${base}.sha256" || {
    rm -f "${base}.dump" "${base}.sha256"
    cleanup
    trap - EXIT HUP INT TERM
    return 1
  }
  trap - EXIT HUP INT TERM

  for old_dump in "$backup_dir"/"${PGDATABASE}"_*.dump; do
    [ -f "$old_dump" ] || continue
    if find "$old_dump" -mtime "+$BACKUP_RETENTION_DAYS" -print | grep -q .; then
      rm -f "$old_dump" "${old_dump%.dump}.sha256"
      echo "Removed expired backup: $(basename "$old_dump")"
    fi
  done
  echo "Backup and checksum created: $(basename "${base}.dump")"
}

interval_seconds=$((BACKUP_INTERVAL_HOURS * 3600))
if [ "$BACKUP_ONCE" -eq 1 ]; then
  create_backup
  exit $?
fi
while :; do
  if create_backup; then
    sleep "$interval_seconds"
  else
    echo "Backup failed; retrying in one hour." >&2
    sleep 3600
  fi
done
