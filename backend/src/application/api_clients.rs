use std::sync::Arc;

use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::domain::api_client::{API_CLIENT_SCOPES, ApiClient, ApiClientRepository};

pub struct CreatedApiClient {
    pub client: ApiClient,
    pub secret: String,
}

pub struct IssuedApiToken {
    pub access_token: String,
    pub expires_in: u64,
    pub scopes: Vec<String>,
}

pub struct ApiClientService {
    repository: Arc<dyn ApiClientRepository>,
}

impl ApiClientService {
    pub fn new(repository: Arc<dyn ApiClientRepository>) -> Self {
        Self { repository }
    }

    pub async fn list(&self, owner: Uuid) -> anyhow::Result<Vec<ApiClient>> {
        self.repository.list_api_clients(owner).await
    }

    pub async fn create(
        &self,
        owner: Uuid,
        name: &str,
        scopes: Vec<String>,
    ) -> anyhow::Result<CreatedApiClient> {
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 100
            || scopes.is_empty()
            || scopes
                .iter()
                .any(|scope| !API_CLIENT_SCOPES.contains(&scope.as_str()))
            || scopes
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != scopes.len()
        {
            anyhow::bail!("invalid_input");
        }
        let client_id = format!("cli_{}", &Uuid::new_v4().simple().to_string()[..16]);
        let secret = random_secret();
        let client = self
            .repository
            .create_api_client(owner, &client_id, name, &hash(&secret), &scopes)
            .await?;
        Ok(CreatedApiClient { client, secret })
    }

    pub async fn revoke(&self, owner: Uuid, id: Uuid) -> anyhow::Result<()> {
        if self.repository.revoke_api_client(owner, id).await? {
            Ok(())
        } else {
            anyhow::bail!("not_found")
        }
    }

    pub async fn token(&self, client_id: &str, secret: &str) -> anyhow::Result<IssuedApiToken> {
        let access_token = random_secret();
        let scopes = self
            .repository
            .issue_api_token(
                client_id,
                &hash(secret),
                &hash(&access_token),
                OffsetDateTime::now_utc() + Duration::hours(1),
            )
            .await?
            .ok_or_else(|| anyhow::anyhow!("unauthenticated"))?;
        Ok(IssuedApiToken {
            access_token,
            expires_in: 3600,
            scopes,
        })
    }

    pub async fn authenticate(&self, token: &str) -> anyhow::Result<Vec<String>> {
        self.repository
            .find_api_access(&hash(token))
            .await?
            .ok_or_else(|| anyhow::anyhow!("unauthenticated"))
    }
}

fn hash(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}
fn random_secret() -> String {
    format!("sec_{}", Uuid::new_v4().simple())
}
