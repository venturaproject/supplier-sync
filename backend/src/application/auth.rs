use std::sync::Arc;

use serde::Serialize;
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
pub struct Account {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub active: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AccessRole {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub system: bool,
    pub user_count: i64,
    pub permissions: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AccessPermission {
    pub name: String,
    pub description: String,
    pub group_name: String,
}

#[derive(Clone, Debug)]
pub struct Credentials {
    pub account: Account,
    pub password_hash: String,
}

#[async_trait::async_trait]
pub trait AuthRepository: Send + Sync {
    async fn find_credentials(&self, email: &str) -> anyhow::Result<Option<Credentials>>;
    async fn find_session(&self, token_hash: &str) -> anyhow::Result<Option<Account>>;
    async fn create_session(&self, token_hash: &str, user_id: Uuid) -> anyhow::Result<()>;
    async fn delete_session(&self, token_hash: &str) -> anyhow::Result<()>;
    async fn create_admin(
        &self,
        email: &str,
        display_name: &str,
        password_hash: &str,
    ) -> anyhow::Result<()>;
    async fn create_user(
        &self,
        email: &str,
        display_name: &str,
        password_hash: &str,
        actor: Uuid,
    ) -> anyhow::Result<Account>;
    async fn list_users(&self) -> anyhow::Result<Vec<Account>>;
    async fn update_user(
        &self,
        id: Uuid,
        email: &str,
        display_name: &str,
        actor: Uuid,
    ) -> anyhow::Result<Option<Account>>;
    async fn set_user_active(&self, id: Uuid, active: bool, actor: Uuid) -> anyhow::Result<bool>;
    async fn change_password(&self, id: Uuid, password_hash: &str) -> anyhow::Result<bool>;
    async fn get_avatar(&self, id: Uuid) -> anyhow::Result<Option<(Vec<u8>, String)>>;
    async fn save_avatar(&self, id: Uuid, content_type: &str, data: &[u8]) -> anyhow::Result<bool>;
    async fn list_roles(&self) -> anyhow::Result<Vec<AccessRole>>;
    async fn list_permissions(&self) -> anyhow::Result<Vec<AccessPermission>>;
    async fn save_role(
        &self,
        id: Option<Uuid>,
        name: &str,
        description: &str,
        permissions: &[String],
    ) -> anyhow::Result<AccessRole>;
    async fn delete_role(&self, id: Uuid) -> anyhow::Result<bool>;
    async fn user_roles(&self, id: Uuid) -> anyhow::Result<Vec<AccessRole>>;
    async fn assign_roles(&self, id: Uuid, role_ids: &[Uuid], actor: Uuid) -> anyhow::Result<bool>;
    async fn user_activity(&self, id: Uuid) -> anyhow::Result<serde_json::Value>;
}

pub trait Passwords: Send + Sync {
    fn hash(&self, password: &str) -> anyhow::Result<String>;
    fn verify(&self, password: &str, hash: &str) -> bool;
}

pub trait SessionTokens: Send + Sync {
    fn generate(&self) -> String;
}

pub struct AuthService {
    repository: Arc<dyn AuthRepository>,
    passwords: Arc<dyn Passwords>,
    tokens: Arc<dyn SessionTokens>,
}

impl AuthService {
    pub fn new(
        repository: Arc<dyn AuthRepository>,
        passwords: Arc<dyn Passwords>,
        tokens: Arc<dyn SessionTokens>,
    ) -> Self {
        Self {
            repository,
            passwords,
            tokens,
        }
    }

    pub async fn ensure_admin(&self, email: &str, password: &str) -> anyhow::Result<()> {
        let email =
            normalize_email(email).ok_or_else(|| anyhow::anyhow!("Invalid initial admin email"))?;
        anyhow::ensure!(
            password.chars().count() >= 12,
            "Initial admin password must contain at least 12 characters"
        );
        let password_hash = self.passwords.hash(password)?;
        let display_name = email.split('@').next().unwrap_or("Admin");
        self.repository
            .create_admin(&email, display_name, &password_hash)
            .await
    }

