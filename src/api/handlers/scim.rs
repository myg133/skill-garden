//! Minimal, tenant-scoped SCIM 2.0 server.

use axum::{
    extract::{Path, Query, State},
    http::{header::AUTHORIZATION, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use uuid::Uuid;

use super::helpers::ApiState;
use crate::db::repositories::org_membership::OrgMembershipRepository;
use crate::models::identity::{IdentityStatus, IdentityType, IdentityUpdate, NewIdentity};
use crate::models::org_membership::OrgRole;
use crate::models::tenant::Tenant;

const SCIM_JSON: &str = "application/scim+json";
const LIST_SCHEMA: &str = "urn:ietf:params:scim:api:messages:2.0:ListResponse";
const USER_SCHEMA: &str = "urn:ietf:params:scim:schemas:core:2.0:User";
const GROUP_SCHEMA: &str = "urn:ietf:params:scim:schemas:core:2.0:Group";
const ERROR_SCHEMA: &str = "urn:ietf:params:scim:api:messages:2.0:Error";

fn scim_error(status: StatusCode, detail: impl Into<String>, scim_type: Option<&str>) -> Response {
    let mut body = json!({
        "schemas": [ERROR_SCHEMA],
        "detail": detail.into(),
        "status": status.as_u16().to_string(),
    });
    if let Some(t) = scim_type {
        body["scimType"] = json!(t);
    }
    (
        status,
        [(axum::http::header::CONTENT_TYPE, SCIM_JSON)],
        Json(body),
    )
        .into_response()
}

fn scim_ok(body: Value) -> Response {
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, SCIM_JSON)],
        Json(body),
    )
        .into_response()
}

fn scim_created(body: Value) -> Response {
    (
        StatusCode::CREATED,
        [(axum::http::header::CONTENT_TYPE, SCIM_JSON)],
        Json(body),
    )
        .into_response()
}

async fn authorize(
    state: &ApiState,
    tenant_slug: &str,
    headers: &HeaderMap,
) -> Result<Tenant, Response> {
    let raw = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| scim_error(StatusCode::UNAUTHORIZED, "Bearer token required", None))?;
    let token_tenant = state
        .idp
        .authenticate_scim(raw)
        .await
        .ok_or_else(|| scim_error(StatusCode::UNAUTHORIZED, "Invalid SCIM token", None))?;
    let tenant = state
        .tenant
        .get_by_slug(tenant_slug)
        .await
        .map_err(|_| scim_error(StatusCode::UNAUTHORIZED, "Invalid tenant", None))?
        .ok_or_else(|| scim_error(StatusCode::UNAUTHORIZED, "Invalid tenant", None))?;
    if tenant.id != token_tenant {
        return Err(scim_error(
            StatusCode::UNAUTHORIZED,
            "SCIM token does not match tenant",
            None,
        ));
    }
    Ok(tenant)
}

fn attr_filter(filter: Option<&str>) -> Result<Option<(String, String)>, Response> {
    let Some(filter) = filter.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let (left, right) = filter.split_once(" eq ").ok_or_else(|| {
        scim_error(
            StatusCode::BAD_REQUEST,
            "Only 'attr eq \"value\"' filters are supported",
            Some("invalidFilter"),
        )
    })?;
    let attr = left.trim().to_string();
    let value = right.trim().trim_matches('"').to_string();
    if !matches!(attr.as_str(), "userName" | "externalId" | "displayName") {
        return Err(scim_error(
            StatusCode::BAD_REQUEST,
            "Unsupported filter attribute",
            Some("invalidFilter"),
        ));
    }
    Ok(Some((attr, value)))
}

fn page(query: &HashMap<String, String>) -> (usize, usize) {
    let start = query
        .get("startIndex")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
        .max(1);
    let count = query
        .get("count")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100)
        .clamp(1, 1000);
    (start - 1, count)
}

