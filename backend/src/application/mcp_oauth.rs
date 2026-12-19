use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Serialize;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

pub const CATALOG_READ_SCOPE: &str = "catalog:read";
const ACCESS_TTL_SECONDS: i64 = 10 * 60;
const REFRESH_TTL_SECONDS: i64 = 30 * 24 * 60 * 60;

#[derive(Clone, Debug)]
pub struct OAuthClient {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct PreparedAuthorization {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uri: String,
    pub state: String,
    pub code_challenge: String,
    pub scopes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ConsentDetails {
    #[serde(rename = "clientName")]
    pub client_name: String,
    pub scopes: Vec<String>,
    #[serde(rename = "userEmail")]
    pub user_email: String,
}

#[derive(Clone, Debug)]
pub struct AuthorizationCallback {
    pub redirect_uri: String,
    pub state: String,
    pub authorization_code: Option<String>,
}

#[derive(Clone, Debug)]
pub struct NewAuthorization {
    pub id: Uuid,
    pub client_id: String,
    pub user_id: Uuid,
    pub redirect_uri: String,
    pub scopes: Vec<String>,
    pub state: String,
    pub code_challenge: String,
    pub csrf_hash: String,
    pub expires_at: OffsetDateTime,
}

#[derive(Clone, Debug)]
pub struct NewTokenPair {
    pub family_id: Uuid,
    pub client_id: String,
    pub scopes: Vec<String>,
    pub access_token_hash: String,
    pub refresh_token_hash: String,
    pub access_expires_at: OffsetDateTime,
    pub refresh_expires_at: OffsetDateTime,
}

#[derive(Clone, Debug, Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: u64,
    pub refresh_token: String,
    pub scope: String,
}

#[derive(Clone, Debug)]
pub struct OAuthPrincipal {
    pub user_id: Uuid,
    pub client_id: String,
    pub scopes: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefreshOutcome {
    Rotated,
    Invalid,
    Replayed,
}

#[async_trait::async_trait]
pub trait McpOAuthRepository: Send + Sync {
    async fn register_client(&self, client: &OAuthClient) -> anyhow::Result<()>;
    async fn find_client(&self, client_id: &str) -> anyhow::Result<Option<OAuthClient>>;
    async fn create_authorization(&self, authorization: &NewAuthorization) -> anyhow::Result<()>;
    async fn consent_details(
        &self,
        id: Uuid,
        user_id: Uuid,
        csrf_hash: &str,
        now: OffsetDateTime,
    ) -> anyhow::Result<Option<ConsentDetails>>;
    async fn decide_authorization(
        &self,
        id: Uuid,
        user_id: Uuid,
        csrf_hash: &str,
        authorization_code_hash: Option<&str>,
        expires_at: OffsetDateTime,
        now: OffsetDateTime,
    ) -> anyhow::Result<Option<AuthorizationCallback>>;
    async fn exchange_authorization_code(
        &self,
        code_hash: &str,
        client_id: &str,
        redirect_uri: &str,
        code_challenge: &str,
        now: OffsetDateTime,
        tokens: &NewTokenPair,
    ) -> anyhow::Result<bool>;
    async fn rotate_refresh_token(
        &self,
        refresh_token_hash: &str,
        client_id: &str,
        now: OffsetDateTime,
        tokens: &NewTokenPair,
    ) -> anyhow::Result<RefreshOutcome>;
    async fn revoke_token_family(
        &self,
        token_hash: &str,
        now: OffsetDateTime,
    ) -> anyhow::Result<()>;
    async fn authenticate_access_token(
        &self,
        access_token_hash: &str,
        now: OffsetDateTime,
    ) -> anyhow::Result<Option<OAuthPrincipal>>;
}

pub struct McpOAuthService {
    repository: Arc<dyn McpOAuthRepository>,
}

impl McpOAuthService {
    pub fn new(repository: Arc<dyn McpOAuthRepository>) -> Self {
        Self { repository }
    }