    pub async fn login(&self, email: &str, password: &str) -> anyhow::Result<(Account, String)> {
        let email = normalize_email(email).ok_or_else(|| anyhow::anyhow!("unauthenticated"))?;
        let credentials = self
            .repository
            .find_credentials(&email)
            .await?
            .filter(|record| self.passwords.verify(password, &record.password_hash))
            .ok_or_else(|| anyhow::anyhow!("unauthenticated"))?;
        let token = self.tokens.generate();
        self.repository
            .create_session(&hash_token(&token), credentials.account.id)
            .await?;
        Ok((credentials.account, token))
    }

    pub async fn current_account(&self, token: &str) -> anyhow::Result<Account> {
        self.repository
            .find_session(&hash_token(token))
            .await?
            .ok_or_else(|| anyhow::anyhow!("unauthenticated"))
    }

    pub async fn avatar(&self, actor: &Account) -> anyhow::Result<Option<(Vec<u8>, String)>> {
        self.repository.get_avatar(actor.id).await
    }

    pub async fn user_avatar(
        &self,
        actor: &Account,
        user_id: Uuid,
    ) -> anyhow::Result<Option<(Vec<u8>, String)>> {
        ensure_permission(actor, "users:read")?;
        self.repository.get_avatar(user_id).await
    }

    pub async fn save_avatar(
        &self,
        actor: &Account,
        content_type: &str,
        data: &[u8],
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            matches!(content_type, "image/png" | "image/jpeg" | "image/webp")
                && !data.is_empty()
                && data.len() <= 1024 * 1024,
            "invalid_input"
        );
        anyhow::ensure!(
            self.repository
                .save_avatar(actor.id, content_type, data)
                .await?,
            "account_not_found"
        );
        Ok(())
    }

    pub async fn list_users(&self, actor: &Account) -> anyhow::Result<Vec<Account>> {
        ensure_permission(actor, "users:read")?;
        self.repository.list_users().await
    }

    pub async fn update_user(
        &self,
        actor: &Account,
        id: Uuid,
        email: &str,
        display_name: &str,
    ) -> anyhow::Result<Account> {
        ensure_permission(actor, "users:write")?;
        let email = normalize_email(email).ok_or_else(|| anyhow::anyhow!("invalid_input"))?;
        let display_name = display_name.trim();
        anyhow::ensure!(
            !display_name.is_empty() && display_name.chars().count() <= 120,
            "invalid_input"
        );
        self.repository
            .update_user(id, &email, display_name, actor.id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("account_not_found"))
    }

    pub async fn set_user_active(
        &self,
        actor: &Account,
        id: Uuid,
        active: bool,
    ) -> anyhow::Result<()> {
        ensure_permission(actor, "users:write")?;
        anyhow::ensure!(actor.id != id || active, "invalid_input");
        anyhow::ensure!(
            self.repository
                .set_user_active(id, active, actor.id)
                .await?,
            "account_not_found"
        );
        Ok(())
    }

    pub async fn change_password(
        &self,
        actor: &Account,
        current: &str,
        new: &str,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(new.chars().count() >= 12 && current != new, "invalid_input");
        self.repository
            .find_credentials(&actor.email)
            .await?
            .filter(|record| self.passwords.verify(current, &record.password_hash))
            .ok_or_else(|| anyhow::anyhow!("unauthenticated"))?;
        let hash = self.passwords.hash(new)?;
        anyhow::ensure!(
            self.repository.change_password(actor.id, &hash).await?,
            "account_not_found"
        );
        Ok(())
    }

    pub async fn roles(&self, actor: &Account) -> anyhow::Result<Vec<AccessRole>> {
        ensure_permission(actor, "roles:read")?;
        self.repository.list_roles().await
    }

    pub async fn permissions(&self, actor: &Account) -> anyhow::Result<Vec<AccessPermission>> {
        ensure_permission(actor, "roles:read")?;
        self.repository.list_permissions().await
    }

