ALTER TABLE supplier_sources
    ALTER COLUMN sync_interval_minutes SET DEFAULT 60;

UPDATE supplier_sources
SET sync_interval_minutes = 60
WHERE provider IN ('dummyjson', 'fakestore')
  AND sync_interval_minutes IS NULL;

ALTER TABLE supplier_sources
    ADD COLUMN credential_username TEXT,
    ADD COLUMN credential_token_ciphertext BYTEA;
