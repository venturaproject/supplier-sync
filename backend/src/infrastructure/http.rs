use std::sync::Arc;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    application::api_clients::ApiClientService,
    application::auth::{Account, AuthService},
    application::catalog::{CatalogError, CatalogService, SourceCredentials},
};

#[derive(Clone)]
struct HttpState {
    catalog: Arc<CatalogService>,
    api_clients: Arc<ApiClientService>,
    auth: Arc<AuthService>,
    cookie_secure: bool,
}

#[derive(Deserialize)]
struct ProductQuery {
    q: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
}

#[derive(Deserialize)]
struct ProductAlertsQuery {
    price_change_threshold_percent: Option<u32>,
}

pub fn router(
    catalog: Arc<CatalogService>,
    api_clients: Arc<ApiClientService>,
    auth: Arc<AuthService>,
    cookie_secure: bool,
) -> Router {
    let state = HttpState {
        catalog,
        api_clients,
        auth,
        cookie_secure,
    };
    Router::new()
        .route(
            "/api/v1/health",
            get(|| async { Json(json!({"status":"ok"})) }),
        )
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/password", post(change_password))
        .route("/api/v1/auth/avatar", get(get_avatar).post(save_avatar))
        .route(
            "/api/v1/auth/api-clients",
            get(list_api_clients).post(create_api_client),
        )
        .route(
            "/api/v1/auth/api-clients/{id}",
            axum::routing::delete(revoke_api_client),
        )
        .route("/api/v1/auth/api-client-scopes", get(api_client_scopes))
        .route("/api/v1/auth/token", post(issue_api_token))
        .route("/api/v1/admin/users", get(list_users).post(create_user))
        .route("/api/v1/admin/users/{id}/avatar", get(get_user_avatar))
        .route("/api/v1/admin/users/{id}", patch(update_user))
        .route("/api/v1/admin/users/{id}/active", patch(set_user_active))
        .route(
            "/api/v1/admin/users/{id}/roles",
            get(user_roles).put(assign_roles),
        )
        .route("/api/v1/admin/users/{id}/activity", get(user_activity))
        .route("/api/v1/admin/roles", get(list_roles).post(create_role))
        .route(
            "/api/v1/admin/roles/{id}",
            patch(update_role).delete(delete_role),
        )
        .route("/api/v1/admin/permissions", get(list_permissions))
        .route("/api/v1/sources", get(list_sources).post(create_source))
        .route(
            "/api/v1/sources/{id}",
            patch(update_source).delete(delete_source),
        )
        .route("/api/v1/sync-runs", get(list_sync_runs))
        .route("/api/v1/products", get(list_products))
        .route("/api/v1/product-alerts", get(product_alerts))
        .route("/api/v1/products/{id}/history", get(product_history))
        .route("/api/v1/sources/{provider}/sync", post(sync_source))
        .with_state(state)
}

async fn list_sources(
    State(state): State<HttpState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&state, &headers, "catalog:read").await?;
    Ok(Json(state.catalog.sources().await.map_err(ApiError)?))
}

#[derive(Deserialize)]
struct SourceInput {
    name: String,
    provider: String,
    enabled: bool,
    #[serde(default)]
    sync_interval_minutes: Option<i32>,
    #[serde(default)]
    credential_username: Option<String>,
    #[serde(default)]
    credential_token: Option<String>,
}

#[derive(Deserialize)]
struct UpdateSourceInput {
    name: String,
    enabled: bool,
    #[serde(default)]
    sync_interval_minutes: Option<i32>,
    #[serde(default)]
    credential_username: Option<String>,
    #[serde(default)]
    credential_token: Option<String>,
    #[serde(default)]
    clear_token: bool,
}

async fn create_source(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Json(input): Json<SourceInput>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&state, &headers, "users:write").await?;
    let credentials = SourceCredentials {
        username: input.credential_username,
        token: input.credential_token,
        clear_token: false,
    };
    let source = state
        .catalog
        .create_source(
            &input.name,
            &input.provider,
            input.enabled,
            input.sync_interval_minutes,
            &credentials,
        )
        .await
        .map_err(ApiError)?;
    Ok((StatusCode::CREATED, Json(source)))
}

async fn update_source(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
    Json(input): Json<UpdateSourceInput>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&state, &headers, "users:write").await?;
    let credentials = SourceCredentials {
        username: input.credential_username,
        token: input.credential_token,
        clear_token: input.clear_token,
    };
    let source = state
        .catalog
        .update_source(
            id,
            &input.name,
            input.enabled,
            input.sync_interval_minutes,
            &credentials,
        )
        .await
        .map_err(ApiError)?;
    Ok(Json(source))
}

