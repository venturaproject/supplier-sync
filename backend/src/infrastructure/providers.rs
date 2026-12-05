use std::time::Duration;

use crate::{
    application::catalog::ProductProvider,
    domain::catalog::{DummyJsonProductPage, FakeStoreProduct, NormalizedProduct},
};

const DUMMY_JSON_PRODUCTS_URL: &str = "https://dummyjson.com/products";
const FAKE_STORE_PRODUCTS_URL: &str = "https://fakestoreapi.com/products";
const PAGE_SIZE: u32 = 100;
const MAX_PRODUCTS: u32 = 1_000;

pub struct DummyJson {
    client: reqwest::Client,
}

impl DummyJson {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
        })
    }
}

#[async_trait::async_trait]
impl ProductProvider for DummyJson {
    fn provider_key(&self) -> &'static str {
        "dummyjson"
    }

    async fn fetch_products(&self) -> anyhow::Result<Vec<NormalizedProduct>> {
        let mut products = Vec::new();
        let mut skip = 0;
        let mut total = None;
        loop {
            let page: DummyJsonProductPage = self
                .client
                .get(DUMMY_JSON_PRODUCTS_URL)
                .query(&[("limit", PAGE_SIZE), ("skip", skip)])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            if page.limit == 0 || page.products.len() > PAGE_SIZE as usize {
                anyhow::bail!("invalid provider page");
            }
            total.get_or_insert(page.total);
            if page.skip != skip {
                anyhow::bail!("unexpected provider page offset");
            }
            let page_is_empty = page.products.is_empty();
            for product in page.products {
                products.push(
                    NormalizedProduct::try_from(product)
                        .map_err(|_| anyhow::anyhow!("invalid provider product"))?,
                );
                if products.len() as u32 > MAX_PRODUCTS {
                    anyhow::bail!("provider product limit exceeded");
                }
            }
            skip = skip.saturating_add(page.limit);
            if page_is_empty || skip >= total.unwrap_or(skip) {
                break;
            }
        }
        Ok(products)
    }
}

pub struct FakeStore {
    client: reqwest::Client,
}

impl FakeStore {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
        })
    }
}

#[async_trait::async_trait]
impl ProductProvider for FakeStore {
    fn provider_key(&self) -> &'static str {
        "fakestore"
    }

    async fn fetch_products(&self) -> anyhow::Result<Vec<NormalizedProduct>> {
        let products: Vec<FakeStoreProduct> = self
            .client
            .get(FAKE_STORE_PRODUCTS_URL)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if products.len() > MAX_PRODUCTS as usize {
            anyhow::bail!("provider product limit exceeded");
        }
        products
            .into_iter()
            .map(|product| {
                NormalizedProduct::try_from(product)
                    .map_err(|_| anyhow::anyhow!("invalid provider product"))
            })
            .collect()
    }
}
