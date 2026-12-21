use std::{sync::Arc, time::Duration};

use crate::domain::catalog::{
    NormalizedProduct, Product, ProductAlert, ProductChange, ProductPage, SupplierSource, SyncRun,
    SyncSummary,
};
use time::{Duration as TimeDuration, OffsetDateTime};
use tokio::task::JoinSet;

const MAX_SYNC_ATTEMPTS: i32 = 3;
const MAX_PARALLEL_SCHEDULED_SYNCS: usize = 4;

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

#[derive(Debug, thiserror::Error)]
pub enum CatalogRepositoryError {
    #[error("supplier source already exists")]
    SourceConflict,
    #[error("supplier source has synchronization history")]
    SourceInUse,
    #[error("credential encryption is not configured")]
    CredentialEncryptionNotConfigured,
    #[error("a synchronization is already running for this source")]
    SyncAlreadyRunning,
    #[error("synchronization lease was lost")]
    SyncLeaseLost,
    #[error("catalog repository operation failed")]
    Unexpected(#[source] anyhow::Error),
}

impl From<anyhow::Error> for CatalogRepositoryError {
    fn from(error: anyhow::Error) -> Self {
        Self::Unexpected(error)
    }
}

pub type CatalogRepositoryResult<T> = Result<T, CatalogRepositoryError>;

#[derive(Debug, thiserror::Error)]
pub enum ProductProviderError {
    #[error("supplier provider fetch failed")]
    FetchFailed(#[source] anyhow::Error),
}

impl From<anyhow::Error> for ProductProviderError {
    fn from(error: anyhow::Error) -> Self {
        Self::FetchFailed(error)
    }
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
    ) -> CatalogRepositoryResult<Vec<Product>>;
    async fn count_products(&self, search: Option<&str>) -> CatalogRepositoryResult<i64>;
    async fn product_history(
        &self,
        product_id: uuid::Uuid,
        limit: i64,
    ) -> CatalogRepositoryResult<Option<Vec<ProductChange>>>;
    async fn product_alerts(
        &self,
        price_change_threshold_percent: i32,
        limit: i64,
    ) -> CatalogRepositoryResult<Vec<ProductAlert>>;
    async fn list_sources(&self) -> CatalogRepositoryResult<Vec<SupplierSource>>;
    async fn create_source(
        &self,
        name: &str,
        provider: &str,
        enabled: bool,
        sync_interval_minutes: Option<i32>,
        credentials: &SourceCredentials,
    ) -> CatalogRepositoryResult<SupplierSource>;
    async fn update_source(
        &self,
        id: uuid::Uuid,
        name: &str,
        enabled: bool,
        sync_interval_minutes: Option<i32>,
        credentials: &SourceCredentials,
    ) -> CatalogRepositoryResult<Option<SupplierSource>>;
    async fn delete_source(&self, id: uuid::Uuid) -> CatalogRepositoryResult<bool>;
    async fn list_sync_runs(&self, limit: i64) -> CatalogRepositoryResult<Vec<SyncRun>>;
    async fn latest_sync_runs(&self) -> CatalogRepositoryResult<Vec<SyncRun>>;
    async fn begin_sync(
        &self,
        source_id: uuid::Uuid,
        attempt_count: i32,
    ) -> CatalogRepositoryResult<uuid::Uuid>;
    async fn complete_sync(
        &self,
        run_id: uuid::Uuid,
        source_id: uuid::Uuid,
        products: &[NormalizedProduct],
    ) -> CatalogRepositoryResult<SyncSummary>;
    async fn fail_sync(&self, run_id: uuid::Uuid, error_code: &str) -> CatalogRepositoryResult<()>;
}

#[async_trait::async_trait]
pub trait ProductProvider: Send + Sync {
    fn provider_key(&self) -> &'static str;
    async fn fetch_products(&self) -> Result<Vec<NormalizedProduct>, ProductProviderError>;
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
            .map_err(repository_error)?;
        let total = self
            .repository
            .count_products(search)
            .await
            .map_err(repository_error)?;
        Ok(ProductPage {
            items,
            total,
            limit,
            offset,
        })
    }

