ALTER TABLE supplier_sync_runs
    ADD COLUMN attempt_count INTEGER NOT NULL DEFAULT 1
        CHECK (attempt_count BETWEEN 1 AND 3),
    ADD COLUMN lease_expires_at TIMESTAMPTZ,
    ADD COLUMN created_count INTEGER,
    ADD COLUMN updated_count INTEGER,
    ADD COLUMN unchanged_count INTEGER;

UPDATE supplier_sync_runs
SET lease_expires_at = started_at + INTERVAL '5 minutes'
WHERE status = 'running';

ALTER TABLE supplier_sync_runs
    ADD CONSTRAINT supplier_sync_runs_lease_state_check
    CHECK (
        (status = 'running' AND lease_expires_at IS NOT NULL AND finished_at IS NULL)
        OR
        (status <> 'running' AND lease_expires_at IS NULL AND finished_at IS NOT NULL)
    );

CREATE INDEX supplier_sync_runs_latest_source_idx
    ON supplier_sync_runs(source_id, started_at DESC, id DESC);

CREATE INDEX supplier_sync_runs_expired_lease_idx
    ON supplier_sync_runs(lease_expires_at)
    WHERE status = 'running';
