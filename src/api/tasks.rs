//! 任务详情：步骤状态、口播审阅与允许的下一步。动作全部来自 aip 用例，
//! 页面只显示服务端按当前状态算出的 actions。
use super::*;

fn target(s: &str) -> Result<&str> {
    if !safe_id(s) {
        return Err(missing());
    }
    Ok(s)
}
fn usage_error(e: AipError) -> Error {
    match &e {
        AipError::Usage(s) if s.starts_with("任务不存在") => return missing(),
        _ => {}
    }
    match e {
        AipError::ConfigMissing(s) => Error(StatusCode::NOT_FOUND, s),
        AipError::Conflict(s) => Error(StatusCode::CONFLICT, s),
        AipError::PolicyDenied(s) | AipError::Usage(s) => Error(StatusCode::BAD_REQUEST, s),
        other => other.into(),
    }
}
async fn detail_inner(ws: &Workspace, id: &str, tid: &str) -> Result<Value> {
    let p = ws.person(id).await?;
    let info = app::task::show(&ws.pool, tid).await.map_err(usage_error)?;
    if info.person_id != p.person_id {
        return Err(missing());
    }
    let state = info.state.as_str();
    let review = if matches!(state, "ReviewRequired" | "Completed") {
        app::script_review::review(&ws.pool, &ws.root, tid, None, None)
            .await
            .ok()
    } else {
        None
    };
    let review_status = review.as_ref().and_then(|r| r["status"].as_str());
    let mut actions = vec![];
    match state {
        "Running" => actions.push("pause"),
        "ReviewRequired" => match review_status {
            Some("pending") => actions.extend(["accept", "return"]),
            Some("returned") => actions.push("revise"),
            // 没有口播稿的审核步骤直接接受
            None => actions.push("accept"),
            _ => {}
        },
        _ => {}
    }
    if !matches!(state, "Completed" | "Cancelled" | "Failed") {
        actions.push("cancel");
    }
    Ok(json!({"task": info, "review": review, "actions": actions}))
}
pub(super) async fn detail(
    State(ws): State<Shared>,
    Path((id, tid)): Path<(String, String)>,
) -> Data {
    Ok(Json(detail_inner(&ws, &id, target(&tid)?).await?))
}

pub(super) async fn pause(
    State(ws): State<Shared>,
    Path((id, tid)): Path<(String, String)>,
) -> Data {
    let _guard = ws.lock()?;
    app::task::pause(&ws.pool, target(&tid)?)
        .await
        .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, &tid).await?))
}
pub(super) async fn cancel(
    State(ws): State<Shared>,
    Path((id, tid)): Path<(String, String)>,
) -> Data {
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    app::task::cancel(&ws.pool, target(&tid)?)
        .await
        .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, &tid).await?))
}

#[derive(Deserialize)]
pub(super) struct Accept {
    #[serde(default)]
    sha256: Option<String>,
}
pub(super) async fn accept(
    State(ws): State<Shared>,
    Path((id, tid)): Path<(String, String)>,
    Json(input): Json<Accept>,
) -> Data {
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    let tid = target(&tid)?;
    let has_script = app::script_review::review(&ws.pool, &ws.root, tid, None, None)
        .await
        .is_ok();
    let sha = match (has_script, input.sha256.as_deref()) {
        (true, Some(s)) if s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()) => Some(s),
        (true, _) => return Err(invalid("审阅版本无效，请刷新后重试。")),
        (false, None) => None,
        (false, Some(_)) => return Err(invalid("这个任务没有口播稿，请直接接受。")),
    };
    app::task::accept_checked(&ws.pool, tid, sha)
        .await
        .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, tid).await?))
}

#[derive(Deserialize)]
pub(super) struct Return {
    note: String,
}
pub(super) async fn return_note(
    State(ws): State<Shared>,
    Path((id, tid)): Path<(String, String)>,
    Json(input): Json<Return>,
) -> Data {
    let note = text(&input.note, 2000)?;
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    app::script_review::review(&ws.pool, &ws.root, target(&tid)?, Some(note), None)
        .await
        .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, &tid).await?))
}

#[derive(Deserialize)]
pub(super) struct Revise {
    body: String,
}
pub(super) async fn revise(
    State(ws): State<Shared>,
    Path((id, tid)): Path<(String, String)>,
    Json(input): Json<Revise>,
) -> Data {
    let body = text(&input.body, 200000)?;
    if body.contains('\0') {
        return Err(invalid("口播稿内容无效。"));
    }
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    let dir = tempfile::tempdir().map_err(|_| {
        Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "临时文件操作失败。".into(),
        )
    })?;
    let path = dir.path().join("revision.md");
    tokio::fs::write(&path, body).await.map_err(|_| {
        Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "临时文件操作失败。".into(),
        )
    })?;
    app::script_review::review(&ws.pool, &ws.root, target(&tid)?, None, Some(&path))
        .await
        .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, &tid).await?))
}