async fn delete_source(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&state, &headers, "users:write").await?;
    state.catalog.delete_source(id).await.map_err(ApiError)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_sync_runs(
    State(state): State<HttpState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&state, &headers, "catalog:read").await?;
    Ok(Json(state.catalog.sync_runs().await.map_err(ApiError)?))
}

async fn list_products(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Query(query): Query<ProductQuery>,
) -> Result<impl IntoResponse, ApiError> {
    require_catalog_read(&state, &headers).await?;
    let products = state
        .catalog
        .products(
            query.q.as_deref(),
            query.limit.unwrap_or(50),
            query.offset.unwrap_or(0),
        )
        .await
        .map_err(ApiError)?;
    Ok(Json(products))
}

#[derive(Deserialize)]
struct ProductHistoryQuery {
    limit: Option<u32>,
}

async fn product_history(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(product_id): Path<uuid::Uuid>,
    Query(query): Query<ProductHistoryQuery>,
) -> Result<impl IntoResponse, ApiError> {
    require_catalog_read(&state, &headers).await?;
    let history = state
        .catalog
        .product_history(product_id, query.limit.unwrap_or(50))
        .await
        .map_err(ApiError)?;
    Ok(Json(history))
}

async fn product_alerts(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Query(query): Query<ProductAlertsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    require_catalog_read(&state, &headers).await?;
    Ok(Json(
        state
            .catalog
            .product_alerts(query.price_change_threshold_percent.unwrap_or(5))
            .await
            .map_err(ApiError)?,
    ))
}

#[derive(Deserialize)]
struct CreateApiClientInput {
    name: String,
    scopes: Vec<String>,
}

async fn list_api_clients(
    State(state): State<HttpState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let account = require_account(&state, &headers).await?;
    let clients = state
        .api_clients
        .list(account.id)
        .await
        .map_err(api_client_error)?;
    Ok(Json(clients))
}

async fn create_api_client(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Json(input): Json<CreateApiClientInput>,
) -> Result<impl IntoResponse, ApiError> {
    let account = require_account(&state, &headers).await?;
    let created = state
        .api_clients
        .create(account.id, &input.name, input.scopes)
        .await
        .map_err(api_client_error)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"client":created.client,"secret":created.secret})),
    ))
}

async fn revoke_api_client(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let account = require_account(&state, &headers).await?;
    state
        .api_clients
        .revoke(account.id, id)
        .await
        .map_err(api_client_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn api_client_scopes(
    State(state): State<HttpState>,
    headers: HeaderMap,
) -> Result<Json<Vec<&'static str>>, ApiError> {
    require_account(&state, &headers).await?;
    Ok(Json(crate::domain::api_client::API_CLIENT_SCOPES.to_vec()))
}

#[derive(Deserialize)]
struct ApiTokenInput {
    client_id: String,
    client_secret: String,
}

async fn issue_api_token(
    State(state): State<HttpState>,
    Json(input): Json<ApiTokenInput>,
) -> Result<impl IntoResponse, ApiError> {
    let token = state
        .api_clients
        .token(&input.client_id, &input.client_secret)
        .await
        .map_err(api_client_error)?;
    Ok(Json(json!({
        "access_token": token.access_token,
        "token_type": "Bearer",
        "expires_in": token.expires_in,
        "scopes": token.scopes,
    })))
}

async fn require_catalog_read(state: &HttpState, headers: &HeaderMap) -> Result<(), ApiError> {
    if let Some(token) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
    {
        let scopes = state
            .api_clients
            .authenticate(token)
            .await
            .map_err(api_client_error)?;
        return if scopes.iter().any(|scope| scope == "catalog:read") {
            Ok(())
        } else {
            Err(ApiError(CatalogError::Forbidden))
        };
    }
    require_permission(state, headers, "catalog:read")
        .await
        .map(|_| ())
}

fn api_client_error(error: anyhow::Error) -> ApiError {
    match error.to_string().as_str() {
        "invalid_input" => ApiError(CatalogError::InvalidInput),
        "not_found" => ApiError(CatalogError::NotFound),
        "unauthenticated" => ApiError(CatalogError::Unauthenticated),
        _ => ApiError(CatalogError::Internal(error)),
    }
}

async fn sync_source(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(provider): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&state, &headers, "catalog:sync").await?;
    let summary = state
        .catalog
        .synchronize_source(&provider)
        .await
        .map_err(ApiError)?;
    Ok((
        StatusCode::OK,
        Json(json!({
            "synced": summary.fetched_count,
            "created": summary.created_count,
            "updated": summary.updated_count,
            "unchanged": summary.unchanged_count,
        })),
    ))
}

