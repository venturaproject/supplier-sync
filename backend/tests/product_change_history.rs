use sqlx::postgres::PgPoolOptions;
use supplier_sync::{
    application::catalog::CatalogRepository,
    infrastructure::{persistence::PostgresCatalogRepository, secrets::CredentialCipher},
};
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

#[derive(sqlx::FromRow)]
struct LegacySyncRunRow {
    attempt_count: i32,
    lease_expires_at: Option<time::OffsetDateTime>,
    created_count: Option<i32>,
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
    sqlx::query(
        "CREATE TABLE supplier_sync_runs (
            id UUID PRIMARY KEY,
            source_id UUID NOT NULL,
            status TEXT NOT NULL,
            started_at TIMESTAMPTZ NOT NULL,
            finished_at TIMESTAMPTZ,
            fetched_count INTEGER NOT NULL DEFAULT 0,
            error_code TEXT
        )",
    )
    .execute(&mut *transaction)
    .await?;
    let legacy_running_id = Uuid::new_v4();
    let legacy_started_at = time::OffsetDateTime::now_utc() - time::Duration::minutes(20);
    sqlx::query(
        "INSERT INTO supplier_sync_runs(id,source_id,status,started_at) VALUES($1,$2,'running',$3)",
    )
    .bind(legacy_running_id)
    .bind(Uuid::new_v4())
    .bind(legacy_started_at)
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
    sqlx::raw_sql(include_str!("../migrations/0010_sync_run_reliability.sql"))
        .execute(&mut *transaction)
        .await?;

    let legacy_run: LegacySyncRunRow = sqlx::query_as(
        "SELECT attempt_count,lease_expires_at,created_count FROM supplier_sync_runs WHERE id=$1",
    )
    .bind(legacy_running_id)
    .fetch_one(&mut *transaction)
    .await?;
    assert_eq!(legacy_run.attempt_count, 1);
    let lease_expires_at = legacy_run
        .lease_expires_at
        .expect("running run has a lease");
    let expected_lease = legacy_started_at + time::Duration::minutes(5);
    assert_eq!(
        lease_expires_at.unix_timestamp_nanos() / 1_000,
        expected_lease.unix_timestamp_nanos() / 1_000
    );
    assert_eq!(legacy_run.created_count, None);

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

#[tokio::test]
async fn alert_query_applies_price_threshold_and_stock_transitions() -> anyhow::Result<()> {
    let Ok(database_url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("skipping PostgreSQL alert test: TEST_DATABASE_URL is not set");
        return Ok(());
    };
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await?;
    let schema = format!("product_alert_test_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE SCHEMA \"{schema}\""))
        .execute(&pool)
        .await?;
    sqlx::query(&format!("SET search_path TO \"{schema}\", public"))
        .execute(&pool)
        .await?;
    sqlx::raw_sql(
        "CREATE TABLE supplier_sources(id UUID PRIMARY KEY,name TEXT NOT NULL);
         CREATE TABLE supplier_products(
             id UUID PRIMARY KEY,source_id UUID NOT NULL,external_id TEXT NOT NULL,title TEXT NOT NULL
         );
         CREATE TABLE supplier_product_changes(
             id UUID PRIMARY KEY,product_id UUID NOT NULL,is_initial BOOLEAN NOT NULL,
             previous_price_minor BIGINT,price_minor BIGINT NOT NULL,
             previous_currency TEXT,currency TEXT NOT NULL,
             previous_stock INTEGER,stock INTEGER,changed_at TIMESTAMPTZ NOT NULL
         );",
    )
    .execute(&pool)
    .await?;

    let source_id = Uuid::new_v4();
    let product_id = Uuid::new_v4();
    sqlx::query("INSERT INTO supplier_sources(id,name) VALUES($1,'Test source')")
        .bind(source_id)
        .execute(&pool)
        .await?;
    sqlx::query(
        "INSERT INTO supplier_products(id,source_id,external_id,title) VALUES($1,$2,'sku-1','Test product')",
    )
    .bind(product_id)
    .bind(source_id)
    .execute(&pool)
    .await?;

    let changes = [
        (Some(1000), 1100, Some("USD"), "USD", Some(5), Some(4)), // 10% increase, below default 5? alert
        (Some(1000), 1040, Some("USD"), "USD", Some(4), Some(0)), // 4%: stock alert only
        (Some(1000), 1200, Some("EUR"), "USD", Some(0), Some(8)), // currency differs; restock alert
        (Some(1000), 800, Some("USD"), "USD", Some(8), Some(0)),  // 20% decrease and out of stock
    ];
    for (previous_price, price, previous_currency, currency, previous_stock, stock) in changes {
        sqlx::query(
            "INSERT INTO supplier_product_changes(
                id,product_id,is_initial,previous_price_minor,price_minor,
                previous_currency,currency,previous_stock,stock,changed_at
             ) VALUES($1,$2,FALSE,$3,$4,$5,$6,$7,$8,now())",
        )
        .bind(Uuid::new_v4())
        .bind(product_id)
        .bind(previous_price)
        .bind(price)
        .bind(previous_currency)
        .bind(currency)
        .bind(previous_stock)
        .bind(stock)
        .execute(&pool)
        .await?;
    }

    let repository = PostgresCatalogRepository::new(pool.clone(), CredentialCipher::default());
    let alerts = repository.product_alerts(5, 100).await?;
    let kinds: Vec<String> = alerts
        .iter()
        .map(|alert| {
            serde_json::to_string(&alert.kind).map(|value| value.trim_matches('"').to_owned())
        })
        .collect::<Result<_, _>>()?;
    assert_eq!(kinds.len(), 5);
    assert!(kinds.contains(&"price_increase".to_owned()));
    assert!(kinds.contains(&"price_decrease".to_owned()));
    assert_eq!(
        kinds.iter().filter(|kind| *kind == "out_of_stock").count(),
        2
    );
    assert!(kinds.contains(&"back_in_stock".to_owned()));

    let strict_alerts = repository.product_alerts(15, 100).await?;
    let strict_kinds: Vec<String> = strict_alerts
        .iter()
        .map(|alert| {
            serde_json::to_string(&alert.kind).map(|value| value.trim_matches('"').to_owned())
        })
        .collect::<Result<_, _>>()?;
    assert_eq!(
        strict_kinds
            .iter()
            .filter(|kind| *kind == "price_increase")
            .count(),
        0
    );
    assert_eq!(
        strict_kinds
            .iter()
            .filter(|kind| *kind == "price_decrease")
            .count(),
        1
    );

    sqlx::query(&format!("DROP SCHEMA \"{schema}\" CASCADE"))
        .execute(&pool)
        .await?;
    Ok(())
}
