use super::*;
use aip::app::narration;
use axum::http::header;

async fn check(ws: &Shared, id: &str) -> Result<()> {
    ws.person(id).await?;
    app::capability::ensure_person_feature(&ws.pool, id, "aip.narration").await?;
    Ok(())
}
pub(super) async fn list(
    State(ws): State<Shared>,
    Path((id, task)): Path<(String, String)>,
) -> Data {
    check(&ws, &id).await?;
    Ok(Json(
        narration::review_plan(&ws.pool, &ws.root, &id, &task).await?,
    ))
}
#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(super) enum Action {
    Generate { allow_remote: bool, token: String },
    Reject { candidate: String, note: String },
    Accept { candidate: String },
}
pub(super) async fn update(
    State(ws): State<Shared>,
    Path((id, task)): Path<(String, String)>,
    Json(action): Json<Action>,
) -> Data {
    let _guard = ws.lock()?;
    check(&ws, &id).await?;
    let generating = matches!(action, Action::Generate { .. });
    let take = match action {
        Action::Generate {
            allow_remote,
            token,
        } => {
            let current = narration::review_plan(&ws.pool, &ws.root, &id, &task).await?;
            if current["plan"]["token"].as_str() != Some(token.as_str()) {
                return Err(Error(
                    StatusCode::CONFLICT,
                    "稿件、音色或服务已变化，请重新打开配音审核。".into(),
                ));
            }
            narration::generate(&ws.pool, &ws.root, &id, &task, None, allow_remote, false).await?
        }
        Action::Reject { candidate, note } => {
            narration::reject(&ws.pool, &id, &task, &candidate, &note).await?
        }
        Action::Accept { candidate } => {
            narration::accept(&ws.pool, &ws.root, &id, &task, &candidate).await?
        }
    };
    let mut review = narration::review_plan(&ws.pool, &ws.root, &id, &task).await?;
    if generating {
        if let Some(pid) =
            app::production::auto_voice(&ws.pool, &ws.root, &id, &task, &take).await?
        {
            review = narration::review_plan(&ws.pool, &ws.root, &id, &task).await?;
            review["advanced"] = json!(pid);
        }
    }
    Ok(Json(review))
}
pub(super) async fn preview(
    State(ws): State<Shared>,
    Path((id, task, candidate)): Path<(String, String, String)>,
) -> Result<impl IntoResponse> {
    check(&ws, &id).await?;
    let io = |_| Error(StatusCode::INTERNAL_SERVER_ERROR, "读取配音失败".into());
    let dir = tempfile::tempdir().map_err(io)?;
    let file = dir.path().join("voice");
    let info = narration::preview(&ws.pool, &ws.root, &id, &task, &candidate, &file).await?;
    let mime = match info["media_type"].as_str() {
        Some("audio/wav" | "audio/x-wav") => "audio/wav",
        Some("audio/ogg") => "audio/ogg",
        Some("audio/mp4") => "audio/mp4",
        _ => "audio/mpeg",
    };
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "no-store"),
        ],
        tokio::fs::read(file).await.map_err(io)?,
    ))
}