struct ApiError(CatalogError);

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let (status, code) = match self.0 {
            CatalogError::Unauthenticated => (StatusCode::UNAUTHORIZED, "unauthenticated"),
            CatalogError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            CatalogError::Conflict => (StatusCode::CONFLICT, "conflict"),
            CatalogError::InvalidInput => (StatusCode::BAD_REQUEST, "invalid_input"),
            CatalogError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            CatalogError::ProviderUnavailable => (StatusCode::BAD_GATEWAY, "provider_unavailable"),
            CatalogError::Internal(error) => {
                tracing::error!(error = ?error, "Supplier sync request failed");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal_error")
            }
        };
        (status, Json(json!({"error": code}))).into_response()
    }
}

pub(crate) const SESSION_COOKIE: &str = "supplier_sync_session";

#[derive(Deserialize)]
struct LoginInput {
    email: String,
    password: String,
}

#[derive(Deserialize)]
struct CreateUserInput {
    email: String,
    display_name: String,
    password: String,
}

async fn create_user(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Json(input): Json<CreateUserInput>,
) -> Result<(StatusCode, Json<Account>), ApiError> {
    let actor = require_account(&state, &headers).await?;
    let account = state
        .auth
        .create_user(&actor, &input.email, &input.display_name, &input.password)
        .await
        .map_err(|error| match error.to_string().as_str() {
            "forbidden" => ApiError(CatalogError::Forbidden),
            "invalid_input" => ApiError(CatalogError::InvalidInput),
            "account_conflict" => ApiError(CatalogError::Conflict),
            _ => ApiError(CatalogError::Internal(error)),
        })?;
    Ok((StatusCode::CREATED, Json(account)))
}

#[derive(Deserialize)]
struct UpdateUserInput {
    email: String,
    display_name: String,
}
#[derive(Deserialize)]
struct ActiveInput {
    active: bool,
}
#[derive(Deserialize)]
struct PasswordInput {
    current_password: String,
    new_password: String,
}
#[derive(Deserialize)]
struct RoleInput {
    name: String,
    description: String,
    permissions: Vec<String>,
}
#[derive(Deserialize)]
struct RoleUpdateInput {
    description: String,
    permissions: Vec<String>,
}
#[derive(Deserialize)]
struct UserRolesInput {
    role_ids: Vec<uuid::Uuid>,
}

async fn list_users(
    State(state): State<HttpState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Account>>, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state
        .auth
        .list_users(&actor)
        .await
        .map(Json)
        .map_err(auth_error)
}

async fn get_user_avatar(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
) -> Result<Response, ApiError> {
    let actor = require_account(&state, &headers).await?;
    let Some((data, content_type)) = state
        .auth
        .user_avatar(&actor, id)
        .await
        .map_err(auth_error)?
    else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let mut response = Response::new(axum::body::Body::from(data));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type)
            .map_err(|error| ApiError(CatalogError::Internal(error.into())))?,
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=300"),
    );
    Ok(response)
}

async fn update_user(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
    Json(input): Json<UpdateUserInput>,
) -> Result<Json<Account>, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state
        .auth
        .update_user(&actor, id, &input.email, &input.display_name)
        .await
        .map(Json)
        .map_err(auth_error)
}

async fn set_user_active(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
    Json(input): Json<ActiveInput>,
) -> Result<StatusCode, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state
        .auth
        .set_user_active(&actor, id, input.active)
        .await
        .map_err(auth_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn user_roles(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
) -> Result<Json<Vec<crate::application::auth::AccessRole>>, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state
        .auth
        .user_roles(&actor, id)
        .await
        .map(Json)
        .map_err(auth_error)
}

async fn assign_roles(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
    Json(input): Json<UserRolesInput>,
) -> Result<StatusCode, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state
        .auth
        .assign_roles(&actor, id, &input.role_ids)
        .await
        .map_err(auth_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn user_activity(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state
        .auth
        .user_activity(&actor, id)
        .await
        .map(Json)
        .map_err(auth_error)
}

async fn list_roles(
    State(state): State<HttpState>,
    headers: HeaderMap,
) -> Result<Json<Vec<crate::application::auth::AccessRole>>, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state.auth.roles(&actor).await.map(Json).map_err(auth_error)
}

async fn list_permissions(
    State(state): State<HttpState>,
    headers: HeaderMap,
) -> Result<Json<Vec<crate::application::auth::AccessPermission>>, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state
        .auth
        .permissions(&actor)
        .await
        .map(Json)
        .map_err(auth_error)
}

async fn create_role(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Json(input): Json<RoleInput>,
) -> Result<(StatusCode, Json<crate::application::auth::AccessRole>), ApiError> {
    let actor = require_account(&state, &headers).await?;
    let role = state
        .auth
        .save_role(
            &actor,
            None,
            &input.name,
            &input.description,
            &input.permissions,
        )
        .await
        .map_err(auth_error)?;
    Ok((StatusCode::CREATED, Json(role)))
}

