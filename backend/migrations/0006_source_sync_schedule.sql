ALTER TABLE supplier_sources
    ADD COLUMN sync_interval_minutes INTEGER;

ALTER TABLE supplier_sources
    ADD CONSTRAINT supplier_sources_sync_interval_check
    CHECK (sync_interval_minutes IS NULL OR sync_interval_minutes IN (60, 360, 720, 1440));

CREATE UNIQUE INDEX supplier_sync_runs_one_running_source_idx
    ON supplier_sync_runs(source_id)
    WHERE status = 'running';
