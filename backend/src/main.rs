use std::{net::SocketAddr, str::FromStr, sync::Arc, time::Duration};

use sqlx::postgres::PgPoolOptions;
use supplier_sync::infrastructure::{
    http, mcp_http,
    mcp_oauth::PostgresMcpOAuthRepository,
    persistence::PostgresCatalogRepository,
    providers::{DummyJson, FakeStore},
    secrets::CredentialCipher,
};
use supplier_sync::{
    application::{
        api_clients::ApiClientService,
        auth::{AuthRepository, AuthService},
        catalog::{CatalogRepository, CatalogService, ProductProvider},
        mcp_oauth::McpOAuthService,
    },
    domain::api_client::ApiClientRepository as ApiClientRepositoryPort,
    infrastructure::security::{Argon2Passwords, RandomSessionTokens},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            std::env::var("RUST_LOG")
                .unwrap_or_else(|_| "supplier_sync=info,tower_http=info".into()),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL")?;
    let bind = std::env::var("SUPPLIER_SYNC_API_BIND").unwrap_or_else(|_| "0.0.0.0:8000".into());
    let bind = SocketAddr::from_str(&bind)?;
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&database_url)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;

    let credential_cipher = CredentialCipher::from_env()?;
    let mcp_oauth_repository = Arc::new(PostgresMcpOAuthRepository::new(pool.clone()));
    let repository = PostgresCatalogRepository::new(pool, credential_cipher);
    repository.ensure_demo_source().await?;
    let auth_repository: Arc<dyn AuthRepository> = Arc::new(repository.clone());
    let auth = Arc::new(AuthService::new(
        auth_repository,
        Arc::new(Argon2Passwords),
        Arc::new(RandomSessionTokens),
    ));
    let admin_email =
        std::env::var("SUPPLIER_SYNC_ADMIN_EMAIL").unwrap_or_else(|_| "admin@localhost".into());
    let admin_password = std::env::var("SUPPLIER_SYNC_ADMIN_PASSWORD")
        .unwrap_or_else(|_| "change-this-admin-password".into());
    auth.ensure_admin(&admin_email, &admin_password).await?;
    let providers: Vec<Arc<dyn ProductProvider>> =
        vec![Arc::new(DummyJson::new()?), Arc::new(FakeStore::new()?)];
    let catalog_repository: Arc<dyn CatalogRepository> = Arc::new(repository.clone());
    let catalog = Arc::new(CatalogService::new(catalog_repository, providers));
    catalog.clone().start_scheduler();
    let api_client_repository: Arc<dyn ApiClientRepositoryPort> = Arc::new(repository);
    let api_clients = Arc::new(ApiClientService::new(api_client_repository));
    let cookie_secure = std::env::var("SUPPLIER_SYNC_COOKIE_SECURE")
        .is_ok_and(|value| value.eq_ignore_ascii_case("true"));
    let mcp_oauth = Arc::new(McpOAuthService::new(mcp_oauth_repository));
    let app = http::router(catalog.clone(), api_clients, auth.clone(), cookie_secure)
        .merge(mcp_http::router(catalog, auth, mcp_oauth))
        .layer(
            tower_http::trace::TraceLayer::new_for_http().make_span_with(
                |request: &axum::http::Request<axum::body::Body>| {
                    tracing::info_span!(
                        "http_request",
                        method = %request.method(),
                        path = %request.uri().path()
                    )
                },
            ),
        );

    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(address = %bind, "supplier sync API listening");
    axum::serve(listener, app).await?;
    Ok(())
}