    pub async fn save_role(
        &self,
        actor: &Account,
        id: Option<Uuid>,
        name: &str,
        description: &str,
        permissions: &[String],
    ) -> anyhow::Result<AccessRole> {
        ensure_permission(actor, "roles:write")?;
        let name = name.trim().to_ascii_uppercase();
        if id.is_none() {
            anyhow::ensure!(
                !name.is_empty()
                    && name.len() <= 60
                    && name.chars().all(|c| c.is_ascii_uppercase()
                        || c.is_ascii_digit()
                        || c == '_'
                        || c == '-'),
                "invalid_input"
            );
        }
        anyhow::ensure!(
            description.chars().count() <= 250 && permissions.len() <= 100,
            "invalid_input"
        );
        let available: Vec<String> = self
            .repository
            .list_permissions()
            .await?
            .into_iter()
            .map(|permission| permission.name)
            .collect();
        anyhow::ensure!(
            permissions
                .iter()
                .all(|permission| available.contains(permission)),
            "invalid_input"
        );
        self.repository
            .save_role(id, &name, description.trim(), permissions)
            .await
    }

    pub async fn delete_role(&self, actor: &Account, id: Uuid) -> anyhow::Result<()> {
        ensure_permission(actor, "roles:write")?;
        anyhow::ensure!(self.repository.delete_role(id).await?, "not_found");
        Ok(())
    }

    pub async fn user_roles(&self, actor: &Account, id: Uuid) -> anyhow::Result<Vec<AccessRole>> {
        ensure_permission(actor, "users:read")?;
        self.repository.user_roles(id).await
    }

    pub async fn assign_roles(
        &self,
        actor: &Account,
        id: Uuid,
        role_ids: &[Uuid],
    ) -> anyhow::Result<()> {
        ensure_permission(actor, "users:write")?;
        anyhow::ensure!(
            actor.id != id && !role_ids.is_empty() && role_ids.len() <= 20,
            "invalid_input"
        );
        anyhow::ensure!(
            self.repository.assign_roles(id, role_ids, actor.id).await?,
            "account_not_found"
        );
        Ok(())
    }

    pub async fn user_activity(
        &self,
        actor: &Account,
        id: Uuid,
    ) -> anyhow::Result<serde_json::Value> {
        ensure_permission(actor, "users:read")?;
        self.repository.user_activity(id).await
    }

    pub async fn logout(&self, token: Option<&str>) -> anyhow::Result<()> {
        if let Some(token) = token {
            self.repository.delete_session(&hash_token(token)).await?;
        }
        Ok(())
    }

    pub async fn create_user(
        &self,
        actor: &Account,
        email: &str,
        display_name: &str,
        password: &str,
    ) -> anyhow::Result<Account> {
        ensure_permission(actor, "users:write")?;
        let email = normalize_email(email).ok_or_else(|| anyhow::anyhow!("invalid_input"))?;
        let display_name = display_name.trim();
        anyhow::ensure!(
            !display_name.is_empty()
                && display_name.chars().count() <= 120
                && password.chars().count() >= 12,
            "invalid_input"
        );
        let password_hash = self.passwords.hash(password)?;
        self.repository
            .create_user(&email, display_name, &password_hash, actor.id)
            .await
    }
}

fn ensure_permission(actor: &Account, permission: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        actor
            .permissions
            .iter()
            .any(|granted| granted == permission),
        "forbidden"
    );
    Ok(())
}

pub fn normalize_email(email: &str) -> Option<String> {
    let email = email.trim().to_lowercase();
    let (local, domain) = email.split_once('@')?;
    (!local.is_empty()
        && !domain.is_empty()
        && !email.chars().any(char::is_whitespace)
        && email.len() <= 254)
        .then_some(email)
}

fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub const SESSION_TTL_SECONDS: i64 = 7 * 24 * 60 * 60;
pub fn session_expiry() -> OffsetDateTime {
    OffsetDateTime::now_utc() + Duration::seconds(SESSION_TTL_SECONDS)
}