fn iso(dt: chrono::DateTime<chrono::Utc>) -> String {
    dt.to_rfc3339()
}

fn identity_name(identity: &crate::models::identity::Identity) -> String {
    identity
        .display_name
        .clone()
        .unwrap_or_else(|| identity.name.clone())
}

fn user_json(
    tenant: &Tenant,
    identity: &crate::models::identity::Identity,
    external_id: Option<&str>,
    groups: Vec<Value>,
) -> Value {
    let mut parts = identity.name.splitn(2, ' ');
    let given = parts.next().unwrap_or_default();
    let family = parts.next().unwrap_or_default();
    let mut body = json!({
        "schemas": [USER_SCHEMA],
        "id": identity.id,
        "userName": identity.username.clone().unwrap_or_else(|| identity.name.clone()),
        "name": {"formatted": identity_name(identity), "givenName": given, "familyName": family},
        "displayName": identity_name(identity),
        "active": identity.status == IdentityStatus::Active,
        "emails": identity.email.as_ref().map(|e| json!([{"value": e, "primary": true, "type": "work"}])).unwrap_or_else(|| json!([])),
        "groups": groups,
        "meta": {
            "resourceType": "User",
            "created": iso(identity.created_at),
            "lastModified": iso(identity.updated_at),
            "location": format!("/scim/v2/{}/Users/{}", tenant.slug, identity.id),
        },
    });
    if let Some(external) = external_id {
        body["externalId"] = json!(external);
    }
    body
}

async fn user_groups(state: &ApiState, identity_id: Uuid) -> Vec<Value> {
    OrgMembershipRepository::new(state.agent_repo.pool().clone())
        .list_user_orgs_full(identity_id)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|o| json!({"value": o.id, "display": o.name}))
        .collect()
}

async fn find_identity(
    state: &ApiState,
    tenant: &Tenant,
    external_id: Option<&str>,
    user_name: Option<&str>,
) -> Option<crate::models::identity::Identity> {
    if let Some(ext) = external_id {
        if let Some(m) = state.idp.mapping(tenant.id, "scim", "user", ext).await {
            if let Ok(Some(i)) = state.identity.get(m.local_id).await {
                return Some(i);
            }
        }
    }
    if let Some(name) = user_name {
        if let Ok(Some(i)) = state.identity.get_by_username(name).await {
            return Some(i);
        }
        if name.contains('@') {
            if let Ok(Some(i)) = state.identity.get_by_email(name).await {
                return Some(i);
            }
        }
    }
    None
}

async fn bind_user(state: &ApiState, tenant: &Tenant, identity_id: Uuid) {
    let _ = state
        .tenant_role_assignment
        .assign(identity_id, tenant.id, "member", None)
        .await;
}

fn parse_user(body: &Value) -> Result<(String, Option<String>, Option<String>, bool), Response> {
    let user_name = body
        .get("userName")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            scim_error(
                StatusCode::BAD_REQUEST,
                "userName is required",
                Some("invalidValue"),
            )
        })?
        .to_string();
    let email = body
        .get("emails")
        .and_then(|v| v.as_array())
        .and_then(|a| {
            a.iter()
                .find_map(|e| e.get("value").and_then(|v| v.as_str()))
        })
        .map(str::to_string)
        .or_else(|| user_name.contains('@').then(|| user_name.clone()));
    let display = body
        .get("displayName")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| {
            body.pointer("/name/formatted")
                .and_then(|v| v.as_str())
                .map(str::to_string)
        })
        .or_else(|| {
            let given = body
                .pointer("/name/givenName")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let family = body
                .pointer("/name/familyName")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let full = format!("{} {}", given, family).trim().to_string();
            (!full.is_empty()).then_some(full)
        });
    let active = body.get("active").and_then(|v| v.as_bool()).unwrap_or(true);
    Ok((user_name, email, display, active))
}

