use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
pub struct SupplierSource {
    pub id: Uuid,
    pub name: String,
    pub provider: String,
    pub enabled: bool,
    pub sync_interval_minutes: Option<i32>,
    pub credential_username: Option<String>,
    pub has_token: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_synced_at: Option<OffsetDateTime>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Product {
    pub id: Uuid,
    pub source_id: Uuid,
    pub external_id: String,
    pub sku: Option<String>,
    pub title: String,
    pub description: String,
    pub brand: Option<String>,
    pub category: String,
    pub price_minor: i64,
    pub currency: String,
    pub stock: Option<i32>,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Clone, Debug, Serialize)]
pub struct SyncRun {
    pub id: Uuid,
    pub source_id: Uuid,
    pub status: String,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
    pub fetched_count: i32,
    pub attempt_count: i32,
    #[serde(with = "time::serde::rfc3339::option")]
    pub lease_expires_at: Option<OffsetDateTime>,
    pub created_count: Option<i32>,
    pub updated_count: Option<i32>,
    pub unchanged_count: Option<i32>,
    pub error_code: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct SyncSummary {
    pub fetched_count: i32,
    pub created_count: i32,
    pub updated_count: i32,
    pub unchanged_count: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProductPage {
    pub items: Vec<Product>,
    pub total: i64,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProductChange {
    pub id: Uuid,
    pub product_id: Uuid,
    pub is_initial: bool,
    pub previous_price_minor: Option<i64>,
    pub price_minor: i64,
    pub previous_currency: Option<String>,
    pub currency: String,
    pub previous_stock: Option<i32>,
    pub stock: Option<i32>,
    #[serde(with = "time::serde::rfc3339")]
    pub changed_at: OffsetDateTime,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProductAlertKind {
    PriceIncrease,
    PriceDecrease,
    OutOfStock,
    BackInStock,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProductAlert {
    pub change_id: Uuid,
    pub product_id: Uuid,
    pub source_id: Uuid,
    pub source_name: String,
    pub external_id: String,
    pub product_title: String,
    pub kind: ProductAlertKind,
    pub previous_price_minor: Option<i64>,
    pub price_minor: i64,
    pub previous_currency: Option<String>,
    pub currency: String,
    pub previous_stock: Option<i32>,
    pub stock: Option<i32>,
    #[serde(with = "time::serde::rfc3339")]
    pub changed_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct DummyJsonProductPage {
    pub products: Vec<DummyJsonProduct>,
    pub total: u32,
    pub skip: u32,
    pub limit: u32,
}

#[derive(Debug, Deserialize)]
pub struct DummyJsonProduct {
    pub id: u64,
    pub title: String,
    pub description: String,
    pub category: String,
    pub price: Decimal,
    pub stock: i32,
    pub brand: Option<String>,
    pub sku: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FakeStoreProduct {
    pub id: u64,
    pub title: String,
    pub description: String,
    pub category: String,
    pub price: Decimal,
}

#[derive(Clone, Debug)]
pub struct NormalizedProduct {
    pub external_id: String,
    pub sku: Option<String>,
    pub title: String,
    pub description: String,
    pub brand: Option<String>,
    pub category: String,
    pub price_minor: i64,
    pub currency: String,
    pub stock: Option<i32>,
}

impl TryFrom<DummyJsonProduct> for NormalizedProduct {
    type Error = &'static str;

    fn try_from(product: DummyJsonProduct) -> Result<Self, Self::Error> {
        if product.title.trim().is_empty()
            || product.category.trim().is_empty()
            || product.stock < 0
        {
            return Err("invalid_product");
        }
        let minor = product
            .price
            .checked_mul(Decimal::from(100))
            .and_then(|value| value.to_i64())
            .filter(|value| *value >= 0)
            .ok_or("invalid_price")?;
        Ok(Self {
            external_id: product.id.to_string(),
            sku: product.sku.filter(|sku| !sku.trim().is_empty()),
            title: product.title.trim().to_owned(),
            description: product.description,
            brand: product.brand.filter(|brand| !brand.trim().is_empty()),
            category: product.category.trim().to_owned(),
            price_minor: minor,
            currency: "USD".into(),
            stock: Some(product.stock),
        })
    }
}

use rust_decimal::prelude::ToPrimitive;

impl TryFrom<FakeStoreProduct> for NormalizedProduct {
    type Error = &'static str;

    fn try_from(product: FakeStoreProduct) -> Result<Self, Self::Error> {
        if product.title.trim().is_empty() || product.category.trim().is_empty() {
            return Err("invalid_product");
        }
        let minor = product
            .price
            .checked_mul(Decimal::from(100))
            .and_then(|value| value.to_i64())
            .filter(|value| *value >= 0)
            .ok_or("invalid_price")?;
        Ok(Self {
            external_id: product.id.to_string(),
            sku: None,
            title: product.title.trim().to_owned(),
            description: product.description,
            brand: None,
            category: product.category.trim().to_owned(),
            price_minor: minor,
            // FakeStore has no currency field; USD is a demo-only assumption.
            currency: "USD".into(),
            stock: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{DummyJsonProduct, FakeStoreProduct, NormalizedProduct};
    use rust_decimal::Decimal;

    #[test]
    fn converts_demo_prices_to_integer_minor_units() {
        let product = DummyJsonProduct {
            id: 7,
            title: "Test item".into(),
            description: String::new(),
            category: "test".into(),
            price: Decimal::new(1999, 2),
            stock: 12,
            brand: None,
            sku: Some("T-7".into()),
        };
        let normalized = NormalizedProduct::try_from(product).unwrap();
        assert_eq!(normalized.price_minor, 1999);
        assert_eq!(normalized.currency, "USD");
    }

    #[test]
    fn rejects_negative_stock() {
        let product = DummyJsonProduct {
            id: 7,
            title: "Test item".into(),
            description: String::new(),
            category: "test".into(),
            price: Decimal::new(100, 2),
            stock: -1,
            brand: None,
            sku: None,
        };
        assert!(NormalizedProduct::try_from(product).is_err());
    }

    #[test]
    fn preserves_unknown_stock_when_source_does_not_provide_it() {
        let product = FakeStoreProduct {
            id: 8,
            title: "Test item".into(),
            description: String::new(),
            category: "test".into(),
            price: Decimal::new(1999, 2),
        };
        let normalized = NormalizedProduct::try_from(product).unwrap();
        assert_eq!(normalized.stock, None);
        assert_eq!(normalized.sku, None);
    }
}