    pub async fn product_history(
        &self,
        product_id: uuid::Uuid,
        limit: u32,
    ) -> Result<Vec<ProductChange>, CatalogError> {
        if !(1..=100).contains(&limit) {
            return Err(CatalogError::InvalidInput);
        }
        self.repository
            .product_history(product_id, i64::from(limit))
            .await
            .map_err(repository_error)?
            .ok_or(CatalogError::NotFound)
    }

    pub async fn product_alerts(
        &self,
        price_change_threshold_percent: u32,
    ) -> Result<Vec<ProductAlert>, CatalogError> {
        if !(1..=100).contains(&price_change_threshold_percent) {
            return Err(CatalogError::InvalidInput);
        }
        self.repository
            .product_alerts(price_change_threshold_percent as i32, 100)
            .await
            .map_err(repository_error)
    }

    pub async fn sources(&self) -> Result<Vec<SupplierSource>, CatalogError> {
        self.repository
            .list_sources()
            .await
            .map_err(repository_error)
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
            .map_err(repository_error)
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
            .map_err(repository_error)?
            .ok_or(CatalogError::NotFound)
    }

    pub async fn delete_source(&self, id: uuid::Uuid) -> Result<(), CatalogError> {
        self.repository
            .delete_source(id)
            .await
            .map_err(repository_error)?
            .then_some(())
            .ok_or(CatalogError::NotFound)
    }

    pub async fn sync_runs(&self) -> Result<Vec<SyncRun>, CatalogError> {
        self.repository
            .list_sync_runs(50)
            .await
            .map_err(repository_error)
    }

    pub async fn synchronize_source(
        &self,
        provider_key: &str,
    ) -> Result<SyncSummary, CatalogError> {
        self.synchronize_source_attempt(provider_key, 1).await
    }

    async fn synchronize_source_attempt(
        &self,
        provider_key: &str,
        attempt_count: i32,
    ) -> Result<SyncSummary, CatalogError> {
        let source = self
            .repository
            .list_sources()
            .await
            .map_err(repository_error)?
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
            .begin_sync(source.id, attempt_count)
            .await
            .map_err(repository_error)?;
        let products = match provider.fetch_products().await {
            Ok(products) => products,
            Err(error) => {
                tracing::warn!(error = ?error, source = %source.name, "Supplier sync fetch failed");
                self.repository
                    .fail_sync(run_id, "provider_unavailable")
                    .await
                    .map_err(repository_error)?;
                return Err(CatalogError::ProviderUnavailable);
            }
        };
        if i32::try_from(products.len()).is_err() {
            self.repository
                .fail_sync(run_id, "product_count_overflow")
                .await
                .map_err(repository_error)?;
            return Err(CatalogError::InvalidInput);
        }
        match self
            .repository
            .complete_sync(run_id, source.id, &products)
            .await
        {
            Ok(summary) => Ok(summary),
            Err(error) => {
                tracing::error!(
                    error = ?error,
                    source = %source.name,
                    run_id = %run_id,
                    "Supplier sync could not commit catalog results"
                );
                self.repository
                    .fail_sync(run_id, "catalog_write_failed")
                    .await
                    .map_err(repository_error)?;
                Err(repository_error(error))
            }
        }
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
                let runs = match self.repository.latest_sync_runs().await {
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
                let due_sources: Vec<_> = sources
                    .into_iter()
                    .filter(|source| source.enabled)
                    .filter_map(|source| {
                        let interval = source
                            .sync_interval_minutes
                            .map(|minutes| TimeDuration::minutes(i64::from(minutes)));
                        let latest = runs.iter().find(|run| run.source_id == source.id);
                        next_scheduled_attempt(latest, now, interval)
                            .map(|attempt| (source, attempt))
                    })
                    .collect();
                let mut pending = due_sources.into_iter();
                loop {
                    let mut tasks = JoinSet::new();
                    for _ in 0..MAX_PARALLEL_SCHEDULED_SYNCS {
                        let Some((source, attempt_count)) = pending.next() else {
                            break;
                        };
                        let service = Arc::clone(&self);
                        tasks.spawn(async move {
                            let result = service
                                .synchronize_source_attempt(&source.provider, attempt_count)
                                .await;
                            (source.name, result)
                        });
                    }
                    if tasks.is_empty() {
                        break;
                    }
                    while let Some(result) = tasks.join_next().await {
                        match result {
                            Ok((source, Ok(summary))) => {
                                tracing::info!(
                                    source = %source,
                                    fetched = summary.fetched_count,
                                    created = summary.created_count,
                                    updated = summary.updated_count,
                                    unchanged = summary.unchanged_count,
                                    "Scheduled supplier synchronization completed"
                                )
                            }
                            Ok((source, Err(error))) => {
                                tracing::warn!(source = %source, ?error, "Scheduled supplier synchronization failed")
                            }
                            Err(error) => {
                                tracing::error!(?error, "Scheduled supplier task panicked")
                            }
                        }
                    }
                }
            }
        });
    }
}