    pub async fn register_client(
        &self,
        input: RegisterClientInput,
    ) -> Result<RegisteredClientResponse, OAuthError> {
        if input
            .token_endpoint_auth_method
            .as_deref()
            .is_some_and(|method| method != "none")
            || input.grant_types.as_ref().is_some_and(|grants| {
                grants
                    .iter()
                    .any(|grant| grant != "authorization_code" && grant != "refresh_token")
            })
            || input
                .response_types
                .as_ref()
                .is_some_and(|types| types.iter().any(|response_type| response_type != "code"))
        {
            return Err(OAuthError::new("invalid_client_metadata"));
        }
        if input.redirect_uris.is_empty()
            || input.redirect_uris.len() > 10
            || input
                .redirect_uris
                .iter()
                .any(|uri| !valid_redirect_uri(uri))
        {
            return Err(OAuthError::new("invalid_redirect_uri"));
        }
        let client_name = input
            .client_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("MCP client")
            .chars()
            .take(120)
            .collect::<String>();
        let client = OAuthClient {
            client_id: format!("mcp_{}", Uuid::new_v4().simple()),
            client_name,
            redirect_uris: input.redirect_uris,
        };
        self.repository
            .register_client(&client)
            .await
            .map_err(OAuthError::internal)?;
        Ok(RegisteredClientResponse {
            client_id: client.client_id,
            client_name: client.client_name,
            redirect_uris: client.redirect_uris,
            grant_types: ["authorization_code", "refresh_token"],
            response_types: ["code"],
            token_endpoint_auth_method: "none",
        })
    }

    pub async fn prepare_authorization(
        &self,
        issuer: &str,
        input: AuthorizeInput,
    ) -> Result<PreparedAuthorization, OAuthError> {
        if input.response_type != "code"
            || input.state.is_empty()
            || input.state.len() > 512
            || input.code_challenge_method != "S256"
            || input.code_challenge.len() != 43
            || !input
                .code_challenge
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        {
            return Err(OAuthError::new("invalid_request"));
        }
        if input
            .resource
            .as_deref()
            .is_some_and(|resource| resource != format!("{issuer}/api/mcp"))
        {
            return Err(OAuthError::new("invalid_target"));
        }
        let client = self
            .repository
            .find_client(&input.client_id)
            .await
            .map_err(OAuthError::internal)?
            .ok_or_else(|| OAuthError::new("invalid_client"))?;
        if !client.redirect_uris.contains(&input.redirect_uri) {
            return Err(OAuthError::new("invalid_redirect_uri"));
        }
        let scopes = parse_scopes(input.scope.as_deref())?;
        Ok(PreparedAuthorization {
            client_id: client.client_id,
            client_name: client.client_name,
            redirect_uri: input.redirect_uri,
            state: input.state,
            code_challenge: input.code_challenge,
            scopes,
        })
    }

    pub async fn create_pending_authorization(
        &self,
        prepared: PreparedAuthorization,
        user_id: Uuid,
    ) -> Result<(Uuid, String), OAuthError> {
        let id = Uuid::new_v4();
        let csrf = opaque_token("csrf");
        let authorization = NewAuthorization {
            id,
            client_id: prepared.client_id,
            user_id,
            redirect_uri: prepared.redirect_uri,
            scopes: prepared.scopes,
            state: prepared.state,
            code_challenge: prepared.code_challenge,
            csrf_hash: hash(&csrf),
            expires_at: OffsetDateTime::now_utc() + time::Duration::minutes(10),
        };
        self.repository
            .create_authorization(&authorization)
            .await
            .map_err(OAuthError::internal)?;
        Ok((id, csrf))
    }

    pub async fn consent_details(
        &self,
        id: Uuid,
        csrf: &str,
        user_id: Uuid,
    ) -> Result<ConsentDetails, OAuthError> {
        let details = self
            .repository
            .consent_details(id, user_id, &hash(csrf), OffsetDateTime::now_utc())
            .await
            .map_err(OAuthError::internal)?;
        details.ok_or_else(|| OAuthError::new("invalid_request"))
    }

