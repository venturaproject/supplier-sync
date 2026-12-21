use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::{
    application::catalog::{ProductProvider, ProductProviderError},
    domain::catalog::{DummyJsonProductPage, FakeStoreProduct, NormalizedProduct},
};

impl From<reqwest::Error> for ProductProviderError {
    fn from(error: reqwest::Error) -> Self {
        Self::FetchFailed(error.into())
    }
}

const DUMMY_JSON_PRODUCTS_URL: &str = "https://dummyjson.com/products";
const FAKE_STORE_PRODUCTS_URL: &str = "https://fakestoreapi.com/products";
const PAGE_SIZE: u32 = 100;
const MAX_PRODUCTS: u32 = 1_000;
const MAX_PROVIDER_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

async fn parse_bounded_json<T: DeserializeOwned>(
    mut response: reqwest::Response,
) -> anyhow::Result<T> {
    if let Some(content_length) = response.content_length() {
        anyhow::ensure!(
            content_length <= MAX_PROVIDER_RESPONSE_BYTES as u64,
            "provider response too large"
        );
    }

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        append_bounded_chunk(&mut body, &chunk, MAX_PROVIDER_RESPONSE_BYTES)?;
    }
    Ok(serde_json::from_slice(&body)?)
}

fn append_bounded_chunk(body: &mut Vec<u8>, chunk: &[u8], max_bytes: usize) -> anyhow::Result<()> {
    let remaining = max_bytes
        .checked_sub(body.len())
        .ok_or_else(|| anyhow::anyhow!("provider response too large"))?;
    anyhow::ensure!(chunk.len() <= remaining, "provider response too large");
    body.extend_from_slice(chunk);
    Ok(())
}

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

    async fn fetch_products(&self) -> Result<Vec<NormalizedProduct>, ProductProviderError> {
        let mut products = Vec::new();
        let mut skip = 0;
        let mut total = None;
        loop {
            let response = self
                .client
                .get(DUMMY_JSON_PRODUCTS_URL)
                .query(&[("limit", PAGE_SIZE), ("skip", skip)])
                .send()
                .await?
                .error_for_status()?;
            let page: DummyJsonProductPage = parse_bounded_json(response).await?;
            if page.limit == 0 || page.products.len() > PAGE_SIZE as usize {
                return Err(anyhow::anyhow!("invalid provider page").into());
            }
            total.get_or_insert(page.total);
            if page.skip != skip {
                return Err(anyhow::anyhow!("unexpected provider page offset").into());
            }
            let page_is_empty = page.products.is_empty();
            for product in page.products {
                products.push(
                    NormalizedProduct::try_from(product)
                        .map_err(|_| anyhow::anyhow!("invalid provider product"))?,
                );
                if products.len() as u32 > MAX_PRODUCTS {
                    return Err(anyhow::anyhow!("provider product limit exceeded").into());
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

    async fn fetch_products(&self) -> Result<Vec<NormalizedProduct>, ProductProviderError> {
        let response = self
            .client
            .get(FAKE_STORE_PRODUCTS_URL)
            .send()
            .await?
            .error_for_status()?;
        let products: Vec<FakeStoreProduct> = parse_bounded_json(response).await?;
        if products.len() > MAX_PRODUCTS as usize {
            return Err(anyhow::anyhow!("provider product limit exceeded").into());
        }
        let products = products
            .into_iter()
            .map(|product| {
                NormalizedProduct::try_from(product)
                    .map_err(|_| anyhow::anyhow!("invalid provider product"))
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        Ok(products)
    }
}

#[cfg(test)]
mod tests {
    use super::append_bounded_chunk;

    #[test]
    fn bounded_body_accepts_chunks_up_to_the_limit() {
        let mut body = Vec::new();
        append_bounded_chunk(&mut body, b"123", 5).unwrap();
        append_bounded_chunk(&mut body, b"45", 5).unwrap();
        assert_eq!(body, b"12345");
    }

    #[test]
    fn bounded_body_rejects_a_chunk_that_exceeds_the_limit() {
        let mut body = b"123".to_vec();
        assert!(append_bounded_chunk(&mut body, b"456", 5).is_err());
        assert_eq!(body, b"123");
    }

    #[test]
    fn bounded_body_rejects_an_already_oversized_buffer() {
        let mut body = b"123456".to_vec();
        assert!(append_bounded_chunk(&mut body, b"", 5).is_err());
    }
}