pub async fn service_provider_config(
    State(state): State<ApiState>,
    Path(tenant_slug): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(e) = authorize(&state, &tenant_slug, &headers).await {
        return e;
    }
    scim_ok(json!({
        "schemas": ["urn:ietf:params:scim:schemas:core:2.0:ServiceProviderConfig"],
        "documentationUri": "https://www.rfc-editor.org/rfc/rfc7644",
        "patch": {"supported": true},
        "bulk": {"supported": false, "maxOperations": 0, "maxPayloadSize": 0},
        "filter": {"supported": true, "maxResults": 1000},
        "changePassword": {"supported": false},
        "sort": {"supported": false},
        "etag": {"supported": false},
        "authenticationSchemes": [{"type": "oauthbearertoken", "name": "Bearer", "description": "Tenant SCIM token"}]
    }))
}

pub async fn resource_types(
    State(state): State<ApiState>,
    Path(tenant_slug): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(e) = authorize(&state, &tenant_slug, &headers).await {
        return e;
    }
    scim_ok(json!({
        "schemas": [LIST_SCHEMA],
        "totalResults": 2,
        "Resources": [
            {"id": "User", "name": "User", "endpoint": "/Users", "schema": USER_SCHEMA},
            {"id": "Group", "name": "Group", "endpoint": "/Groups", "schema": GROUP_SCHEMA}
        ]
    }))
}

pub async fn list_users(
    State(state): State<ApiState>,
    Path(tenant_slug): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let filter = match attr_filter(query.get("filter").map(String::as_str)) {
        Ok(f) => f,
        Err(e) => return e,
    };
    let (offset, count) = page(&query);

    // 快路径：externalId 精确过滤是 SCIM 客户端查重的热路径（同步服务每轮要调近千次）。
    // 原实现会遍历全部映射并逐个查身份 + 查组成员，900 人时单次请求约 1.4 秒。
    if let Some((attr, value)) = filter.as_ref() {
        if attr == "externalId" {
            let mut resources = Vec::new();
            if let Some(mapping) = state.idp.mapping(tenant.id, "scim", "user", value).await {
                if let Ok(Some(identity)) = state.identity.get(mapping.local_id).await {
                    resources.push(user_json(
                        &tenant,
                        &identity,
                        Some(&mapping.external_id),
                        user_groups(&state, identity.id).await,
                    ));
                }
            }
            return scim_ok(json!({
                "schemas": [LIST_SCHEMA],
                "totalResults": resources.len(),
                "startIndex": 1,
                "itemsPerPage": resources.len(),
                "Resources": resources,
            }));
        }
    }

    let mappings = state
        .idp
        .list_mappings(tenant.id, "scim", "user")
        .await
        .unwrap_or_default();
    let mut users = Vec::new();
    for m in mappings {
        let Ok(Some(identity)) = state.identity.get(m.local_id).await else {
            continue;
        };
        if let Some((attr, value)) = &filter {
            let ok = match attr.as_str() {
                "userName" => {
                    identity.username.as_deref() == Some(value.as_str()) || identity.name == *value
                }
                "externalId" => m.external_id == *value,
                _ => false,
            };
            if !ok {
                continue;
            }
        }
        users.push(user_json(
            &tenant,
            &identity,
            Some(&m.external_id),
            user_groups(&state, identity.id).await,
        ));
    }
    let total = users.len();
    let page_items: Vec<_> = users.into_iter().skip(offset).take(count).collect();
    scim_ok(json!({
        "schemas": [LIST_SCHEMA],
        "totalResults": total,
        "startIndex": offset + 1,
        "itemsPerPage": page_items.len(),
        "Resources": page_items,
    }))
}

