//! 能力管理：只暴露 aip 已有的安装、启停、授权、撤销和卸载用例。
//! 安装需要本机目录，只能在 CLI 执行；页面展示清单、来源、权限差异和缺失项。
use super::*;

fn cap_error(e: AipError) -> Error {
    match e {
        AipError::ConfigMissing(s) => Error(StatusCode::NOT_FOUND, s),
        AipError::Conflict(s) => Error(StatusCode::CONFLICT, s),
        AipError::PolicyDenied(s) | AipError::Usage(s) => Error(StatusCode::BAD_REQUEST, s),
        other => other.into(),
    }
}
fn target(id: &str) -> Result<&str> {
    if !safe_id(id) {
        return Err(missing());
    }
    Ok(id)
}
fn permission(s: &str) -> Result<&str> {
    if s.is_empty()
        || s.len() > 64
        || !s
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_'))
    {
        return Err(invalid("权限名无效。"));
    }
    Ok(s)
}
async fn list(ws: &Workspace) -> Result<Value> {
    Ok(json!(app::capability::report(&ws.pool).await?))
}

pub(super) async fn get(State(ws): State<Shared>) -> Data {
    Ok(Json(list(&ws).await?))
}

#[derive(Deserialize)]
pub(super) struct Enabled {
    enabled: bool,
}
pub(super) async fn set_enabled(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Enabled>,
) -> Data {
    let _guard = ws.lock()?;
    app::capability::set_enabled(&ws.pool, target(&id)?, input.enabled)
        .await
        .map_err(cap_error)?;
    Ok(Json(list(&ws).await?))
}

#[derive(Deserialize)]
pub(super) struct Grant {
    permission: String,
}
pub(super) async fn grant(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Grant>,
) -> Data {
    let _guard = ws.lock()?;
    app::capability::grant_installed(
        &ws.pool,
        target(&id)?,
        permission(&input.permission)?,
        "user",
    )
    .await
    .map_err(cap_error)?;
    Ok(Json(list(&ws).await?))
}
pub(super) async fn revoke(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Grant>,
) -> Data {
    let _guard = ws.lock()?;
    app::capability::revoke(&ws.pool, target(&id)?, permission(&input.permission)?)
        .await
        .map_err(cap_error)?;
    Ok(Json(list(&ws).await?))
}
pub(super) async fn uninstall(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    let _guard = ws.lock()?;
    app::capability::uninstall(&ws.pool, target(&id)?)
        .await
        .map_err(cap_error)?;
    Ok(Json(list(&ws).await?))
}
