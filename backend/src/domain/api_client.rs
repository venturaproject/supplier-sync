use chrono::{DateTime, Utc};
use uuid::Uuid;

pub const API_CLIENT_SCOPES: &[&str] = &["catalog:read"];

#[derive(Clone, Debug, serde::Serialize)]
pub struct ApiClient {
    pub id: Uuid,
    pub client_id: String,
    pub name: String,
    pub scopes: Vec<String>,
    pub active: bool,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}

#[async_trait::async_trait]
pub trait ApiClientRepository: Send + Sync {
    async fn list_api_clients(&self, owner_id: Uuid) -> anyhow::Result<Vec<ApiClient>>;
    async fn create_api_client(
        &self,
        owner_id: Uuid,
        client_id: &str,
        name: &str,
        secret_hash: &str,
        scopes: &[String],
    ) -> anyhow::Result<ApiClient>;
    async fn revoke_api_client(&self, owner_id: Uuid, id: Uuid) -> anyhow::Result<bool>;
    async fn issue_api_token(
        &self,
        client_id: &str,
        secret_hash: &str,
        token_hash: &str,
        expires_at: DateTime<Utc>,
    ) -> anyhow::Result<Option<Vec<String>>>;
    async fn find_api_access(&self, token_hash: &str) -> anyhow::Result<Option<Vec<String>>>;
}
