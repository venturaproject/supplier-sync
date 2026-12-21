use std::collections::BTreeMap;

use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::infrastructure::secrets::{CredentialCipher, CredentialCipherError};
use crate::{
    application::auth::{
        AccessPermission, AccessRole, Account, AuthRepository, Credentials, session_expiry,
    },
    application::catalog::{
        CatalogRepository, CatalogRepositoryError, CatalogRepositoryResult, SourceCredentials,
    },
    domain::api_client::{ApiClient, ApiClientRepository},
    domain::catalog::{
        NormalizedProduct, Product, ProductAlert, ProductAlertKind, ProductChange, SupplierSource,
        SyncRun, SyncSummary,
    },
};

impl From<sqlx::Error> for CatalogRepositoryError {
    fn from(error: sqlx::Error) -> Self {
        Self::Unexpected(error.into())
    }
}

impl From<CredentialCipherError> for CatalogRepositoryError {
    fn from(error: CredentialCipherError) -> Self {
        match error {
            CredentialCipherError::NotConfigured => Self::CredentialEncryptionNotConfigured,
            other => Self::Unexpected(anyhow::Error::new(other)),
        }
    }
}

#[derive(Clone)]
pub struct PostgresCatalogRepository {
    pool: PgPool,
    credential_cipher: CredentialCipher,
}

#[async_trait::async_trait]
impl ApiClientRepository for PostgresCatalogRepository {
    async fn list_api_clients(&self, owner_id: Uuid) -> anyhow::Result<Vec<ApiClient>> {
        let rows = sqlx::query("SELECT id,client_id,name,scopes,active,created_at,last_used_at FROM app_api_clients WHERE owner_id=$1 ORDER BY created_at DESC")
            .bind(owner_id).fetch_all(&self.pool).await?;
        rows.iter().map(api_client_from_row).collect()
    }

    async fn create_api_client(
        &self,
        owner_id: Uuid,
        client_id: &str,
        name: &str,
        secret_hash: &str,
        scopes: &[String],
    ) -> anyhow::Result<ApiClient> {
        let row = sqlx::query("INSERT INTO app_api_clients(owner_id,client_id,name,secret_hash,scopes) SELECT $1,$2,$3,$4,$5 WHERE EXISTS(SELECT 1 FROM app_users WHERE id=$1 AND active=TRUE) RETURNING id,client_id,name,scopes,active,created_at,last_used_at")
            .bind(owner_id).bind(client_id).bind(name).bind(secret_hash).bind(scopes)
            .fetch_one(&self.pool).await?;
        api_client_from_row(&row)
    }