fn next_scheduled_attempt(
    latest: Option<&SyncRun>,
    now: OffsetDateTime,
    interval: Option<TimeDuration>,
) -> Option<i32> {
    let Some(run) = latest else {
        return interval.map(|_| 1);
    };
    if run.status == "running" {
        let lease_expires_at = run.lease_expires_at.unwrap_or(run.started_at);
        if lease_expires_at > now {
            return None;
        }
        let (attempt_count, wait) = if run.attempt_count < MAX_SYNC_ATTEMPTS {
            (run.attempt_count + 1, retry_delay(run.attempt_count))
        } else {
            (1, interval?)
        };
        return (lease_expires_at + wait <= now).then_some(attempt_count);
    }
    let finished_at = run.finished_at.unwrap_or(run.started_at);
    if run.status == "failed" && run.attempt_count < MAX_SYNC_ATTEMPTS {
        return (finished_at + retry_delay(run.attempt_count) <= now)
            .then_some(run.attempt_count + 1);
    }
    interval
        .filter(|interval| finished_at + *interval <= now)
        .map(|_| 1)
}

fn retry_delay(attempt_count: i32) -> TimeDuration {
    match attempt_count {
        1 => TimeDuration::minutes(1),
        2 => TimeDuration::minutes(5),
        _ => TimeDuration::minutes(5),
    }
}

fn valid_sync_interval(interval: Option<i32>) -> bool {
    interval.is_none_or(|minutes| matches!(minutes, 60 | 360 | 720 | 1440))
}