async fn update_role(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
    Json(input): Json<RoleUpdateInput>,
) -> Result<Json<crate::application::auth::AccessRole>, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state
        .auth
        .save_role(&actor, Some(id), "", &input.description, &input.permissions)
        .await
        .map(Json)
        .map_err(auth_error)
}

async fn delete_role(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Path(id): Path<uuid::Uuid>,
) -> Result<StatusCode, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state
        .auth
        .delete_role(&actor, id)
        .await
        .map_err(auth_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn change_password(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Json(input): Json<PasswordInput>,
) -> Result<StatusCode, ApiError> {
    let actor = require_account(&state, &headers).await?;
    state
        .auth
        .change_password(&actor, &input.current_password, &input.new_password)
        .await
        .map_err(auth_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_avatar(
    State(state): State<HttpState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let actor = require_account(&state, &headers).await?;
    let Some((data, content_type)) = state.auth.avatar(&actor).await.map_err(auth_error)? else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let mut response = data.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type)
            .map_err(|error| ApiError(CatalogError::Internal(anyhow::Error::from(error))))?,
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=300"),
    );
    Ok(response)
}

async fn save_avatar(
    State(state): State<HttpState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    let actor = require_account(&state, &headers).await?;
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    state
        .auth
        .save_avatar(&actor, &content_type, &body)
        .await
        .map_err(auth_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn login(
    State(state): State<HttpState>,
    Json(input): Json<LoginInput>,
) -> Result<Response, ApiError> {
    let (account, token) = state
        .auth
        .login(&input.email, &input.password)
        .await
        .map_err(|error| {
            if error.to_string() == "unauthenticated" {
                ApiError(CatalogError::Unauthenticated)
            } else {
                tracing::error!(error = ?error, "Login failed");
                ApiError(CatalogError::Internal(error))
            }
        })?;
    let mut response = Json(account).into_response();
    set_session_cookie(&mut response, &token, state.cookie_secure);
    Ok(response)
}

async fn me(State(state): State<HttpState>, headers: HeaderMap) -> Result<Json<Account>, ApiError> {
    Ok(Json(require_account(&state, &headers).await?))
}

async fn logout(State(state): State<HttpState>, headers: HeaderMap) -> Response {
    if let Some(token) = session_token(&headers)
        && let Err(error) = state.auth.logout(Some(&token)).await
    {
        tracing::warn!(error = ?error, "Could not delete user session");
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    clear_session_cookie(&mut response, state.cookie_secure);
    response
}

async fn require_account(state: &HttpState, headers: &HeaderMap) -> Result<Account, ApiError> {
    let token = session_token(headers).ok_or(ApiError(CatalogError::Unauthenticated))?;
    state.auth.current_account(&token).await.map_err(|error| {
        if error.to_string() == "unauthenticated" {
            ApiError(CatalogError::Unauthenticated)
        } else {
            tracing::error!(error = ?error, "Session lookup failed");
            ApiError(CatalogError::Internal(error))
        }
    })
}

async fn require_permission(
    state: &HttpState,
    headers: &HeaderMap,
    permission: &str,
) -> Result<Account, ApiError> {
    let account = require_account(state, headers).await?;
    if account
        .permissions
        .iter()
        .any(|granted| granted == permission)
    {
        Ok(account)
    } else {
        Err(ApiError(CatalogError::Forbidden))
    }
}

fn auth_error(error: anyhow::Error) -> ApiError {
    let code = error.to_string();
    match code.as_str() {
        "unauthenticated" => ApiError(CatalogError::Unauthenticated),
        "forbidden" => ApiError(CatalogError::Forbidden),
        "invalid_input" | "cannot_deactivate_last_admin" => ApiError(CatalogError::InvalidInput),
        "account_conflict" => ApiError(CatalogError::Conflict),
        "account_not_found" | "not_found" => ApiError(CatalogError::NotFound),
        _ => {
            tracing::error!(error = ?error, "User administration request failed");
            ApiError(CatalogError::Internal(error))
        }
    }
}

pub(crate) fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|cookie| {
            let (name, value) = cookie.trim().split_once('=')?;
            (name == SESSION_COOKIE && !value.is_empty()).then(|| value.to_owned())
        })
}

fn set_session_cookie(response: &mut Response, token: &str, secure: bool) {
    let secure = if secure { "; Secure" } else { "" };
    let value =
        format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=604800{secure}");
    if let Ok(value) = HeaderValue::from_str(&value) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
}

fn clear_session_cookie(response: &mut Response, secure: bool) {
    let secure = if secure { "; Secure" } else { "" };
    let value = format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{secure}");
    if let Ok(value) = HeaderValue::from_str(&value) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
}
