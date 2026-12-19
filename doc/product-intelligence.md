# Supplier Intelligence: product change history

## What is available

The catalog records price and availability observations for each supplier
product. In this context, a product means one stable supplier listing identified
by `(source_id, external_id)`; identical or equivalent products from different
suppliers are not automatically matched.

Each product gets an initial observation. Later observations are created only
when its price, currency, or stock changes. Unknown stock remains `null`, so a
change between unknown and a known quantity is retained as a meaningful change.

The product catalog displays a history action for each row. The history view
shows the initial baseline and subsequent before/after values with timestamps.
The API is:

```text
GET /api/v1/products/{product_id}/history?limit=50
```

The optional limit is from 1 to 100. The endpoint requires the existing
`catalog:read` permission, just like catalog reads.

## Storage and migration behavior

Observations are stored in `supplier_product_changes`. A PostgreSQL trigger
records initial inserts and price/currency/stock changes in the same transaction
as the product write. This keeps history consistent with catalog upserts,
including writes from future persistence paths.

Migration `0009_product_change_history.sql` creates a baseline observation for
each product already in the catalog, using its current values and `updated_at`.
Changes before that migration cannot be reconstructed; a baseline is not a
claim that the product was first seen at that time.

There is currently no retention policy. The history table grows as observed
changes are recorded and is deleted with its product.

## Boundaries and next steps

This is the first Supplier Intelligence capability, not a complete supplier
profitability or product-matching system. The application does not currently:

- Match equivalent listings across suppliers.
- Calculate commercial margins or recommend a supplier by profitability.
- Send change alerts.
- Import CSV, Excel, XML, or PDF catalogs.
- Publish products to ecommerce platforms.

Cross-supplier comparison should follow product identity/matching rules and
consistent currency and cost inputs. Margin calculations should not treat the
lowest supplier price as profitability without shipping, fees, tax, and other
commercial costs.