    pub async fn decide_authorization(
        &self,
        id: Uuid,
        csrf: &str,
        user_id: Uuid,
        approve: bool,
    ) -> Result<String, OAuthError> {
        let code = approve.then(|| opaque_token("code"));
        let code_hash = code.as_deref().map(hash);
        let callback = self
            .repository
            .decide_authorization(
                id,
                user_id,
                &hash(csrf),
                code_hash.as_deref(),
                OffsetDateTime::now_utc() + time::Duration::minutes(1),
                OffsetDateTime::now_utc(),
            )
            .await
            .map_err(OAuthError::internal)?
            .ok_or_else(|| OAuthError::new("invalid_request"))?;
        let mut callback_url = Url::parse(&callback.redirect_uri)
            .map_err(|_| OAuthError::new("invalid_redirect_uri"))?;
        if let Some(code) = code {
            callback_url.query_pairs_mut().append_pair("code", &code);
        } else {
            callback_url
                .query_pairs_mut()
                .append_pair("error", "access_denied");
        }
        callback_url
            .query_pairs_mut()
            .append_pair("state", &callback.state);
        Ok(callback_url.to_string())
    }

    pub async fn exchange_authorization_code(
        &self,
        code: &str,
        client_id: &str,
        redirect_uri: &str,
        verifier: &str,
        resource: Option<&str>,
        issuer: &str,
    ) -> Result<TokenResponse, OAuthError> {
        validate_resource(resource, issuer)?;
        if code.is_empty()
            || verifier.len() < 43
            || verifier.len() > 128
            || !verifier
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
        {
            return Err(OAuthError::new("invalid_grant"));
        }
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let (tokens, response) = self.new_token_pair(client_id, vec![CATALOG_READ_SCOPE.into()]);
        let issued = self
            .repository
            .exchange_authorization_code(
                &hash(code),
                client_id,
                redirect_uri,
                &challenge,
                OffsetDateTime::now_utc(),
                &tokens,
            )
            .await
            .map_err(OAuthError::internal)?;
        if issued {
            Ok(response)
        } else {
            Err(OAuthError::new("invalid_grant"))
        }
    }

    pub async fn refresh_access_token(
        &self,
        refresh_token: &str,
        client_id: &str,
        resource: Option<&str>,
        issuer: &str,
    ) -> Result<TokenResponse, OAuthError> {
        validate_resource(resource, issuer)?;
        let (tokens, response) = self.new_token_pair(client_id, vec![CATALOG_READ_SCOPE.into()]);
        match self
            .repository
            .rotate_refresh_token(
                &hash(refresh_token),
                client_id,
                OffsetDateTime::now_utc(),
                &tokens,
            )
            .await
            .map_err(OAuthError::internal)?
        {
            RefreshOutcome::Rotated => Ok(response),
            RefreshOutcome::Invalid | RefreshOutcome::Replayed => {
                Err(OAuthError::new("invalid_grant"))
            }
        }
    }

    pub async fn revoke(&self, token: &str) -> Result<(), OAuthError> {
        self.repository
            .revoke_token_family(&hash(token), OffsetDateTime::now_utc())
            .await
            .map_err(OAuthError::internal)
    }

    pub async fn authenticate(&self, token: &str) -> Result<OAuthPrincipal, OAuthError> {
        if token.len() < 40
            || token.len() > 128
            || !token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        {
            return Err(OAuthError::new("invalid_token"));
        }
        self.repository
            .authenticate_access_token(&hash(token), OffsetDateTime::now_utc())
            .await
            .map_err(OAuthError::internal)?
            .ok_or_else(|| OAuthError::new("invalid_token"))
    }