pub async fn create_user(
    State(state): State<ApiState>,
    Path(tenant_slug): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let external_id = body
        .get("externalId")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    if let Some(ref ext) = external_id {
        if state
            .idp
            .mapping(tenant.id, "scim", "user", ext)
            .await
            .is_some()
        {
            return scim_error(
                StatusCode::CONFLICT,
                "User already exists",
                Some("uniqueness"),
            );
        }
    }
    let (user_name, email, display, active) = match parse_user(&body) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if let Some(existing) =
        find_identity(&state, &tenant, external_id.as_deref(), Some(&user_name)).await
    {
        bind_user(&state, &tenant, existing.id).await;
        let ext = external_id.clone().unwrap_or_else(|| user_name.clone());
        let _ = state
            .idp
            .upsert_mapping(tenant.id, "scim", "user", &ext, existing.id)
            .await;
        return scim_created(user_json(
            &tenant,
            &existing,
            Some(&ext),
            user_groups(&state, existing.id).await,
        ));
    }
    let identity = match state
        .identity
        .create(NewIdentity {
            identity_type: IdentityType::User,
            name: display.clone().unwrap_or_else(|| user_name.clone()),
            external_id: external_id.clone(),
            username: Some(user_name.clone()),
            display_name: display,
            email,
            avatar_url: None,
            password_hash: None,
            metadata: None,
        })
        .await
    {
        Ok(i) => i,
        Err(e) => return scim_error(StatusCode::BAD_REQUEST, e.to_string(), Some("invalidValue")),
    };
    if !active {
        let _ = state
            .identity
            .update(
                identity.id,
                IdentityUpdate {
                    name: None,
                    display_name: None,
                    email: None,
                    avatar_url: None,
                    password_hash: None,
                    status: Some(IdentityStatus::Suspended),
                    metadata: None,
                },
            )
            .await;
    }
    bind_user(&state, &tenant, identity.id).await;
    let _ = state
        .system_role_assignment
        .assign(identity.id, "skill_user", None)
        .await;
    let ext = external_id.clone().unwrap_or_else(|| user_name.clone());
    let _ = state
        .idp
        .upsert_mapping(tenant.id, "scim", "user", &ext, identity.id)
        .await;
    let fresh = state
        .identity
        .get(identity.id)
        .await
        .ok()
        .flatten()
        .unwrap_or(identity);
    scim_created(user_json(
        &tenant,
        &fresh,
        Some(&ext),
        user_groups(&state, fresh.id).await,
    ))
}

