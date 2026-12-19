use std::{sync::Arc, time::Duration};

use crate::domain::catalog::{NormalizedProduct, Product, ProductPage, SupplierSource, SyncRun};
use time::{Duration as TimeDuration, OffsetDateTime};

#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("unauthenticated")]
    Unauthenticated,
    #[error("forbidden")]
    Forbidden,
    #[error("conflict")]
    Conflict,
    #[error("not_found")]
    NotFound,
    #[error("invalid_input")]
    InvalidInput,
    #[error("provider_unavailable")]
    ProviderUnavailable,
    #[error("internal_error")]
    Internal(#[source] anyhow::Error),
}

pub struct SourceCredentials {
    pub username: Option<String>,
    pub token: Option<String>,
    pub clear_token: bool,
}

#[async_trait::async_trait]
pub trait CatalogRepository: Send + Sync {
    async fn list_products(
        &self,
        search: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> anyhow::Result<Vec<Product>>;
    async fn count_products(&self, search: Option<&str>) -> anyhow::Result<i64>;
    async fn list_sources(&self) -> anyhow::Result<Vec<SupplierSource>>;
    async fn create_source(
        &self,
        name: &str,
        provider: &str,
        enabled: bool,
        sync_interval_minutes: Option<i32>,
        credentials: &SourceCredentials,
    ) -> anyhow::Result<SupplierSource>;
    async fn update_source(
        &self,
        id: uuid::Uuid,
        name: &str,
        enabled: bool,
        sync_interval_minutes: Option<i32>,
        credentials: &SourceCredentials,
    ) -> anyhow::Result<Option<SupplierSource>>;
    async fn delete_source(&self, id: uuid::Uuid) -> anyhow::Result<bool>;
    async fn list_sync_runs(&self, limit: i64) -> anyhow::Result<Vec<SyncRun>>;
    async fn begin_sync(&self, source_id: uuid::Uuid) -> anyhow::Result<uuid::Uuid>;
    async fn save_products(
        &self,
        source_id: uuid::Uuid,
        products: &[NormalizedProduct],
    ) -> anyhow::Result<u64>;
    async fn finish_sync(&self, run_id: uuid::Uuid, fetched_count: i32) -> anyhow::Result<()>;
    async fn fail_sync(&self, run_id: uuid::Uuid, error_code: &str) -> anyhow::Result<()>;
}

#[async_trait::async_trait]
pub trait ProductProvider: Send + Sync {
    fn provider_key(&self) -> &'static str;
    async fn fetch_products(&self) -> anyhow::Result<Vec<NormalizedProduct>>;
}

pub struct CatalogService {
    repository: Arc<dyn CatalogRepository>,
    providers: Vec<Arc<dyn ProductProvider>>,
}

impl CatalogService {
    pub fn new(
        repository: Arc<dyn CatalogRepository>,
        providers: Vec<Arc<dyn ProductProvider>>,
    ) -> Self {
        Self {
            repository,
            providers,
        }
    }

