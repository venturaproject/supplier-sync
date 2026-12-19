use sqlx::{PgPool, Row, types::Json};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::mcp_oauth::{
    AuthorizationCallback, ConsentDetails, McpOAuthRepository, NewAuthorization, NewTokenPair,
    OAuthClient, OAuthPrincipal, RefreshOutcome,
};

#[derive(Clone)]
pub struct PostgresMcpOAuthRepository {
    pool: PgPool,
}

impl PostgresMcpOAuthRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn user_can_read_catalog(
        executor: impl sqlx::Executor<'_, Database = sqlx::Postgres>,
        user_id: Uuid,
    ) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM app_users u JOIN app_user_roles ur ON ur.user_id=u.id JOIN app_role_permissions rp ON rp.role_id=ur.role_id WHERE u.id=$1 AND u.active=TRUE AND rp.permission_name='catalog:read')",
        )
        .bind(user_id)
        .fetch_one(executor)
        .await?)
    }
}

#[async_trait::async_trait]
impl McpOAuthRepository for PostgresMcpOAuthRepository {
    async fn register_client(&self, client: &OAuthClient) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO mcp_oauth_clients(client_id,client_name,redirect_uris) VALUES($1,$2,$3)",
        )
        .bind(&client.client_id)
        .bind(&client.client_name)
        .bind(Json(&client.redirect_uris))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn find_client(&self, client_id: &str) -> anyhow::Result<Option<OAuthClient>> {
        let row = sqlx::query(
            "SELECT client_id,client_name,redirect_uris FROM mcp_oauth_clients WHERE client_id=$1",
        )
        .bind(client_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(OAuthClient {
                client_id: row.try_get("client_id")?,
                client_name: row.try_get("client_name")?,
                redirect_uris: row.try_get::<Json<Vec<String>>, _>("redirect_uris")?.0,
            })
        })
        .transpose()
    }

    async fn create_authorization(&self, authorization: &NewAuthorization) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO mcp_oauth_authorizations(id,client_id,user_id,redirect_uri,scopes,state,code_challenge,csrf_hash,expires_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(authorization.id)
        .bind(&authorization.client_id)
        .bind(authorization.user_id)
        .bind(&authorization.redirect_uri)
        .bind(Json(&authorization.scopes))
        .bind(&authorization.state)
        .bind(&authorization.code_challenge)
        .bind(&authorization.csrf_hash)
        .bind(authorization.expires_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn consent_details(
        &self,
        id: Uuid,
        user_id: Uuid,
        csrf_hash: &str,
        now: OffsetDateTime,
    ) -> anyhow::Result<Option<ConsentDetails>> {
        let row = sqlx::query(
            "SELECT c.client_name,a.scopes,u.email FROM mcp_oauth_authorizations a JOIN mcp_oauth_clients c USING(client_id) JOIN app_users u ON u.id=a.user_id WHERE a.id=$1 AND a.user_id=$2 AND a.csrf_hash=$3 AND a.expires_at>$4 AND a.authorization_code_hash IS NULL AND u.active=TRUE AND EXISTS(SELECT 1 FROM app_user_roles ur JOIN app_role_permissions rp ON rp.role_id=ur.role_id WHERE ur.user_id=u.id AND rp.permission_name='catalog:read')",
        )
        .bind(id)
        .bind(user_id)
        .bind(csrf_hash)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(ConsentDetails {
                client_name: row.try_get("client_name")?,
                scopes: row.try_get::<Json<Vec<String>>, _>("scopes")?.0,
                user_email: row.try_get("email")?,
            })
        })
        .transpose()
    }

    async fn decide_authorization(
        &self,
        id: Uuid,
        user_id: Uuid,
        csrf_hash: &str,
        authorization_code_hash: Option<&str>,
        expires_at: OffsetDateTime,
        now: OffsetDateTime,
    ) -> anyhow::Result<Option<AuthorizationCallback>> {
        let mut transaction = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT redirect_uri,state FROM mcp_oauth_authorizations WHERE id=$1 AND user_id=$2 AND csrf_hash=$3 AND expires_at>$4 AND authorization_code_hash IS NULL FOR UPDATE",
        )
        .bind(id)
        .bind(user_id)
        .bind(csrf_hash)
        .bind(now)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            transaction.rollback().await?;
            return Ok(None);
        };
        let redirect_uri: String = row.try_get("redirect_uri")?;
        let state: String = row.try_get("state")?;
        if let Some(code_hash) = authorization_code_hash {
            sqlx::query("UPDATE mcp_oauth_authorizations SET authorization_code_hash=$2,expires_at=$3 WHERE id=$1")
                .bind(id)
                .bind(code_hash)
                .bind(expires_at)
                .execute(&mut *transaction)
                .await?;
        } else {
            sqlx::query("DELETE FROM mcp_oauth_authorizations WHERE id=$1")
                .bind(id)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        Ok(Some(AuthorizationCallback {
            redirect_uri,
            state,
            authorization_code: None,
        }))
    }

    async fn exchange_authorization_code(
        &self,
        code_hash: &str,
        client_id: &str,
        redirect_uri: &str,
        code_challenge: &str,
        now: OffsetDateTime,
        tokens: &NewTokenPair,
    ) -> anyhow::Result<bool> {
        let mut transaction = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT id,user_id,scopes FROM mcp_oauth_authorizations WHERE authorization_code_hash=$1 AND client_id=$2 AND redirect_uri=$3 AND code_challenge=$4 AND expires_at>$5 FOR UPDATE",
        )
        .bind(code_hash)
        .bind(client_id)
        .bind(redirect_uri)
        .bind(code_challenge)
        .bind(now)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            transaction.rollback().await?;
            return Ok(false);
        };
        let id: Uuid = row.try_get("id")?;
        let user_id: Uuid = row.try_get("user_id")?;
        let scopes: Json<Vec<String>> = row.try_get("scopes")?;
        if !Self::user_can_read_catalog(&mut *transaction, user_id).await? {
            transaction.rollback().await?;
            return Ok(false);
        }
        sqlx::query("DELETE FROM mcp_oauth_authorizations WHERE id=$1")
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        sqlx::query(
            "INSERT INTO mcp_oauth_tokens(family_id,client_id,user_id,scopes,access_token_hash,refresh_token_hash,access_expires_at,refresh_expires_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(tokens.family_id)
        .bind(client_id)
        .bind(user_id)
        .bind(scopes)
        .bind(&tokens.access_token_hash)
        .bind(&tokens.refresh_token_hash)
        .bind(tokens.access_expires_at)
        .bind(tokens.refresh_expires_at)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    async fn rotate_refresh_token(
        &self,
        refresh_token_hash: &str,
        client_id: &str,
        now: OffsetDateTime,
        tokens: &NewTokenPair,
    ) -> anyhow::Result<RefreshOutcome> {
        let mut transaction = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT id,family_id,user_id,scopes,refresh_expires_at,refresh_used_at,revoked_at FROM mcp_oauth_tokens WHERE refresh_token_hash=$1 AND client_id=$2 FOR UPDATE",
        )
        .bind(refresh_token_hash)
        .bind(client_id)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            transaction.rollback().await?;
            return Ok(RefreshOutcome::Invalid);
        };
        let id: Uuid = row.try_get("id")?;
        let family_id: Uuid = row.try_get("family_id")?;
        let user_id: Uuid = row.try_get("user_id")?;
        let scopes: Json<Vec<String>> = row.try_get("scopes")?;
        let refresh_expires_at: OffsetDateTime = row.try_get("refresh_expires_at")?;
        let refresh_used_at: Option<OffsetDateTime> = row.try_get("refresh_used_at")?;
        let revoked_at: Option<OffsetDateTime> = row.try_get("revoked_at")?;
        if revoked_at.is_some() {
            transaction.rollback().await?;
            return Ok(RefreshOutcome::Invalid);
        }
        if refresh_used_at.is_some() {
            sqlx::query("UPDATE mcp_oauth_tokens SET revoked_at=$2 WHERE family_id=$1 AND revoked_at IS NULL")
                .bind(family_id)
                .bind(now)
                .execute(&mut *transaction)
                .await?;
            transaction.commit().await?;
            return Ok(RefreshOutcome::Replayed);
        }
        if refresh_expires_at <= now
            || !Self::user_can_read_catalog(&mut *transaction, user_id).await?
        {
            transaction.rollback().await?;
            return Ok(RefreshOutcome::Invalid);
        }
        sqlx::query("UPDATE mcp_oauth_tokens SET refresh_used_at=$2 WHERE id=$1")
            .bind(id)
            .bind(now)
            .execute(&mut *transaction)
            .await?;
        sqlx::query(
            "INSERT INTO mcp_oauth_tokens(family_id,client_id,user_id,scopes,access_token_hash,refresh_token_hash,access_expires_at,refresh_expires_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(family_id)
        .bind(client_id)
        .bind(user_id)
        .bind(scopes)
        .bind(&tokens.access_token_hash)
        .bind(&tokens.refresh_token_hash)
        .bind(tokens.access_expires_at)
        .bind(refresh_expires_at)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(RefreshOutcome::Rotated)
    }

    async fn revoke_token_family(
        &self,
        token_hash: &str,
        now: OffsetDateTime,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "UPDATE mcp_oauth_tokens SET revoked_at=$2 WHERE family_id IN (SELECT family_id FROM mcp_oauth_tokens WHERE access_token_hash=$1 OR refresh_token_hash=$1) AND revoked_at IS NULL",
        )
        .bind(token_hash)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn authenticate_access_token(
        &self,
        access_token_hash: &str,
        now: OffsetDateTime,
    ) -> anyhow::Result<Option<OAuthPrincipal>> {
        let row = sqlx::query(
            "SELECT t.user_id,t.client_id,t.scopes FROM mcp_oauth_tokens t JOIN app_users u ON u.id=t.user_id WHERE t.access_token_hash=$1 AND t.access_expires_at>$2 AND t.revoked_at IS NULL AND u.active=TRUE AND t.scopes @> '[\"catalog:read\"]'::jsonb AND EXISTS(SELECT 1 FROM app_user_roles ur JOIN app_role_permissions rp ON rp.role_id=ur.role_id WHERE ur.user_id=u.id AND rp.permission_name='catalog:read')",
        )
        .bind(access_token_hash)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(OAuthPrincipal {
                user_id: row.try_get("user_id")?,
                client_id: row.try_get("client_id")?,
                scopes: row.try_get::<Json<Vec<String>>, _>("scopes")?.0,
            })
        })
        .transpose()
    }
}