pub async fn get_user(
    State(state): State<ApiState>,
    Path((tenant_slug, user_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Ok(id) = Uuid::parse_str(&user_id) else {
        return scim_error(StatusCode::NOT_FOUND, "User not found", None);
    };
    let Some(mapping) = state
        .idp
        .mapping_by_local(tenant.id, "scim", "user", id)
        .await
    else {
        return scim_error(StatusCode::NOT_FOUND, "User not found", None);
    };
    match state.identity.get(id).await {
        Ok(Some(identity)) => scim_ok(user_json(
            &tenant,
            &identity,
            Some(&mapping.external_id),
            user_groups(&state, id).await,
        )),
        _ => scim_error(StatusCode::NOT_FOUND, "User not found", None),
    }
}

pub async fn replace_user(
    State(state): State<ApiState>,
    Path((tenant_slug, user_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Ok(id) = Uuid::parse_str(&user_id) else {
        return scim_error(StatusCode::NOT_FOUND, "User not found", None);
    };
    if state
        .idp
        .mapping_by_local(tenant.id, "scim", "user", id)
        .await
        .is_none()
    {
        return scim_error(StatusCode::NOT_FOUND, "User not found", None);
    }
    let (user_name, email, display, active) = match parse_user(&body) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let update = IdentityUpdate {
        name: display.clone().or(Some(user_name.clone())),
        display_name: display,
        email,
        avatar_url: None,
        password_hash: None,
        status: Some(if active {
            IdentityStatus::Active
        } else {
            IdentityStatus::Suspended
        }),
        metadata: None,
    };
    match state.identity.update(id, update).await {
        Ok(identity) => {
            bind_user(&state, &tenant, id).await;
            let ext = body
                .get("externalId")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| user_name.clone());
            let _ = state
                .idp
                .upsert_mapping(tenant.id, "scim", "user", &ext, id)
                .await;
            scim_ok(user_json(
                &tenant,
                &identity,
                Some(&ext),
                user_groups(&state, id).await,
            ))
        }
        Err(e) => scim_error(StatusCode::BAD_REQUEST, e.to_string(), Some("invalidValue")),
    }
}

pub async fn patch_user(
    State(state): State<ApiState>,
    Path((tenant_slug, user_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Ok(id) = Uuid::parse_str(&user_id) else {
        return scim_error(StatusCode::NOT_FOUND, "User not found", None);
    };
    let Some(mapping) = state
        .idp
        .mapping_by_local(tenant.id, "scim", "user", id)
        .await
    else {
        return scim_error(StatusCode::NOT_FOUND, "User not found", None);
    };
    let Ok(Some(current)) = state.identity.get(id).await else {
        return scim_error(StatusCode::NOT_FOUND, "User not found", None);
    };
    let mut update = IdentityUpdate {
        name: Some(current.name.clone()),
        display_name: current.display_name.clone(),
        email: current.email.clone(),
        avatar_url: None,
        password_hash: None,
        status: Some(current.status.clone()),
        metadata: None,
    };
    let Some(ops) = body.get("Operations").and_then(|v| v.as_array()) else {
        return scim_error(
            StatusCode::BAD_REQUEST,
            "Operations is required",
            Some("invalidValue"),
        );
    };
    for op in ops {
        let op_type = op
            .get("op")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let path = op.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let value = op.get("value").cloned().unwrap_or(Value::Null);
        match path {
            "active" => {
                let active = value.as_bool().unwrap_or(op_type != "remove");
                update.status = Some(if active {
                    IdentityStatus::Active
                } else {
                    IdentityStatus::Suspended
                });
            }
            "name.givenName" | "name.familyName" | "name.formatted" => {
                let given = body
                    .get("name")
                    .and_then(|v| v.get("givenName"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let family = body
                    .get("name")
                    .and_then(|v| v.get("familyName"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if let Some(s) = value.as_str() {
                    update.name = Some(
                        format!("{} {}", given, family)
                            .trim()
                            .to_string()
                            .max(s.to_string()),
                    );
                    update.display_name = Some(s.to_string());
                }
            }
            "displayName" => {
                if let Some(s) = value.as_str() {
                    update.name = Some(s.to_string());
                    update.display_name = Some(s.to_string());
                }
            }
            "emails" => {
                if let Some(email) = value.as_array().and_then(|a| {
                    a.iter()
                        .find_map(|e| e.get("value").and_then(|v| v.as_str()))
                }) {
                    update.email = Some(email.to_string());
                }
            }
            _ => {}
        }
    }
    match state.identity.update(id, update).await {
        Ok(identity) => scim_ok(user_json(
            &tenant,
            &identity,
            Some(&mapping.external_id),
            user_groups(&state, id).await,
        )),
        Err(e) => scim_error(StatusCode::BAD_REQUEST, e.to_string(), Some("invalidValue")),
    }
}

pub async fn delete_user(
    State(state): State<ApiState>,
    Path((tenant_slug, user_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Ok(id) = Uuid::parse_str(&user_id) else {
        return scim_error(StatusCode::NOT_FOUND, "User not found", None);
    };
    let Some(mapping) = state
        .idp
        .mapping_by_local(tenant.id, "scim", "user", id)
        .await
    else {
        return scim_error(StatusCode::NOT_FOUND, "User not found", None);
    };
    let _ = state
        .identity
        .update(
            id,
            IdentityUpdate {
                name: None,
                display_name: None,
                email: None,
                avatar_url: None,
                password_hash: None,
                status: Some(IdentityStatus::Suspended),
                metadata: None,
            },
        )
        .await;
    let _ = state
        .idp
        .delete_mapping(tenant.id, "scim", "user", &mapping.external_id)
        .await;
    StatusCode::NO_CONTENT.into_response()
}

fn group_json(
    tenant: &Tenant,
    org: &crate::models::organization::Organization,
    external_id: Option<&str>,
    members: Vec<Value>,
) -> Value {
    let name = org.display_name.clone().unwrap_or_else(|| org.name.clone());
    let mut body = json!({
        "schemas": [GROUP_SCHEMA],
        "id": org.id,
        "displayName": name,
        "members": members,
        "meta": {
            "resourceType": "Group",
            "created": iso(org.created_at),
            "lastModified": org.updated_at.map(iso).unwrap_or_else(|| iso(org.created_at)),
            "location": format!("/scim/v2/{}/Groups/{}", tenant.slug, org.id),
        },
    });
    if let Some(ext) = external_id {
        body["externalId"] = json!(ext);
    }
    body
}

async fn group_members(state: &ApiState, org_id: Uuid) -> Vec<Value> {
    OrgMembershipRepository::new(state.agent_repo.pool().clone())
        .list_members(org_id)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|m| json!({"value": m.identity_id, "display": m.name, "type": "User"}))
        .collect()
}

pub async fn list_groups(
    State(state): State<ApiState>,
    Path(tenant_slug): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let filter = match attr_filter(query.get("filter").map(String::as_str)) {
        Ok(f) => f,
        Err(e) => return e,
    };
    let (offset, count) = page(&query);

    // 快路径：同上，externalId 精确过滤直接走映射表，避免遍历全部组织。
    if let Some((attr, value)) = filter.as_ref() {
        if attr == "externalId" {
            let mut resources = Vec::new();
            if let Some(mapping) = state.idp.mapping(tenant.id, "scim", "group", value).await {
                if let Ok(org) = state.organization.get_org(mapping.local_id).await {
                    resources.push(group_json(
                        &tenant,
                        &org,
                        Some(&mapping.external_id),
                        group_members(&state, org.id).await,
                    ));
                }
            }
            return scim_ok(json!({
                "schemas": [LIST_SCHEMA],
                "totalResults": resources.len(),
                "startIndex": 1,
                "itemsPerPage": resources.len(),
                "Resources": resources,
            }));
        }
    }

    let mappings = state
        .idp
        .list_mappings(tenant.id, "scim", "group")
        .await
        .unwrap_or_default();
    let mut groups = Vec::new();
    for m in mappings {
        let Ok(org) = state.organization.get_org(m.local_id).await else {
            continue;
        };
        if let Some((attr, value)) = &filter {
            let name = org.display_name.clone().unwrap_or_else(|| org.name.clone());
            let ok = match attr.as_str() {
                "displayName" => name == *value || org.name == *value,
                "externalId" => m.external_id == *value,
                _ => false,
            };
            if !ok {
                continue;
            }
        }
        groups.push(group_json(
            &tenant,
            &org,
            Some(&m.external_id),
            group_members(&state, org.id).await,
        ));
    }
    let total = groups.len();
    let page_items: Vec<_> = groups.into_iter().skip(offset).take(count).collect();
    scim_ok(json!({
        "schemas": [LIST_SCHEMA],
        "totalResults": total,
        "startIndex": offset + 1,
        "itemsPerPage": page_items.len(),
        "Resources": page_items,
    }))
}

async fn resolve_member_ids(
    state: &ApiState,
    tenant: &Tenant,
    body: &Value,
) -> Result<Vec<Uuid>, Response> {
    let Some(members) = body.get("members").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut ids = Vec::new();
    for member in members {
        let Some(value) = member.get("value").and_then(|v| v.as_str()) else {
            continue;
        };
        let id = Uuid::parse_str(value).map_err(|_| {
            scim_error(
                StatusCode::BAD_REQUEST,
                "Group member must be a SCIM user id",
                Some("invalidValue"),
            )
        })?;
        if state
            .idp
            .mapping_by_local(tenant.id, "scim", "user", id)
            .await
            .is_none()
        {
            return Err(scim_error(
                StatusCode::BAD_REQUEST,
                format!("User {} is not provisioned in this tenant", value),
                Some("invalidValue"),
            ));
        }
        ids.push(id);
    }
    Ok(ids)
}

async fn sync_members(state: &ApiState, tenant: &Tenant, org_id: Uuid, ids: &[Uuid]) {
    let repo = OrgMembershipRepository::new(state.agent_repo.pool().clone());
    let current = repo.list_members(org_id).await.unwrap_or_default();
    for m in current {
        if !ids.contains(&m.identity_id) {
            let _ = repo.remove_member(m.identity_id, org_id).await;
        }
    }
    for id in ids {
        let _ = repo.add_member(*id, org_id, OrgRole::Member, None).await;
        bind_user(state, tenant, *id).await;
    }
}

pub async fn create_group(
    State(state): State<ApiState>,
    Path(tenant_slug): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Some(display_name) = body
        .get("displayName")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
    else {
        return scim_error(
            StatusCode::BAD_REQUEST,
            "displayName is required",
            Some("invalidValue"),
        );
    };
    let external_id = body
        .get("externalId")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    if let Some(ref ext) = external_id {
        if state
            .idp
            .mapping(tenant.id, "scim", "group", ext)
            .await
            .is_some()
        {
            return scim_error(
                StatusCode::CONFLICT,
                "Group already exists",
                Some("uniqueness"),
            );
        }
    }
    let slug = format!("scim-{}", Uuid::new_v4().simple());
    let org = match state
        .organization
        .create_org(
            display_name.to_string(),
            Some(slug),
            Some(display_name.to_string()),
            None,
            Some(tenant.id),
        )
        .await
    {
        Ok(o) => o,
        Err(e) => return scim_error(StatusCode::BAD_REQUEST, e.to_string(), Some("invalidValue")),
    };
    let members = match resolve_member_ids(&state, &tenant, &body).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    sync_members(&state, &tenant, org.id, &members).await;
    let ext = external_id.unwrap_or_else(|| display_name.to_string());
    let _ = state
        .idp
        .upsert_mapping(tenant.id, "scim", "group", &ext, org.id)
        .await;
    scim_created(group_json(
        &tenant,
        &org,
        Some(&ext),
        group_members(&state, org.id).await,
    ))
}

pub async fn get_group(
    State(state): State<ApiState>,
    Path((tenant_slug, group_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Ok(id) = Uuid::parse_str(&group_id) else {
        return scim_error(StatusCode::NOT_FOUND, "Group not found", None);
    };
    let Some(mapping) = state
        .idp
        .mapping_by_local(tenant.id, "scim", "group", id)
        .await
    else {
        return scim_error(StatusCode::NOT_FOUND, "Group not found", None);
    };
    match state.organization.get_org(id).await {
        Ok(org) => scim_ok(group_json(
            &tenant,
            &org,
            Some(&mapping.external_id),
            group_members(&state, id).await,
        )),
        Err(_) => scim_error(StatusCode::NOT_FOUND, "Group not found", None),
    }
}

pub async fn replace_group(
    State(state): State<ApiState>,
    Path((tenant_slug, group_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Ok(id) = Uuid::parse_str(&group_id) else {
        return scim_error(StatusCode::NOT_FOUND, "Group not found", None);
    };
    let Some(mapping) = state
        .idp
        .mapping_by_local(tenant.id, "scim", "group", id)
        .await
    else {
        return scim_error(StatusCode::NOT_FOUND, "Group not found", None);
    };
    let Some(display_name) = body
        .get("displayName")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
    else {
        return scim_error(
            StatusCode::BAD_REQUEST,
            "displayName is required",
            Some("invalidValue"),
        );
    };
    let org = match state
        .organization
        .update_org(
            id,
            display_name.to_string(),
            Some(display_name.to_string()),
            None,
        )
        .await
    {
        Ok(o) => o,
        Err(e) => return scim_error(StatusCode::BAD_REQUEST, e.to_string(), Some("invalidValue")),
    };
    let members = match resolve_member_ids(&state, &tenant, &body).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    sync_members(&state, &tenant, id, &members).await;
    scim_ok(group_json(
        &tenant,
        &org,
        Some(&mapping.external_id),
        group_members(&state, id).await,
    ))
}

pub async fn patch_group(
    State(state): State<ApiState>,
    Path((tenant_slug, group_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Ok(id) = Uuid::parse_str(&group_id) else {
        return scim_error(StatusCode::NOT_FOUND, "Group not found", None);
    };
    let Some(mapping) = state
        .idp
        .mapping_by_local(tenant.id, "scim", "group", id)
        .await
    else {
        return scim_error(StatusCode::NOT_FOUND, "Group not found", None);
    };
    let Ok(mut org) = state.organization.get_org(id).await else {
        return scim_error(StatusCode::NOT_FOUND, "Group not found", None);
    };
    if let Some(display_name) = body.get("displayName").and_then(|v| v.as_str()) {
        if let Ok(updated) = state
            .organization
            .update_org(
                id,
                display_name.to_string(),
                Some(display_name.to_string()),
                None,
            )
            .await
        {
            org = updated;
        }
    }
    if let Some(ops) = body.get("Operations").and_then(|v| v.as_array()) {
        let mut current = group_members(&state, id).await;
        for op in ops {
            let op_type = op
                .get("op")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let path = op.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if !path.starts_with("members") {
                continue;
            }
            let values = op
                .get("value")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if op_type == "remove" {
                for value in values {
                    if let Some(uid) = value
                        .get("value")
                        .and_then(|v| v.as_str())
                        .and_then(|v| Uuid::parse_str(v).ok())
                    {
                        current.retain(|m| {
                            m.get("value").and_then(|v| v.as_str()) != Some(&uid.to_string())
                        });
                    }
                }
            } else {
                for value in values {
                    if let Some(uid) = value.get("value").and_then(|v| v.as_str()) {
                        if !current
                            .iter()
                            .any(|m| m.get("value").and_then(|v| v.as_str()) == Some(uid))
                        {
                            current.push(value.clone());
                        }
                    }
                }
            }
        }
        let ids = current
            .iter()
            .filter_map(|m| {
                m.get("value")
                    .and_then(|v| v.as_str())
                    .and_then(|v| Uuid::parse_str(v).ok())
            })
            .collect::<Vec<_>>();
        sync_members(&state, &tenant, id, &ids).await;
    }
    scim_ok(group_json(
        &tenant,
        &org,
        Some(&mapping.external_id),
        group_members(&state, id).await,
    ))
}

pub async fn delete_group(
    State(state): State<ApiState>,
    Path((tenant_slug, group_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let tenant = match authorize(&state, &tenant_slug, &headers).await {
        Ok(t) => t,
        Err(e) => return e,
    };
    let Ok(id) = Uuid::parse_str(&group_id) else {
        return scim_error(StatusCode::NOT_FOUND, "Group not found", None);
    };
    let Some(mapping) = state
        .idp
        .mapping_by_local(tenant.id, "scim", "group", id)
        .await
    else {
        return scim_error(StatusCode::NOT_FOUND, "Group not found", None);
    };
    let repo = OrgMembershipRepository::new(state.agent_repo.pool().clone());
    for m in repo.list_members(id).await.unwrap_or_default() {
        let _ = repo.remove_member(m.identity_id, id).await;
    }
    let _ = state
        .idp
        .delete_mapping(tenant.id, "scim", "group", &mapping.external_id)
        .await;
    StatusCode::NO_CONTENT.into_response()
}