    fn new_token_pair(
        &self,
        client_id: &str,
        scopes: Vec<String>,
    ) -> (NewTokenPair, TokenResponse) {
        let access_token = opaque_token("access");
        let refresh_token = opaque_token("refresh");
        let now = OffsetDateTime::now_utc();
        let scopes_string = scopes.join(" ");
        (
            NewTokenPair {
                family_id: Uuid::new_v4(),
                client_id: client_id.to_owned(),
                scopes,
                access_token_hash: hash(&access_token),
                refresh_token_hash: hash(&refresh_token),
                access_expires_at: now + time::Duration::seconds(ACCESS_TTL_SECONDS),
                refresh_expires_at: now + time::Duration::seconds(REFRESH_TTL_SECONDS),
            },
            TokenResponse {
                access_token,
                token_type: "Bearer",
                expires_in: ACCESS_TTL_SECONDS as u64,
                refresh_token,
                scope: scopes_string,
            },
        )
    }
}

#[derive(Clone, Debug)]
pub struct RegisterClientInput {
    pub client_name: Option<String>,
    pub redirect_uris: Vec<String>,
    pub token_endpoint_auth_method: Option<String>,
    pub grant_types: Option<Vec<String>>,
    pub response_types: Option<Vec<String>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RegisteredClientResponse {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub grant_types: [&'static str; 2],
    pub response_types: [&'static str; 1],
    pub token_endpoint_auth_method: &'static str,
}

#[derive(Clone, Debug)]
pub struct AuthorizeInput {
    pub client_id: String,
    pub redirect_uri: String,
    pub response_type: String,
    pub state: String,
    pub code_challenge: String,
    pub code_challenge_method: String,
    pub scope: Option<String>,
    pub resource: Option<String>,
}

#[derive(Debug)]
pub struct OAuthError {
    pub code: String,
    pub internal: Option<anyhow::Error>,
}

impl OAuthError {
    fn new(code: &str) -> Self {
        Self {
            code: code.to_owned(),
            internal: None,
        }
    }

    fn internal(error: anyhow::Error) -> Self {
        Self {
            code: "server_error".to_owned(),
            internal: Some(error),
        }
    }
}

fn parse_scopes(value: Option<&str>) -> Result<Vec<String>, OAuthError> {
    let scopes: Vec<_> = value
        .unwrap_or(CATALOG_READ_SCOPE)
        .split_ascii_whitespace()
        .collect();
    if scopes.len() != 1 || scopes[0] != CATALOG_READ_SCOPE {
        return Err(OAuthError::new("invalid_scope"));
    }
    Ok(vec![CATALOG_READ_SCOPE.to_owned()])
}

fn valid_redirect_uri(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return false;
    }
    if url.scheme() == "https" {
        return true;
    }
    url.scheme() == "http"
        && matches!(
            url.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
        )
        && url.port().is_some()
}

fn validate_resource(resource: Option<&str>, issuer: &str) -> Result<(), OAuthError> {
    if resource.is_some_and(|value| value != format!("{issuer}/api/mcp")) {
        Err(OAuthError::new("invalid_target"))
    } else {
        Ok(())
    }
}

fn hash(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

fn opaque_token(prefix: &str) -> String {
    let mut random = [0; 32];
    random[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    random[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    format!("{prefix}_{}", URL_SAFE_NO_PAD.encode(random))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_uris_allow_https_and_loopback_http_only() {
        assert!(valid_redirect_uri("https://client.example/callback"));
        assert!(valid_redirect_uri("http://127.0.0.1:48920/callback"));
        assert!(valid_redirect_uri("http://localhost:48920/callback"));
        assert!(!valid_redirect_uri("http://client.example/callback"));
        assert!(!valid_redirect_uri(
            "https://user:pass@client.example/callback"
        ));
        assert!(!valid_redirect_uri(
            "https://client.example/callback#fragment"
        ));
    }

    #[test]
    fn only_catalog_read_scope_is_accepted() {
        assert_eq!(
            parse_scopes(None).expect("default scope"),
            vec![CATALOG_READ_SCOPE]
        );
        assert_eq!(
            parse_scopes(Some("catalog:read")).expect("catalog scope"),
            vec![CATALOG_READ_SCOPE]
        );
        assert!(parse_scopes(Some("catalog:write")).is_err());
        assert!(parse_scopes(Some("catalog:read catalog:write")).is_err());
    }
}
