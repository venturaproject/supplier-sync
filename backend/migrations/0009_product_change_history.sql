CREATE TABLE supplier_product_changes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id UUID NOT NULL REFERENCES supplier_products(id) ON DELETE CASCADE,
    is_initial BOOLEAN NOT NULL DEFAULT FALSE,
    previous_price_minor BIGINT,
    price_minor BIGINT NOT NULL CHECK (price_minor >= 0),
    previous_currency TEXT,
    currency TEXT NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    previous_stock INTEGER CHECK (previous_stock IS NULL OR previous_stock >= 0),
    stock INTEGER CHECK (stock IS NULL OR stock >= 0),
    changed_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX supplier_product_changes_product_time_idx
    ON supplier_product_changes(product_id, changed_at DESC, id DESC);

-- Existing products get a baseline; their older price and availability history
-- cannot be reconstructed before this migration.
INSERT INTO supplier_product_changes(
    product_id, is_initial, price_minor, currency, stock, changed_at
)
SELECT id, TRUE, price_minor, currency, stock, updated_at
FROM supplier_products;

CREATE FUNCTION record_supplier_product_change() RETURNS TRIGGER AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        INSERT INTO supplier_product_changes(
            product_id, is_initial, price_minor, currency, stock
        )
        VALUES (
            NEW.id, TRUE, NEW.price_minor, NEW.currency, NEW.stock
        );
    ELSIF NEW.price_minor IS DISTINCT FROM OLD.price_minor
       OR NEW.currency IS DISTINCT FROM OLD.currency
       OR NEW.stock IS DISTINCT FROM OLD.stock THEN
        INSERT INTO supplier_product_changes(
            product_id,
            previous_price_minor,
            price_minor,
            previous_currency,
            currency,
            previous_stock,
            stock
        )
        VALUES (
            NEW.id,
            OLD.price_minor,
            NEW.price_minor,
            OLD.currency,
            NEW.currency,
            OLD.stock,
            NEW.stock
        );
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER supplier_products_record_change
AFTER INSERT OR UPDATE ON supplier_products
FOR EACH ROW EXECUTE FUNCTION record_supplier_product_change();