    async fn revoke_api_client(&self, owner_id: Uuid, id: Uuid) -> anyhow::Result<bool> {
        let result = sqlx::query(
            "UPDATE app_api_clients SET active=FALSE WHERE id=$1 AND owner_id=$2 AND active=TRUE",
        )
        .bind(id)
        .bind(owner_id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    async fn issue_api_token(
        &self,
        client_id: &str,
        secret_hash: &str,
        token_hash: &str,
        expires_at: OffsetDateTime,
    ) -> anyhow::Result<Option<Vec<String>>> {
        let mut tx = self.pool.begin().await?;
        let scopes = sqlx::query_scalar::<_, Vec<String>>("SELECT scopes FROM app_api_clients WHERE client_id=$1 AND secret_hash=$2 AND active=TRUE AND EXISTS(SELECT 1 FROM app_users WHERE id=owner_id AND active=TRUE) FOR UPDATE")
            .bind(client_id).bind(secret_hash).fetch_optional(&mut *tx).await?;
        if let Some(ref scopes) = scopes {
            sqlx::query("UPDATE app_api_clients SET last_used_at=now() WHERE client_id=$1")
                .bind(client_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO app_api_access_tokens(token_hash,client_id,scopes,expires_at) SELECT $1,id,$2,$3 FROM app_api_clients WHERE client_id=$4")
                .bind(token_hash).bind(scopes).bind(expires_at).bind(client_id).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(scopes)
    }

    async fn find_api_access(&self, token_hash: &str) -> anyhow::Result<Option<Vec<String>>> {
        sqlx::query_scalar("SELECT t.scopes FROM app_api_access_tokens t JOIN app_api_clients c ON c.id=t.client_id JOIN app_users u ON u.id=c.owner_id WHERE t.token_hash=$1 AND t.expires_at>now() AND c.active=TRUE AND u.active=TRUE")
            .bind(token_hash).fetch_optional(&self.pool).await.map_err(Into::into)
    }
}

fn api_client_from_row(row: &sqlx::postgres::PgRow) -> anyhow::Result<ApiClient> {
    Ok(ApiClient {
        id: row.try_get("id")?,
        client_id: row.try_get("client_id")?,
        name: row.try_get("name")?,
        scopes: row.try_get("scopes")?,
        active: row.try_get("active")?,
        created_at: row.try_get("created_at")?,
        last_used_at: row.try_get("last_used_at")?,
    })
}
impl PostgresCatalogRepository {
    pub fn new(pool: PgPool, credential_cipher: CredentialCipher) -> Self {
        Self {
            pool,
            credential_cipher,
        }
    }

    pub async fn ensure_demo_source(&self) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO supplier_sources(name,provider,enabled,sync_interval_minutes) VALUES('DummyJSON demo','dummyjson',TRUE,60),('FakeStore demo','fakestore',TRUE,60) ON CONFLICT(provider) DO NOTHING",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl AuthRepository for PostgresCatalogRepository {
    async fn find_credentials(&self, email: &str) -> anyhow::Result<Option<Credentials>> {
        let row = sqlx::query("SELECT u.id,u.email,u.display_name,u.password_hash,u.role,u.active,u.created_at,ARRAY(SELECT r.name FROM app_user_roles ur JOIN app_roles r ON r.id=ur.role_id WHERE ur.user_id=u.id ORDER BY r.name) AS roles,ARRAY(SELECT DISTINCT rp.permission_name FROM app_user_roles ur JOIN app_role_permissions rp ON rp.role_id=ur.role_id WHERE ur.user_id=u.id ORDER BY rp.permission_name) AS permissions FROM app_users u WHERE u.email=$1 AND u.active=TRUE")
            .bind(email).fetch_optional(&self.pool).await?;
        row.map(|row| {
            Ok(Credentials {
                account: account_from_row(&row)?,
                password_hash: row.try_get("password_hash")?,
            })
        })
        .transpose()
    }

    async fn find_session(&self, token_hash: &str) -> anyhow::Result<Option<Account>> {
        let row = sqlx::query("SELECT u.id,u.email,u.display_name,u.role,u.active,u.created_at,ARRAY(SELECT r.name FROM app_user_roles ur JOIN app_roles r ON r.id=ur.role_id WHERE ur.user_id=u.id ORDER BY r.name) AS roles,ARRAY(SELECT DISTINCT rp.permission_name FROM app_user_roles ur JOIN app_role_permissions rp ON rp.role_id=ur.role_id WHERE ur.user_id=u.id ORDER BY rp.permission_name) AS permissions FROM app_sessions s JOIN app_users u ON u.id=s.user_id WHERE s.token_hash=$1 AND s.expires_at>now() AND u.active=TRUE")
            .bind(token_hash).fetch_optional(&self.pool).await?;
        row.map(|row| account_from_row(&row)).transpose()
    }

    async fn create_session(&self, token_hash: &str, user_id: Uuid) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO app_sessions(token_hash,user_id,expires_at) VALUES($1,$2,$3)")
            .bind(token_hash)
            .bind(user_id)
            .bind(session_expiry())
            .execute(&mut *tx)
            .await?;
        add_activity(
            &mut tx,
            user_id,
            Some(user_id),
            "session_started",
            serde_json::json!({}),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn delete_session(&self, token_hash: &str) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        let user_id: Option<Uuid> =
            sqlx::query_scalar("DELETE FROM app_sessions WHERE token_hash=$1 RETURNING user_id")
                .bind(token_hash)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(user_id) = user_id {
            add_activity(
                &mut tx,
                user_id,
                Some(user_id),
                "session_ended",
                serde_json::json!({}),
            )
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn create_admin(
        &self,
        email: &str,
        display_name: &str,
        password_hash: &str,
    ) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        let user_id: Uuid = sqlx::query_scalar("INSERT INTO app_users(email,display_name,password_hash,role) VALUES($1,$2,$3,'admin') ON CONFLICT(email) DO UPDATE SET email=EXCLUDED.email RETURNING id")
            .bind(email).bind(display_name).bind(password_hash).fetch_one(&mut *tx).await?;
        sqlx::query("INSERT INTO app_user_roles(user_id,role_id) SELECT $1,id FROM app_roles WHERE name='ADMIN' ON CONFLICT DO NOTHING")
            .bind(user_id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn create_user(
        &self,
        email: &str,
        display_name: &str,
        password_hash: &str,
        actor: Uuid,
    ) -> anyhow::Result<Account> {
        let row = sqlx::query("INSERT INTO app_users(email,display_name,password_hash,role) VALUES($1,$2,$3,'user') RETURNING id")
            .bind(email).bind(display_name).bind(password_hash).fetch_one(&self.pool).await
            .map_err(|error| {
                if error.as_database_error().is_some_and(|database| database.is_unique_violation()) {
                    anyhow::anyhow!("account_conflict")
                } else {
                    anyhow::Error::from(error)
                }
            })?;
        let id: Uuid = row.try_get("id")?;
        sqlx::query("INSERT INTO app_user_roles(user_id,role_id) SELECT $1,id FROM app_roles WHERE name='USER'")
            .bind(id).execute(&self.pool).await?;
        add_activity_pool(
            &self.pool,
            id,
            Some(actor),
            "user_created",
            serde_json::json!({}),
        )
        .await?;
        fetch_account(&self.pool, id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Created user disappeared"))
    }

    async fn list_users(&self) -> anyhow::Result<Vec<Account>> {
        let rows = sqlx::query(&format!(
            "SELECT {ACCOUNT_FIELDS} FROM app_users u ORDER BY u.created_at DESC"
        ))
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(account_from_row).collect()
    }

    async fn update_user(
        &self,
        id: Uuid,
        email: &str,
        display_name: &str,
        actor: Uuid,
    ) -> anyhow::Result<Option<Account>> {
        let mut tx = self.pool.begin().await?;
        let old = sqlx::query("SELECT email,display_name FROM app_users WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(old) = old else {
            return Ok(None);
        };
        let old_email: String = old.try_get("email")?;
        let old_name: String = old.try_get("display_name")?;
        sqlx::query("UPDATE app_users SET email=$2,display_name=$3 WHERE id=$1")
            .bind(id)
            .bind(email)
            .bind(display_name)
            .execute(&mut *tx)
            .await
            .map_err(|error| {
                if error
                    .as_database_error()
                    .is_some_and(|db| db.is_unique_violation())
                {
                    anyhow::anyhow!("account_conflict")
                } else {
                    anyhow::Error::from(error)
                }
            })?;
        let changed = [
            (old_email != email).then_some("email"),
            (old_name != display_name).then_some("display_name"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
        if !changed.is_empty() {
            add_activity(
                &mut tx,
                id,
                Some(actor),
                "user_profile_updated",
                serde_json::json!({"changed_fields":changed}),
            )
            .await?;
        }
        tx.commit().await?;
        fetch_account(&self.pool, id).await
    }

    async fn set_user_active(&self, id: Uuid, active: bool, actor: Uuid) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        let user = sqlx::query("SELECT role,active FROM app_users WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(user) = user else {
            return Ok(false);
        };
        let role: String = user.try_get("role")?;
        let was_active: bool = user.try_get("active")?;
        if !active && role == "admin" {
            let count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM app_users WHERE role='admin' AND active=TRUE",
            )
            .fetch_one(&mut *tx)
            .await?;
            anyhow::ensure!(count > 1, "cannot_deactivate_last_admin");
        }
        sqlx::query("UPDATE app_users SET active=$2 WHERE id=$1")
            .bind(id)
            .bind(active)
            .execute(&mut *tx)
            .await?;
        if was_active != active {
            add_activity(
                &mut tx,
                id,
                Some(actor),
                if active {
                    "user_activated"
                } else {
                    "user_deactivated"
                },
                serde_json::json!({}),
            )
            .await?;
        }
        if !active {
            let deleted: i64 = sqlx::query("DELETE FROM app_sessions WHERE user_id=$1")
                .bind(id)
                .execute(&mut *tx)
                .await?
                .rows_affected() as i64;
            if deleted > 0 {
                add_activity(
                    &mut tx,
                    id,
                    Some(actor),
                    "sessions_revoked",
                    serde_json::json!({"count":deleted,"reason":"user_deactivated"}),
                )
                .await?;
            }
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn change_password(&self, id: Uuid, password_hash: &str) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        let result =
            sqlx::query("UPDATE app_users SET password_hash=$2 WHERE id=$1 AND active=TRUE")
                .bind(id)
                .bind(password_hash)
                .execute(&mut *tx)
                .await?;
        if result.rows_affected() == 0 {
            return Ok(false);
        }
        let count = sqlx::query("DELETE FROM app_sessions WHERE user_id=$1")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        add_activity(
            &mut tx,
            id,
            Some(id),
            "password_changed",
            serde_json::json!({}),
        )
        .await?;
        if count > 0 {
            add_activity(
                &mut tx,
                id,
                Some(id),
                "sessions_revoked",
                serde_json::json!({"count":count,"reason":"password_changed"}),
            )
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn get_avatar(&self, id: Uuid) -> anyhow::Result<Option<(Vec<u8>, String)>> {
        let row = sqlx::query("SELECT avatar_data, avatar_content_type FROM app_users WHERE id=$1 AND active=TRUE AND avatar_data IS NOT NULL")
            .bind(id).fetch_optional(&self.pool).await?;
        row.map(|row| {
            Ok((
                row.try_get("avatar_data")?,
                row.try_get("avatar_content_type")?,
            ))
        })
        .transpose()
    }

    async fn save_avatar(&self, id: Uuid, content_type: &str, data: &[u8]) -> anyhow::Result<bool> {
        let result = sqlx::query("UPDATE app_users SET avatar_data=$2, avatar_content_type=$3 WHERE id=$1 AND active=TRUE")
            .bind(id).bind(data).bind(content_type).execute(&self.pool).await?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_roles(&self) -> anyhow::Result<Vec<AccessRole>> {
        let rows = sqlx::query("SELECT r.id,r.name,r.description,r.system,COUNT(DISTINCT ur.user_id)::BIGINT AS user_count,COALESCE(array_agg(DISTINCT rp.permission_name) FILTER(WHERE rp.permission_name IS NOT NULL),ARRAY[]::TEXT[]) AS permissions FROM app_roles r LEFT JOIN app_user_roles ur ON ur.role_id=r.id LEFT JOIN app_role_permissions rp ON rp.role_id=r.id GROUP BY r.id ORDER BY r.system DESC,r.name")
            .fetch_all(&self.pool).await?;
        rows.iter().map(access_role_from_row).collect()
    }

    async fn list_permissions(&self) -> anyhow::Result<Vec<AccessPermission>> {
        let rows = sqlx::query(
            "SELECT name,description,group_name FROM app_permissions ORDER BY group_name,name",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(AccessPermission {
                    name: row.try_get("name")?,
                    description: row.try_get("description")?,
                    group_name: row.try_get("group_name")?,
                })
            })
            .collect()
    }

    async fn save_role(
        &self,
        id: Option<Uuid>,
        name: &str,
        description: &str,
        permissions: &[String],
    ) -> anyhow::Result<AccessRole> {
        let mut tx = self.pool.begin().await?;
        let role_id = if let Some(id) = id {
            let allowed: bool = sqlx::query_scalar(
                "UPDATE app_roles SET description=$2 WHERE id=$1 AND system=FALSE RETURNING TRUE",
            )
            .bind(id)
            .bind(description)
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or(false);
            anyhow::ensure!(allowed, "not_found");
            id
        } else {
            sqlx::query_scalar("INSERT INTO app_roles(name,description) VALUES($1,$2) RETURNING id")
                .bind(name)
                .bind(description)
                .fetch_one(&mut *tx)
                .await?
        };
        sqlx::query("DELETE FROM app_role_permissions WHERE role_id=$1")
            .bind(role_id)
            .execute(&mut *tx)
            .await?;
        for permission in permissions {
            sqlx::query("INSERT INTO app_role_permissions(role_id,permission_name) VALUES($1,$2)")
                .bind(role_id)
                .bind(permission)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        let row = sqlx::query("SELECT r.id,r.name,r.description,r.system,COUNT(DISTINCT ur.user_id)::BIGINT AS user_count,COALESCE(array_agg(DISTINCT rp.permission_name) FILTER(WHERE rp.permission_name IS NOT NULL),ARRAY[]::TEXT[]) AS permissions FROM app_roles r LEFT JOIN app_user_roles ur ON ur.role_id=r.id LEFT JOIN app_role_permissions rp ON rp.role_id=r.id WHERE r.id=$1 GROUP BY r.id")
            .bind(role_id).fetch_one(&self.pool).await?;
        access_role_from_row(&row)
    }

    async fn delete_role(&self, id: Uuid) -> anyhow::Result<bool> {
        let result = sqlx::query("DELETE FROM app_roles WHERE id=$1 AND system=FALSE AND NOT EXISTS(SELECT 1 FROM app_user_roles WHERE role_id=$1)")
            .bind(id).execute(&self.pool).await?;
        Ok(result.rows_affected() == 1)
    }

    async fn user_roles(&self, id: Uuid) -> anyhow::Result<Vec<AccessRole>> {
        let rows = sqlx::query("SELECT r.id,r.name,r.description,r.system,COUNT(DISTINCT ur.user_id)::BIGINT AS user_count,COALESCE(array_agg(DISTINCT rp.permission_name) FILTER(WHERE rp.permission_name IS NOT NULL),ARRAY[]::TEXT[]) AS permissions FROM app_user_roles selected JOIN app_roles r ON r.id=selected.role_id LEFT JOIN app_user_roles ur ON ur.role_id=r.id LEFT JOIN app_role_permissions rp ON rp.role_id=r.id WHERE selected.user_id=$1 GROUP BY r.id ORDER BY r.name")
            .bind(id).fetch_all(&self.pool).await?;
        rows.iter().map(access_role_from_row).collect()
    }

    async fn assign_roles(&self, id: Uuid, role_ids: &[Uuid], actor: Uuid) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM app_users WHERE id=$1)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if !exists {
            return Ok(false);
        }
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM app_roles WHERE id=ANY($1)")
            .bind(role_ids)
            .fetch_one(&mut *tx)
            .await?;
        anyhow::ensure!(count == role_ids.len() as i64, "invalid_input");
        sqlx::query("DELETE FROM app_user_roles WHERE user_id=$1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for role_id in role_ids {
            sqlx::query("INSERT INTO app_user_roles(user_id,role_id) VALUES($1,$2)")
                .bind(id)
                .bind(role_id)
                .execute(&mut *tx)
                .await?;
        }
        let is_admin: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM app_user_roles ur JOIN app_role_permissions rp ON rp.role_id=ur.role_id WHERE ur.user_id=$1 AND rp.permission_name IN ('users:read','users:write','roles:read','roles:write'))")
            .bind(id).fetch_one(&mut *tx).await?;
        let previously_admin: bool =
            sqlx::query_scalar("SELECT role='admin' FROM app_users WHERE id=$1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        if previously_admin && !is_admin {
            let admin_count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM app_users WHERE role='admin' AND active=TRUE",
            )
            .fetch_one(&mut *tx)
            .await?;
            anyhow::ensure!(admin_count > 1, "cannot_deactivate_last_admin");
        }
        sqlx::query("UPDATE app_users SET role=$2 WHERE id=$1")
            .bind(id)
            .bind(if is_admin { "admin" } else { "user" })
            .execute(&mut *tx)
            .await?;
        add_activity(
            &mut tx,
            id,
            Some(actor),
            "roles_changed",
            serde_json::json!({}),
        )
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn user_activity(&self, id: Uuid) -> anyhow::Result<serde_json::Value> {
        let rows = sqlx::query("SELECT e.id,e.event_type,e.details,e.created_at,a.display_name AS actor_display_name,a.email AS actor_email FROM app_user_activity_events e LEFT JOIN app_users a ON a.id=e.actor_user_id WHERE e.target_user_id=$1 ORDER BY e.created_at DESC LIMIT 100")
            .bind(id).fetch_all(&self.pool).await?;
        let items = rows
            .iter()
            .map(|row| {
                Ok(serde_json::json!({
                    "id": row.try_get::<Uuid,_>("id")?,
                    "event_type": row.try_get::<String,_>("event_type")?,
                    "details": row.try_get::<serde_json::Value,_>("details")?,
                    "created_at": row.try_get::<OffsetDateTime,_>("created_at")?,
                    "actor_display_name": row.try_get::<Option<String>,_>("actor_display_name")?,
                    "actor_email": row.try_get::<Option<String>,_>("actor_email")?,
                }))
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        Ok(serde_json::json!({"items":items,"total":items.len(),"page":1,"page_size":100}))
    }
}

#[async_trait::async_trait]
impl CatalogRepository for PostgresCatalogRepository {
    async fn list_products(
        &self,
        search: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> CatalogRepositoryResult<Vec<Product>> {
        let pattern =
            search.map(|value| format!("%{}%", value.replace('%', "\\%").replace('_', "\\_")));
        let rows = sqlx::query(
            "SELECT id,source_id,external_id,sku,title,description,brand,category,price_minor,currency,stock,updated_at FROM supplier_products WHERE ($1::text IS NULL OR title ILIKE $1 OR sku ILIKE $1 OR brand ILIKE $1 OR category ILIKE $1) ORDER BY title,id LIMIT $2 OFFSET $3",
        )
        .bind(pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(product_from_row)
            .collect::<anyhow::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    async fn count_products(&self, search: Option<&str>) -> CatalogRepositoryResult<i64> {
        let pattern =
            search.map(|value| format!("%{}%", value.replace('%', "\\%").replace('_', "\\_")));
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM supplier_products WHERE ($1::text IS NULL OR title ILIKE $1 OR sku ILIKE $1 OR brand ILIKE $1 OR category ILIKE $1)",
        )
        .bind(pattern)
        .fetch_one(&self.pool)
        .await
            .map_err(Into::into)
    }

    async fn product_history(
        &self,
        product_id: Uuid,
        limit: i64,
    ) -> CatalogRepositoryResult<Option<Vec<ProductChange>>> {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM supplier_products WHERE id=$1)")
                .bind(product_id)
                .fetch_one(&self.pool)
                .await?;
        if !exists {
            return Ok(None);
        }
        let rows = sqlx::query(
            "SELECT id,product_id,is_initial,previous_price_minor,price_minor,previous_currency,currency,previous_stock,stock,changed_at FROM supplier_product_changes WHERE product_id=$1 ORDER BY changed_at DESC,id DESC LIMIT $2",
        )
        .bind(product_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(product_change_from_row)
            .collect::<anyhow::Result<Vec<_>>>()
            .map(Some)
            .map_err(Into::into)
    }

    async fn product_alerts(
        &self,
        price_change_threshold_percent: i32,
        limit: i64,
    ) -> CatalogRepositoryResult<Vec<ProductAlert>> {
        let rows = sqlx::query(
            "WITH changes AS (
                SELECT c.id AS change_id,c.product_id,p.source_id,s.name AS source_name,
                       p.external_id,p.title AS product_title,c.previous_price_minor,
                       c.price_minor,c.previous_currency,c.currency,c.previous_stock,
                       c.stock,c.changed_at
                FROM supplier_product_changes c
                JOIN supplier_products p ON p.id=c.product_id
                JOIN supplier_sources s ON s.id=p.source_id
                WHERE NOT c.is_initial
            )
            SELECT *, 'price_increase' AS kind FROM changes
            WHERE previous_price_minor > 0
              AND previous_currency = currency
              AND price_minor > previous_price_minor
              AND (price_minor-previous_price_minor)::NUMERIC * 100
                    >= previous_price_minor::NUMERIC * $1
            UNION ALL
            SELECT *, 'price_decrease' AS kind FROM changes
            WHERE previous_price_minor > 0
              AND previous_currency = currency
              AND price_minor < previous_price_minor
              AND (previous_price_minor-price_minor)::NUMERIC * 100
                    >= previous_price_minor::NUMERIC * $1
            UNION ALL
            SELECT *, 'out_of_stock' AS kind FROM changes
            WHERE stock = 0 AND previous_stock IS DISTINCT FROM 0
            UNION ALL
            SELECT *, 'back_in_stock' AS kind FROM changes
            WHERE previous_stock = 0 AND stock > 0
            ORDER BY changed_at DESC, change_id DESC, kind
            LIMIT $2",
        )
        .bind(price_change_threshold_percent)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(product_alert_from_row)
            .collect::<anyhow::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    async fn list_sources(&self) -> CatalogRepositoryResult<Vec<SupplierSource>> {
        let rows = sqlx::query(
            "SELECT s.id,s.name,s.provider,s.enabled,s.sync_interval_minutes,s.credential_username,(s.credential_token_ciphertext IS NOT NULL) AS has_token,MAX(r.finished_at) AS last_synced_at FROM supplier_sources s LEFT JOIN supplier_sync_runs r ON r.source_id=s.id AND r.status='succeeded' GROUP BY s.id ORDER BY s.name",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(source_from_row)
            .collect::<anyhow::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    async fn create_source(
        &self,
        name: &str,
        provider: &str,
        enabled: bool,
        sync_interval_minutes: Option<i32>,
        credentials: &SourceCredentials,
    ) -> CatalogRepositoryResult<SupplierSource> {
        let token_ciphertext = credentials
            .token
            .as_deref()
            .filter(|token| !token.is_empty())
            .map(|token| self.credential_cipher.encrypt(token))
            .transpose()?;
        let row = sqlx::query(
            "INSERT INTO supplier_sources(name,provider,enabled,sync_interval_minutes,credential_username,credential_token_ciphertext) VALUES($1,$2,$3,$4,$5,$6) RETURNING id,name,provider,enabled,sync_interval_minutes,credential_username,(credential_token_ciphertext IS NOT NULL) AS has_token,NULL::timestamptz AS last_synced_at",
        )
        .bind(name)
        .bind(provider)
        .bind(enabled)
        .bind(sync_interval_minutes)
        .bind(credentials.username.as_deref().filter(|value| !value.trim().is_empty()))
        .bind(token_ciphertext)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| {
            if error.as_database_error().is_some_and(|db| db.is_unique_violation()) {
                CatalogRepositoryError::SourceConflict
            } else {
                error.into()
            }
        })?;
        source_from_row(&row).map_err(Into::into)
    }

    async fn update_source(
        &self,
        id: Uuid,
        name: &str,
        enabled: bool,
        sync_interval_minutes: Option<i32>,
        credentials: &SourceCredentials,
    ) -> CatalogRepositoryResult<Option<SupplierSource>> {
        let token_ciphertext = credentials
            .token
            .as_deref()
            .filter(|token| !token.is_empty())
            .map(|token| self.credential_cipher.encrypt(token))
            .transpose()?;
        let row = sqlx::query(
            "UPDATE supplier_sources SET name=$2,enabled=$3,sync_interval_minutes=$4,credential_username=$5,credential_token_ciphertext=CASE WHEN $6::bytea IS NOT NULL THEN $6 WHEN $7 THEN NULL ELSE credential_token_ciphertext END WHERE id=$1 RETURNING id,name,provider,enabled,sync_interval_minutes,credential_username,(credential_token_ciphertext IS NOT NULL) AS has_token,(SELECT MAX(finished_at) FROM supplier_sync_runs WHERE source_id=$1 AND status='succeeded') AS last_synced_at",
        )
        .bind(id)
        .bind(name)
        .bind(enabled)
        .bind(sync_interval_minutes)
        .bind(credentials.username.as_deref().filter(|value| !value.trim().is_empty()))
        .bind(token_ciphertext)
        .bind(credentials.clear_token)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref()
            .map(source_from_row)
            .transpose()
            .map_err(Into::into)
    }

    async fn delete_source(&self, id: Uuid) -> CatalogRepositoryResult<bool> {
        let mut tx = self.pool.begin().await?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM supplier_sources WHERE id=$1 FOR UPDATE)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if !exists {
            tx.rollback().await?;
            return Ok(false);
        }
        let has_history: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM supplier_sync_runs WHERE source_id=$1)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if has_history {
            tx.rollback().await?;
            return Err(CatalogRepositoryError::SourceInUse);
        }
        sqlx::query("DELETE FROM supplier_sources WHERE id=$1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn list_sync_runs(&self, limit: i64) -> CatalogRepositoryResult<Vec<SyncRun>> {
        let rows = sqlx::query(
            "SELECT id,source_id,status,started_at,finished_at,fetched_count,attempt_count,lease_expires_at,created_count,updated_count,unchanged_count,error_code FROM supplier_sync_runs ORDER BY started_at DESC,id DESC LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(sync_run_from_row)
            .collect::<anyhow::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    async fn latest_sync_runs(&self) -> CatalogRepositoryResult<Vec<SyncRun>> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query(
            "UPDATE supplier_sync_runs SET status='failed',finished_at=now(),error_code='sync_lease_expired',lease_expires_at=NULL WHERE status='running' AND lease_expires_at<=now()",
        )
        .execute(&mut *transaction)
        .await?;
        let rows = sqlx::query(
            "SELECT DISTINCT ON (source_id) id,source_id,status,started_at,finished_at,fetched_count,attempt_count,lease_expires_at,created_count,updated_count,unchanged_count,error_code FROM supplier_sync_runs ORDER BY source_id,started_at DESC,id DESC",
        )
        .fetch_all(&mut *transaction)
        .await?;
        let runs = rows
            .iter()
            .map(sync_run_from_row)
            .collect::<anyhow::Result<Vec<_>>>()
            .map_err(CatalogRepositoryError::from)?;
        transaction.commit().await?;
        Ok(runs)
    }

    async fn begin_sync(
        &self,
        source_id: Uuid,
        attempt_count: i32,
    ) -> CatalogRepositoryResult<Uuid> {
        let id = Uuid::new_v4();
        let mut transaction = self.pool.begin().await?;
        sqlx::query(
            "UPDATE supplier_sync_runs SET status='failed',finished_at=now(),error_code='sync_lease_expired',lease_expires_at=NULL WHERE source_id=$1 AND status='running' AND lease_expires_at<=now()",
        )
        .bind(source_id)
        .execute(&mut *transaction)
        .await?;
        let run_id = sqlx::query_scalar(
            "INSERT INTO supplier_sync_runs(id,source_id,status,attempt_count,lease_expires_at) SELECT $1,s.id,'running',$3,now()+INTERVAL '5 minutes' FROM supplier_sources s WHERE s.id=$2 AND s.enabled=TRUE AND NOT EXISTS(SELECT 1 FROM supplier_sync_runs r WHERE r.source_id=s.id AND r.status='running') RETURNING id",
        )
        .bind(id)
        .bind(source_id)
        .bind(attempt_count)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|error| {
            if error.as_database_error().is_some_and(|db| db.is_unique_violation()) {
                CatalogRepositoryError::SyncAlreadyRunning
            } else {
                error.into()
            }
        })?;
        let run_id = run_id.ok_or(CatalogRepositoryError::SyncAlreadyRunning)?;
        transaction.commit().await?;
        Ok(run_id)
    }

    async fn complete_sync(
        &self,
        run_id: Uuid,
        source_id: Uuid,
        products: &[NormalizedProduct],
    ) -> CatalogRepositoryResult<SyncSummary> {
        let mut transaction = self.pool.begin().await?;
        let active_run: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM supplier_sync_runs WHERE id=$1 AND source_id=$2 AND status='running' AND lease_expires_at>now() FOR UPDATE",
        )
        .bind(run_id)
        .bind(source_id)
        .fetch_optional(&mut *transaction)
        .await?;
        if active_run.is_none() {
            transaction.rollback().await?;
            return Err(CatalogRepositoryError::SyncLeaseLost);
        }

        let unique_products: BTreeMap<&str, &NormalizedProduct> = products
            .iter()
            .map(|product| (product.external_id.as_str(), product))
            .collect();
        let external_ids: Vec<String> = unique_products.keys().map(|id| (*id).to_owned()).collect();
        let existing_rows = if external_ids.is_empty() {
            Vec::new()
        } else {
            sqlx::query(
                "SELECT id,source_id,external_id,sku,title,description,brand,category,price_minor,currency,stock,updated_at FROM supplier_products WHERE source_id=$1 AND external_id=ANY($2)",
            )
            .bind(source_id)
            .bind(external_ids)
            .fetch_all(&mut *transaction)
            .await?
        };
        let existing_products: BTreeMap<String, Product> = existing_rows
            .iter()
            .map(product_from_row)
            .collect::<anyhow::Result<Vec<_>>>()?
            .into_iter()
            .map(|product| (product.external_id.clone(), product))
            .collect();

        let mut summary = SyncSummary {
            fetched_count: i32::try_from(products.len()).map_err(anyhow::Error::from)?,
            created_count: 0,
            updated_count: 0,
            unchanged_count: 0,
        };
        for (external_id, product) in &unique_products {
            match existing_products.get(*external_id) {
                None => summary.created_count += 1,
                Some(existing) if product_matches(existing, product) => {
                    summary.unchanged_count += 1
                }
                Some(_) => summary.updated_count += 1,
            }
            sqlx::query(
                "INSERT INTO supplier_products(source_id,external_id,sku,title,description,brand,category,price_minor,currency,stock) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT(source_id,external_id) DO UPDATE SET sku=EXCLUDED.sku,title=EXCLUDED.title,description=EXCLUDED.description,brand=EXCLUDED.brand,category=EXCLUDED.category,price_minor=EXCLUDED.price_minor,currency=EXCLUDED.currency,stock=EXCLUDED.stock,updated_at=now()",
            )
            .bind(source_id)
            .bind(&product.external_id)
            .bind(&product.sku)
            .bind(&product.title)
            .bind(&product.description)
            .bind(&product.brand)
            .bind(&product.category)
            .bind(product.price_minor)
            .bind(&product.currency)
            .bind(product.stock)
            .execute(&mut *transaction)
            .await?;
        }
        let updated = sqlx::query(
            "UPDATE supplier_sync_runs SET status='succeeded',fetched_count=$2,created_count=$3,updated_count=$4,unchanged_count=$5,finished_at=now(),lease_expires_at=NULL WHERE id=$1 AND status='running'",
        )
        .bind(run_id)
        .bind(summary.fetched_count)
        .bind(summary.created_count)
        .bind(summary.updated_count)
        .bind(summary.unchanged_count)
        .execute(&mut *transaction)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(CatalogRepositoryError::SyncLeaseLost);
        }
        transaction.commit().await?;
        Ok(summary)
    }

    async fn fail_sync(&self, run_id: Uuid, error_code: &str) -> CatalogRepositoryResult<()> {
        sqlx::query(
            "UPDATE supplier_sync_runs SET status='failed',error_code=$2,finished_at=now(),lease_expires_at=NULL WHERE id=$1 AND status='running'",
        )
        .bind(run_id)
        .bind(error_code)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

const ACCOUNT_FIELDS: &str = "u.id,u.email,u.display_name,u.role,u.active,u.created_at,COALESCE(ARRAY(SELECT r.name FROM app_user_roles ur JOIN app_roles r ON r.id=ur.role_id WHERE ur.user_id=u.id ORDER BY r.name),ARRAY[]::TEXT[]) AS roles,COALESCE(ARRAY(SELECT DISTINCT rp.permission_name FROM app_user_roles ur JOIN app_role_permissions rp ON rp.role_id=ur.role_id WHERE ur.user_id=u.id ORDER BY rp.permission_name),ARRAY[]::TEXT[]) AS permissions";

async fn fetch_account(pool: &PgPool, id: Uuid) -> anyhow::Result<Option<Account>> {
    let row = sqlx::query(&format!(
        "SELECT {ACCOUNT_FIELDS} FROM app_users u WHERE u.id=$1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?;
    row.as_ref().map(account_from_row).transpose()
}

fn account_from_row(row: &sqlx::postgres::PgRow) -> anyhow::Result<Account> {
    Ok(Account {
        id: row.try_get("id")?,
        email: row.try_get("email")?,
        display_name: row.try_get("display_name")?,
        role: row.try_get("role")?,
        active: row.try_get("active")?,
        created_at: row.try_get("created_at")?,
        roles: row.try_get("roles")?,
        permissions: row.try_get("permissions")?,
    })
}

fn access_role_from_row(row: &sqlx::postgres::PgRow) -> anyhow::Result<AccessRole> {
    Ok(AccessRole {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        description: row.try_get("description")?,
        system: row.try_get("system")?,
        user_count: row.try_get("user_count")?,
        permissions: row.try_get("permissions")?,
    })
}

async fn add_activity(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    target: Uuid,
    actor: Option<Uuid>,
    event: &str,
    details: serde_json::Value,
) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO app_user_activity_events(target_user_id,actor_user_id,event_type,details) VALUES($1,$2,$3,$4)")
        .bind(target).bind(actor).bind(event).bind(details).execute(&mut **tx).await?;
    Ok(())
}

async fn add_activity_pool(
    pool: &PgPool,
    target: Uuid,
    actor: Option<Uuid>,
    event: &str,
    details: serde_json::Value,
) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO app_user_activity_events(target_user_id,actor_user_id,event_type,details) VALUES($1,$2,$3,$4)")
        .bind(target).bind(actor).bind(event).bind(details).execute(pool).await?;
    Ok(())
}

fn product_from_row(row: &sqlx::postgres::PgRow) -> anyhow::Result<Product> {
    Ok(Product {
        id: row.try_get("id")?,
        source_id: row.try_get("source_id")?,
        external_id: row.try_get("external_id")?,
        sku: row.try_get("sku")?,
        title: row.try_get("title")?,
        description: row.try_get("description")?,
        brand: row.try_get("brand")?,
        category: row.try_get("category")?,
        price_minor: row.try_get("price_minor")?,
        currency: row.try_get("currency")?,
        stock: row.try_get("stock")?,
        updated_at: row.try_get("updated_at")?,
    })
}

fn product_change_from_row(row: &sqlx::postgres::PgRow) -> anyhow::Result<ProductChange> {
    Ok(ProductChange {
        id: row.try_get("id")?,
        product_id: row.try_get("product_id")?,
        is_initial: row.try_get("is_initial")?,
        previous_price_minor: row.try_get("previous_price_minor")?,
        price_minor: row.try_get("price_minor")?,
        previous_currency: row.try_get("previous_currency")?,
        currency: row.try_get("currency")?,
        previous_stock: row.try_get("previous_stock")?,
        stock: row.try_get("stock")?,
        changed_at: row.try_get("changed_at")?,
    })
}

fn product_alert_from_row(row: &sqlx::postgres::PgRow) -> anyhow::Result<ProductAlert> {
    let kind = match row.try_get::<String, _>("kind")?.as_str() {
        "price_increase" => ProductAlertKind::PriceIncrease,
        "price_decrease" => ProductAlertKind::PriceDecrease,
        "out_of_stock" => ProductAlertKind::OutOfStock,
        "back_in_stock" => ProductAlertKind::BackInStock,
        _ => anyhow::bail!("unknown_product_alert_kind"),
    };
    Ok(ProductAlert {
        change_id: row.try_get("change_id")?,
        product_id: row.try_get("product_id")?,
        source_id: row.try_get("source_id")?,
        source_name: row.try_get("source_name")?,
        external_id: row.try_get("external_id")?,
        product_title: row.try_get("product_title")?,
        kind,
        previous_price_minor: row.try_get("previous_price_minor")?,
        price_minor: row.try_get("price_minor")?,
        previous_currency: row.try_get("previous_currency")?,
        currency: row.try_get("currency")?,
        previous_stock: row.try_get("previous_stock")?,
        stock: row.try_get("stock")?,
        changed_at: row.try_get("changed_at")?,
    })
}

fn product_matches(existing: &Product, incoming: &NormalizedProduct) -> bool {
    existing.sku == incoming.sku
        && existing.title == incoming.title
        && existing.description == incoming.description
        && existing.brand == incoming.brand
        && existing.category == incoming.category
        && existing.price_minor == incoming.price_minor
        && existing.currency == incoming.currency
        && existing.stock == incoming.stock
}

fn source_from_row(row: &sqlx::postgres::PgRow) -> anyhow::Result<SupplierSource> {
    Ok(SupplierSource {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        provider: row.try_get("provider")?,
        enabled: row.try_get("enabled")?,
        sync_interval_minutes: row.try_get("sync_interval_minutes")?,
        credential_username: row.try_get("credential_username")?,
        has_token: row.try_get("has_token")?,
        last_synced_at: row.try_get::<Option<OffsetDateTime>, _>("last_synced_at")?,
    })
}

fn sync_run_from_row(row: &sqlx::postgres::PgRow) -> anyhow::Result<SyncRun> {
    Ok(SyncRun {
        id: row.try_get("id")?,
        source_id: row.try_get("source_id")?,
        status: row.try_get("status")?,
        started_at: row.try_get("started_at")?,
        finished_at: row.try_get("finished_at")?,
        fetched_count: row.try_get("fetched_count")?,
        attempt_count: row.try_get("attempt_count")?,
        lease_expires_at: row.try_get("lease_expires_at")?,
        created_count: row.try_get("created_count")?,
        updated_count: row.try_get("updated_count")?,
        unchanged_count: row.try_get("unchanged_count")?,
        error_code: row.try_get("error_code")?,
    })
}