    pub async fn products(
        &self,
        search: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> Result<ProductPage, CatalogError> {
        if !(1..=100).contains(&limit) || offset > 100_000 {
            return Err(CatalogError::InvalidInput);
        }
        let search = search.map(str::trim).filter(|value| !value.is_empty());
        if search.is_some_and(|value| value.chars().count() > 100) {
            return Err(CatalogError::InvalidInput);
        }
        let items = self
            .repository
            .list_products(search, i64::from(limit), i64::from(offset))
            .await
            .map_err(internal)?;
        let total = self
            .repository
            .count_products(search)
            .await
            .map_err(internal)?;
        Ok(ProductPage {
            items,
            total,
            limit,
            offset,
        })
    }

    pub async fn sources(&self) -> Result<Vec<SupplierSource>, CatalogError> {
        self.repository.list_sources().await.map_err(internal)
    }

    pub async fn create_source(
        &self,
        name: &str,
        provider: &str,
        enabled: bool,
        sync_interval_minutes: Option<i32>,
        credentials: &SourceCredentials,
    ) -> Result<SupplierSource, CatalogError> {
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 100
            || !valid_sync_interval(sync_interval_minutes)
            || credentials
                .username
                .as_ref()
                .is_some_and(|value| value.chars().count() > 250)
            || credentials
                .token
                .as_ref()
                .is_some_and(|value| value.chars().count() > 4096)
            || !self
                .providers
                .iter()
                .any(|adapter| adapter.provider_key() == provider)
        {
            return Err(CatalogError::InvalidInput);
        }
        self.repository
            .create_source(name, provider, enabled, sync_interval_minutes, credentials)
            .await
            .map_err(|error| {
                if error.to_string() == "source_conflict" {
                    CatalogError::Conflict
                } else if error.to_string() == "credential_encryption_not_configured" {
                    CatalogError::InvalidInput
                } else {
                    internal(error)
                }
            })
    }

    pub async fn update_source(
        &self,
        id: uuid::Uuid,
        name: &str,
        enabled: bool,
        sync_interval_minutes: Option<i32>,
        credentials: &SourceCredentials,
    ) -> Result<SupplierSource, CatalogError> {
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 100
            || !valid_sync_interval(sync_interval_minutes)
            || credentials
                .username
                .as_ref()
                .is_some_and(|value| value.chars().count() > 250)
            || credentials
                .token
                .as_ref()
                .is_some_and(|value| value.chars().count() > 4096)
        {
            return Err(CatalogError::InvalidInput);
        }
        self.repository
            .update_source(id, name, enabled, sync_interval_minutes, credentials)
            .await
            .map_err(|error| {
                if error.to_string() == "credential_encryption_not_configured" {
                    CatalogError::InvalidInput
                } else {
                    internal(error)
                }
            })?
            .ok_or(CatalogError::NotFound)
    }

    pub async fn delete_source(&self, id: uuid::Uuid) -> Result<(), CatalogError> {
        self.repository
            .delete_source(id)
            .await
            .map_err(|error| {
                if error.to_string() == "source_in_use" {
                    CatalogError::Conflict
                } else {
                    internal(error)
                }
            })?
            .then_some(())
            .ok_or(CatalogError::NotFound)
    }

    pub async fn sync_runs(&self) -> Result<Vec<SyncRun>, CatalogError> {
        self.repository.list_sync_runs(50).await.map_err(internal)
    }

    pub async fn synchronize_source(&self, provider_key: &str) -> Result<i32, CatalogError> {
        let source = self
            .repository
            .list_sources()
            .await
            .map_err(internal)?
            .into_iter()
            .find(|source| source.provider == provider_key && source.enabled)
            .ok_or(CatalogError::NotFound)?;
        let provider = self
            .providers
            .iter()
            .find(|provider| provider.provider_key() == provider_key)
            .ok_or(CatalogError::NotFound)?;
        let run_id = self
            .repository
            .begin_sync(source.id)
            .await
            .map_err(|error| {
                if error.to_string() == "sync_already_running" {
                    CatalogError::Conflict
                } else {
                    internal(error)
                }
            })?;
        let products = match provider.fetch_products().await {
            Ok(products) => products,
            Err(error) => {
                tracing::warn!(error = ?error, "Demo supplier sync failed");
                self.repository
                    .fail_sync(run_id, "provider_unavailable")
                    .await
                    .map_err(internal)?;
                return Err(CatalogError::ProviderUnavailable);
            }
        };
        let fetched_count =
            i32::try_from(products.len()).map_err(|_| CatalogError::InvalidInput)?;
        self.repository
            .save_products(source.id, &products)
            .await
            .map_err(internal)?;
        self.repository
            .finish_sync(run_id, fetched_count)
            .await
            .map_err(internal)?;
        Ok(fetched_count)
    }

    pub fn start_scheduler(self: Arc<Self>) {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(30));
            ticker.tick().await;
            loop {
                ticker.tick().await;
                let sources = match self.sources().await {
                    Ok(sources) => sources,
                    Err(error) => {
                        tracing::error!(
                            ?error,
                            "Could not read sources for scheduled synchronization"
                        );
                        continue;
                    }
                };
                let runs = match self.sync_runs().await {
                    Ok(runs) => runs,
                    Err(error) => {
                        tracing::error!(
                            ?error,
                            "Could not read sync history for scheduled synchronization"
                        );
                        continue;
                    }
                };
                let now = OffsetDateTime::now_utc();
                for source in sources
                    .into_iter()
                    .filter(|source| source.enabled && source.sync_interval_minutes.is_some())
                {
                    let interval = TimeDuration::minutes(i64::from(
                        source.sync_interval_minutes.unwrap_or_default(),
                    ));
                    let latest = runs.iter().find(|run| run.source_id == source.id);
                    let due = match latest {
                        Some(run) if run.status == "running" => false,
                        Some(run) => run.finished_at.unwrap_or(run.started_at) + interval <= now,
                        None => true,
                    };
                    if due {
                        match self.synchronize_source(&source.provider).await {
                            Ok(count) => {
                                tracing::info!(source = %source.name, count, "Scheduled supplier synchronization completed")
                            }
                            Err(error) => {
                                tracing::warn!(source = %source.name, ?error, "Scheduled supplier synchronization failed")
                            }
                        }
                    }
                }
            }
        });
    }
}

fn valid_sync_interval(interval: Option<i32>) -> bool {
    interval.is_none_or(|minutes| matches!(minutes, 60 | 360 | 720 | 1440))
}

fn internal(error: anyhow::Error) -> CatalogError {
    CatalogError::Internal(error)
}