fn repository_error(error: CatalogRepositoryError) -> CatalogError {
    match error {
        CatalogRepositoryError::SourceConflict
        | CatalogRepositoryError::SourceInUse
        | CatalogRepositoryError::SyncAlreadyRunning => CatalogError::Conflict,
        CatalogRepositoryError::CredentialEncryptionNotConfigured => CatalogError::InvalidInput,
        CatalogRepositoryError::SyncLeaseLost => {
            CatalogError::Internal(anyhow::anyhow!(CatalogRepositoryError::SyncLeaseLost))
        }
        CatalogRepositoryError::Unexpected(error) => CatalogError::Internal(error),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    use super::*;

    struct FakeCatalogRepository {
        history: Option<Vec<ProductChange>>,
        fail_history: bool,
        fail_complete: bool,
        sources: Vec<SupplierSource>,
        calls: AtomicUsize,
        last_limit: AtomicUsize,
        last_threshold: AtomicUsize,
        last_attempt: AtomicUsize,
        failures: Mutex<Vec<String>>,
        summary: SyncSummary,
    }

    impl FakeCatalogRepository {
        fn with_history(history: Option<Vec<ProductChange>>) -> Self {
            Self {
                history,
                fail_history: false,
                fail_complete: false,
                sources: Vec::new(),
                calls: AtomicUsize::new(0),
                last_limit: AtomicUsize::new(0),
                last_threshold: AtomicUsize::new(0),
                last_attempt: AtomicUsize::new(0),
                failures: Mutex::new(Vec::new()),
                summary: SyncSummary {
                    fetched_count: 3,
                    created_count: 1,
                    updated_count: 1,
                    unchanged_count: 1,
                },
            }
        }

        fn with_source(mut self, source: SupplierSource) -> Self {
            self.sources.push(source);
            self
        }
    }

    #[async_trait::async_trait]
    impl CatalogRepository for FakeCatalogRepository {
        async fn list_products(
            &self,
            _: Option<&str>,
            _: i64,
            _: i64,
        ) -> CatalogRepositoryResult<Vec<Product>> {
            unreachable!("not used by product-history tests")
        }

        async fn count_products(&self, _: Option<&str>) -> CatalogRepositoryResult<i64> {
            unreachable!("not used by product-history tests")
        }

        async fn product_history(
            &self,
            _: uuid::Uuid,
            limit: i64,
        ) -> CatalogRepositoryResult<Option<Vec<ProductChange>>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.last_limit.store(limit as usize, Ordering::SeqCst);
            if self.fail_history {
                return Err(CatalogRepositoryError::Unexpected(anyhow::anyhow!(
                    "repository failure"
                )));
            }
            Ok(self.history.clone())
        }

        async fn list_sources(&self) -> CatalogRepositoryResult<Vec<SupplierSource>> {
            Ok(self.sources.clone())
        }

        async fn create_source(
            &self,
            _: &str,
            _: &str,
            _: bool,
            _: Option<i32>,
            _: &SourceCredentials,
        ) -> CatalogRepositoryResult<SupplierSource> {
            unreachable!("not used by product-history tests")
        }

        async fn product_alerts(
            &self,
            price_change_threshold_percent: i32,
            limit: i64,
        ) -> CatalogRepositoryResult<Vec<ProductAlert>> {
            self.last_threshold
                .store(price_change_threshold_percent as usize, Ordering::SeqCst);
            self.last_limit.store(limit as usize, Ordering::SeqCst);
            Ok(Vec::new())
        }

        async fn update_source(
            &self,
            _: uuid::Uuid,
            _: &str,
            _: bool,
            _: Option<i32>,
            _: &SourceCredentials,
        ) -> CatalogRepositoryResult<Option<SupplierSource>> {
            unreachable!("not used by product-history tests")
        }

        async fn delete_source(&self, _: uuid::Uuid) -> CatalogRepositoryResult<bool> {
            unreachable!("not used by product-history tests")
        }

        async fn list_sync_runs(&self, _: i64) -> CatalogRepositoryResult<Vec<SyncRun>> {
            unreachable!("not used by product-history tests")
        }

        async fn latest_sync_runs(&self) -> CatalogRepositoryResult<Vec<SyncRun>> {
            unreachable!("not used by product-history tests")
        }

        async fn begin_sync(
            &self,
            _: uuid::Uuid,
            attempt_count: i32,
        ) -> CatalogRepositoryResult<uuid::Uuid> {
            self.last_attempt
                .store(attempt_count as usize, Ordering::SeqCst);
            Ok(uuid::Uuid::new_v4())
        }

        async fn complete_sync(
            &self,
            _: uuid::Uuid,
            _: uuid::Uuid,
            _: &[NormalizedProduct],
        ) -> CatalogRepositoryResult<SyncSummary> {
            if self.fail_complete {
                return Err(CatalogRepositoryError::Unexpected(anyhow::anyhow!(
                    "catalog_write_failed"
                )));
            }
            Ok(self.summary)
        }

        async fn fail_sync(&self, _: uuid::Uuid, error_code: &str) -> CatalogRepositoryResult<()> {
            self.failures
                .lock()
                .expect("failure list lock")
                .push(error_code.to_owned());
            Ok(())
        }
    }

    struct FakeProvider {
        fails: bool,
    }

    #[async_trait::async_trait]
    impl ProductProvider for FakeProvider {
        fn provider_key(&self) -> &'static str {
            "fake"
        }

        async fn fetch_products(&self) -> Result<Vec<NormalizedProduct>, ProductProviderError> {
            if self.fails {
                return Err(ProductProviderError::FetchFailed(anyhow::anyhow!(
                    "provider timeout"
                )));
            }
            Ok(Vec::new())
        }
    }

    fn service(repository: Arc<FakeCatalogRepository>) -> CatalogService {
        CatalogService::new(repository, Vec::new())
    }

    fn sync_run(
        status: &str,
        attempt_count: i32,
        started_at: OffsetDateTime,
        finished_at: Option<OffsetDateTime>,
        lease_expires_at: Option<OffsetDateTime>,
    ) -> SyncRun {
        SyncRun {
            id: uuid::Uuid::new_v4(),
            source_id: uuid::Uuid::new_v4(),
            status: status.to_owned(),
            started_at,
            finished_at,
            fetched_count: 0,
            attempt_count,
            lease_expires_at,
            created_count: None,
            updated_count: None,
            unchanged_count: None,
            error_code: None,
        }
    }

    fn sync_source() -> SupplierSource {
        SupplierSource {
            id: uuid::Uuid::new_v4(),
            name: "Test supplier".to_owned(),
            provider: "fake".to_owned(),
            enabled: true,
            sync_interval_minutes: Some(60),
            credential_username: None,
            has_token: false,
            last_synced_at: None,
        }
    }

    #[test]
    fn repository_errors_map_to_stable_catalog_outcomes() {
        assert!(matches!(
            repository_error(CatalogRepositoryError::SourceConflict),
            CatalogError::Conflict
        ));
        assert!(matches!(
            repository_error(CatalogRepositoryError::SourceInUse),
            CatalogError::Conflict
        ));
        assert!(matches!(
            repository_error(CatalogRepositoryError::SyncAlreadyRunning),
            CatalogError::Conflict
        ));
        assert!(matches!(
            repository_error(CatalogRepositoryError::CredentialEncryptionNotConfigured),
            CatalogError::InvalidInput
        ));
        assert!(matches!(
            repository_error(CatalogRepositoryError::SyncLeaseLost),
            CatalogError::Internal(_)
        ));
        assert!(matches!(
            repository_error(CatalogRepositoryError::Unexpected(anyhow::anyhow!(
                "database unavailable"
            ))),
            CatalogError::Internal(_)
        ));
    }

    fn sync_service(
        repository: Arc<FakeCatalogRepository>,
        provider_fails: bool,
    ) -> CatalogService {
        CatalogService::new(
            repository,
            vec![Arc::new(FakeProvider {
                fails: provider_fails,
            })],
        )
    }

    #[tokio::test]
    async fn product_history_rejects_limits_outside_one_to_one_hundred() {
        let repository = Arc::new(FakeCatalogRepository::with_history(Some(Vec::new())));
        let service = service(repository.clone());

        assert!(matches!(
            service.product_history(uuid::Uuid::new_v4(), 0).await,
            Err(CatalogError::InvalidInput)
        ));
        assert!(matches!(
            service.product_history(uuid::Uuid::new_v4(), 101).await,
            Err(CatalogError::InvalidInput)
        ));
        assert_eq!(repository.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn product_alerts_validate_and_bound_the_threshold_and_result_count() {
        let repository = Arc::new(FakeCatalogRepository::with_history(None));
        let service = service(repository.clone());

        assert!(matches!(
            service.product_alerts(0).await,
            Err(CatalogError::InvalidInput)
        ));
        assert!(matches!(
            service.product_alerts(101).await,
            Err(CatalogError::InvalidInput)
        ));
        assert_eq!(repository.calls.load(Ordering::SeqCst), 0);

        service
            .product_alerts(10)
            .await
            .expect("valid alert query succeeds");
        assert_eq!(repository.last_threshold.load(Ordering::SeqCst), 10);
        assert_eq!(repository.last_limit.load(Ordering::SeqCst), 100);
    }

    #[tokio::test]
    async fn product_history_returns_observations_and_bounds_the_repository_query() {
        let observation = ProductChange {
            id: uuid::Uuid::new_v4(),
            product_id: uuid::Uuid::new_v4(),
            is_initial: true,
            previous_price_minor: None,
            price_minor: 1250,
            previous_currency: None,
            currency: "USD".to_owned(),
            previous_stock: None,
            stock: Some(5),
            changed_at: OffsetDateTime::now_utc(),
        };
        let expected = vec![observation];
        let repository = Arc::new(FakeCatalogRepository::with_history(Some(expected.clone())));
        let service = service(repository.clone());

        let result = service
            .product_history(uuid::Uuid::new_v4(), 100)
            .await
            .expect("history query succeeds");

        assert_eq!(result.len(), expected.len());
        assert_eq!(result[0].price_minor, expected[0].price_minor);
        assert_eq!(repository.last_limit.load(Ordering::SeqCst), 100);
        assert_eq!(repository.calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn product_history_maps_missing_products_to_not_found() {
        let repository = Arc::new(FakeCatalogRepository::with_history(None));
        let service = service(repository);

        assert!(matches!(
            service.product_history(uuid::Uuid::new_v4(), 50).await,
            Err(CatalogError::NotFound)
        ));
    }

    #[tokio::test]
    async fn product_history_maps_repository_failures_to_internal_errors() {
        let mut fake = FakeCatalogRepository::with_history(None);
        fake.fail_history = true;
        let repository = Arc::new(fake);
        let service = service(repository);

        assert!(matches!(
            service.product_history(uuid::Uuid::new_v4(), 50).await,
            Err(CatalogError::Internal(_))
        ));
    }

    #[tokio::test]
    async fn sync_fetch_failures_are_recorded_and_return_provider_unavailable() {
        let repository =
            Arc::new(FakeCatalogRepository::with_history(None).with_source(sync_source()));
        let service = sync_service(repository.clone(), true);

        assert!(matches!(
            service.synchronize_source("fake").await,
            Err(CatalogError::ProviderUnavailable)
        ));
        assert_eq!(
            *repository.failures.lock().expect("failure list lock"),
            vec!["provider_unavailable"]
        );
    }

    #[tokio::test]
    async fn sync_commit_failures_are_recorded_instead_of_leaving_a_running_run() {
        let repository = Arc::new(FakeCatalogRepository {
            fail_complete: true,
            ..FakeCatalogRepository::with_history(None).with_source(sync_source())
        });
        let service = sync_service(repository.clone(), false);

        assert!(matches!(
            service.synchronize_source("fake").await,
            Err(CatalogError::Internal(_))
        ));
        assert_eq!(
            *repository.failures.lock().expect("failure list lock"),
            vec!["catalog_write_failed"]
        );
    }

    #[tokio::test]
    async fn successful_sync_returns_product_change_counts() {
        let repository =
            Arc::new(FakeCatalogRepository::with_history(None).with_source(sync_source()));
        let service = sync_service(repository.clone(), false);

        let summary = service
            .synchronize_source("fake")
            .await
            .expect("sync succeeds");

        assert_eq!(
            summary,
            SyncSummary {
                fetched_count: 3,
                created_count: 1,
                updated_count: 1,
                unchanged_count: 1,
            }
        );
        assert!(
            repository
                .failures
                .lock()
                .expect("failure list lock")
                .is_empty()
        );
        assert_eq!(repository.last_attempt.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn retries_failed_syncs_with_bounded_progressive_delays() {
        let now = OffsetDateTime::UNIX_EPOCH + TimeDuration::hours(1);
        let failed_first_attempt = sync_run(
            "failed",
            1,
            now - TimeDuration::seconds(30),
            Some(now - TimeDuration::seconds(30)),
            None,
        );
        assert_eq!(
            next_scheduled_attempt(Some(&failed_first_attempt), now, None),
            None
        );
        assert_eq!(
            next_scheduled_attempt(
                Some(&failed_first_attempt),
                now + TimeDuration::seconds(30),
                None
            ),
            Some(2)
        );

        let failed_second_attempt = sync_run(
            "failed",
            2,
            now - TimeDuration::minutes(5),
            Some(now - TimeDuration::minutes(5)),
            None,
        );
        assert_eq!(
            next_scheduled_attempt(Some(&failed_second_attempt), now, None),
            Some(3)
        );

        let failed_final_attempt = sync_run(
            "failed",
            3,
            now - TimeDuration::hours(1),
            Some(now - TimeDuration::hours(1)),
            None,
        );
        assert_eq!(
            next_scheduled_attempt(Some(&failed_final_attempt), now, None),
            None
        );
        assert_eq!(
            next_scheduled_attempt(
                Some(&failed_final_attempt),
                now,
                Some(TimeDuration::minutes(60))
            ),
            Some(1)
        );
    }

    #[test]
    fn expired_sync_leases_are_retried_but_live_leases_are_not() {
        let now = OffsetDateTime::UNIX_EPOCH + TimeDuration::hours(2);
        let live_run = sync_run(
            "running",
            1,
            now,
            None,
            Some(now + TimeDuration::minutes(5)),
        );
        assert_eq!(next_scheduled_attempt(Some(&live_run), now, None), None);

        let expired_run = sync_run(
            "running",
            1,
            now - TimeDuration::minutes(6),
            None,
            Some(now - TimeDuration::minutes(1)),
        );
        assert_eq!(
            next_scheduled_attempt(Some(&expired_run), now, None),
            Some(2)
        );
    }
}
