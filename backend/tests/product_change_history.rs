use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct ProductChangeRow {
    product_id: Uuid,
    is_initial: bool,
    previous_price_minor: Option<i64>,
    price_minor: i64,
    previous_currency: Option<String>,
    currency: String,
    previous_stock: Option<i32>,
    stock: Option<i32>,
}

#[tokio::test]
async fn migration_tracks_baselines_and_only_price_or_stock_changes() -> anyhow::Result<()> {
    let Ok(database_url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("skipping PostgreSQL history test: TEST_DATABASE_URL is not set");
        return Ok(());
    };
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await?;
    let mut transaction = pool.begin().await?;
    let schema = format!("product_history_test_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE SCHEMA \"{schema}\""))
        .execute(&mut *transaction)
        .await?;
    sqlx::query(&format!("SET LOCAL search_path TO \"{schema}\", public"))
        .execute(&mut *transaction)
        .await?;
    sqlx::query(
        "CREATE TABLE supplier_products (
            id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
            price_minor BIGINT NOT NULL,
            currency TEXT NOT NULL,
            stock INTEGER,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .execute(&mut *transaction)
    .await?;

    let existing_product = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO supplier_products(id,price_minor,currency,stock) VALUES($1,1000,'USD',4)",
    )
    .bind(existing_product)
    .execute(&mut *transaction)
    .await?;

    sqlx::raw_sql(include_str!(
        "../migrations/0009_product_change_history.sql"
    ))
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        "UPDATE supplier_products SET price_minor=1250,currency='EUR',stock=NULL WHERE id=$1",
    )
    .bind(existing_product)
    .execute(&mut *transaction)
    .await?;
    // Product metadata updates without a price/currency/stock change are not
    // history observations.
    sqlx::query("UPDATE supplier_products SET updated_at=now() WHERE id=$1")
        .bind(existing_product)
        .execute(&mut *transaction)
        .await?;
    let new_product = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO supplier_products(id,price_minor,currency,stock) VALUES($1,300,'USD',NULL)",
    )
    .bind(new_product)
    .execute(&mut *transaction)
    .await?;

    let changes: Vec<ProductChangeRow> = sqlx::query_as(
        "SELECT product_id,is_initial,previous_price_minor,price_minor,previous_currency,currency,previous_stock,stock FROM supplier_product_changes ORDER BY product_id,is_initial DESC",
    )
        .fetch_all(&mut *transaction)
        .await?;
    assert_eq!(changes.len(), 3);

    let existing_changes: Vec<_> = changes
        .iter()
        .filter(|change| change.product_id == existing_product)
        .collect();
    assert_eq!(existing_changes.len(), 2);
    assert!(existing_changes[0].is_initial);
    assert_eq!(existing_changes[0].previous_price_minor, None);
    assert_eq!(existing_changes[0].price_minor, 1000);
    assert_eq!(existing_changes[0].previous_currency, None);
    assert_eq!(existing_changes[0].currency, "USD");
    assert_eq!(existing_changes[0].previous_stock, None);
    assert_eq!(existing_changes[0].stock, Some(4));
    assert!(!existing_changes[1].is_initial);
    assert_eq!(existing_changes[1].previous_price_minor, Some(1000));
    assert_eq!(existing_changes[1].price_minor, 1250);
    assert_eq!(
        existing_changes[1].previous_currency.as_deref(),
        Some("USD")
    );
    assert_eq!(existing_changes[1].currency, "EUR");
    assert_eq!(existing_changes[1].previous_stock, Some(4));
    assert_eq!(existing_changes[1].stock, None);

    let new_product_baseline = changes
        .iter()
        .find(|change| change.product_id == new_product)
        .expect("inserted products have an initial observation");
    assert!(new_product_baseline.is_initial);
    assert_eq!(new_product_baseline.price_minor, 300);
    assert_eq!(new_product_baseline.stock, None);

    // Keep this test isolated even when run against a shared development server.
    transaction.rollback().await?;
    Ok(())
}
