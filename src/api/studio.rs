//! 素材工作室：镜像 CLI wizard 对 `app::studio` 的调用，不在 Web 层另造流程。
//! 候选内容只按对象哈希读取，不接受浏览器给出的路径。
use super::*;
use aip::app::{production, providers, studio, task};
use axum::{
    body::Bytes,
    extract::{Multipart, Query},
    http::header,
    response::Response,
};

const MAX_IMPORT: usize = 64 * 1024 * 1024;

fn role(s: &str) -> Result<&'static str> {
    studio::ROLES
        .iter()
        .copied()
        .find(|r| *r == s)
        .ok_or_else(|| invalid("请选择有效的素材环节。"))
}
fn mime(role: &str, bytes: &[u8]) -> &'static str {
    match role {
        "voice" if bytes.starts_with(b"RIFF") => "audio/wav",
        "voice" => "audio/mpeg",
        "brand" => "text/plain; charset=utf-8",
        "portrait" | "logo" => "image/png",
        _ => "video/mp4",
    }
}
fn recipe_view(r: &Value) -> Value {
    json!({
        "provider": r["provider"], "model": r["model"], "prompt": r["prompt"],
        "voice_id": r["voice_id"], "speed": r["speed"], "pitch": r["pitch"],
        "emotion": r["emotion"], "references": r["references"],
    })
}
fn candidate_view(c: &Value) -> Value {
    json!({
        "candidate": c["candidate"], "hash": c["hash"], "imported": c["imported"],
        "confirmed": c["confirmed"] == true, "sources": c["sources"],
        "regenerated_from": c["regenerated_from"], "recipe": recipe_view(&c["recipe"]),
    })
}
fn io_error(_: std::io::Error) -> Error {
    Error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "临时文件操作失败，请检查磁盘空间。".into(),
    )
}

/// 人物页摘要用：已确认且仍有效的环节数。
pub(super) async fn confirmed(ws: &Workspace, id: &str, p: &Person) -> Result<usize> {
    let d = studio::run(
        &ws.pool,
        &ws.root,
        id,
        &p.current_branch,
        studio::Action::Status,
    )
    .await?;
    let mut n = 0;
    for r in studio::STEPS {
        if studio::valid_candidate(&ws.root, &d["steps"], r).await {
            n += 1;
        }
    }
    Ok(n)
}

async fn overview_inner(ws: &Workspace, id: &str) -> Result<Value> {
    let p = ws.person(id).await?;
    let d = studio::run(
        &ws.pool,
        &ws.root,
        id,
        &p.current_branch,
        studio::Action::Status,
    )
    .await?;
    let mut steps = serde_json::Map::new();
    let mut valid_count = 0;
    for r in studio::ROLES {
        let valid = studio::valid_candidate(&ws.root, &d["steps"], r).await;
        let mut view = if d["steps"][r].is_null() {
            json!({"candidate": null, "hash": null, "confirmed": false, "valid": false})
        } else {
            candidate_view(&d["steps"][r])
        };
        view["valid"] = json!(valid);
        if valid && studio::STEPS.contains(&r) {
            valid_count += 1;
        }
        steps.insert(r.into(), view);
    }
    let mut history = serde_json::Map::new();
    if let Some(h) = d["history"].as_object() {
        for (r, list) in h {
            if let Some(items) = list.as_array() {
                history.insert(
                    r.clone(),
                    json!(items.iter().rev().map(candidate_view).collect::<Vec<_>>()),
                );
            }
        }
    }
    let mut options = media_options(ws).await?;
    // 与 CLI 向导一致：没有媒体配置时仍可用 local/import 记录本地导入。
    if !options.iter().any(|o| o["id"] == "local") {
        options.insert(
            0,
            json!({"id":"local","provider":"local","models":{"chat":"import","tts":"import","image":"import","video":"import"},"external":false,"issues":[]}),
        );
    }
    Ok(json!({
        "steps": steps, "history": history, "confirmed": valid_count,
        "total": studio::STEPS.len(), "saved": d["saved"], "providers": options,
    }))
}
pub(super) async fn overview(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    Ok(Json(overview_inner(&ws, &id).await?))
}

#[derive(Deserialize)]
pub(super) struct Candidate {
    #[serde(default)]
    candidate: Option<String>,
}
pub(super) async fn preview(
    State(ws): State<Shared>,
    Path((id, role_name)): Path<(String, String)>,
    Query(q): Query<Candidate>,
) -> Result<Response> {
    let r = role(&role_name)?;
    let p = ws.person(&id).await?;
    let list = studio::run(
        &ws.pool,
        &ws.root,
        &id,
        &p.current_branch,
        studio::Action::Candidates { role: r.into() },
    )
    .await?;
    let items = list["candidates"].as_array().cloned().unwrap_or_default();
    let c = match q.candidate {
        Some(key) => items.iter().find(|c| c["candidate"] == key),
        None => items.first(),
    }
    .ok_or_else(|| Error(StatusCode::NOT_FOUND, "还没有可预览的候选。".into()))?;
    let hash = c["hash"]
        .as_str()
        .ok_or_else(|| Error(StatusCode::NOT_FOUND, "候选内容缺失。".into()))?;
    let bytes = aip::adapters::objects::read_object(&ws.root, hash).await?;
    let mime = mime(r, &bytes).to_string();
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "no-store".into()),
        ],
        Bytes::from(bytes),
    )
        .into_response())
}

#[derive(Deserialize)]
pub(super) struct Target {
    role: String,
    candidate: String,
}
pub(super) async fn select(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Target>,
) -> Data {
    let r = role(&input.role)?;
    if !safe_id(&input.candidate) {
        return Err(invalid("候选编号无效。"));
    }
    let _guard = ws.lock()?;
    let p = ws.person(&id).await?;
    studio::run(
        &ws.pool,
        &ws.root,
        &id,
        &p.current_branch,
        studio::Action::Select {
            role: r.into(),
            candidate: input.candidate,
        },
    )
    .await?;
    Ok(Json(overview_inner(&ws, &id).await?))
}
pub(super) async fn confirm(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Target>,
) -> Data {
    let r = role(&input.role)?;
    if !safe_id(&input.candidate) {
        return Err(invalid("候选编号无效。"));
    }
    let _guard = ws.lock()?;
    let p = ws.person(&id).await?;
    studio::run(
        &ws.pool,
        &ws.root,
        &id,
        &p.current_branch,
        studio::Action::Confirm {
            role: r.into(),
            candidate: input.candidate,
        },
    )
    .await?;
    Ok(Json(overview_inner(&ws, &id).await?))
}

#[derive(Deserialize)]
pub(super) struct Save {
    message: String,
}
pub(super) async fn save(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Save>,
) -> Data {
    let message = text(&input.message, 200)?;
    let _guard = ws.lock()?;
    let p = ws.person(&id).await?;
    studio::run(
        &ws.pool,
        &ws.root,
        &id,
        &p.current_branch,
        studio::Action::Save {
            message: message.into(),
        },
    )
    .await?;
    Ok(Json(overview_inner(&ws, &id).await?))
}

/// multipart：`recipe`（JSON，含 role/provider/model/prompt/voice_id）+ `file`（候选字节）。
/// 导入不调用供应商；配方只记录来源说明。
pub(super) async fn import(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> Data {
    let mut recipe: Option<Value> = None;
    let mut file: Option<Bytes> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| invalid("上传内容不完整。"))?
    {
        match field.name() {
            Some("recipe") => {
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| invalid("上传内容不完整。"))?;
                recipe = Some(
                    serde_json::from_slice(&bytes)
                        .map_err(|_| invalid("配方格式错误，请检查后重试。"))?,
                );
            }
            Some("file") => {
                file = Some(
                    field
                        .bytes()
                        .await
                        .map_err(|_| invalid("上传内容不完整。"))?,
                )
            }
            _ => {}
        }
    }
    let (recipe, bytes) = match (recipe, file) {
        (Some(r), Some(f)) if !f.is_empty() && f.len() <= MAX_IMPORT => (r, f),
        (_, Some(f)) if f.is_empty() => return Err(invalid("请选择非空的候选文件。")),
        (_, Some(_)) => return Err(invalid("文件不能超过 64 MiB。")),
        _ => return Err(invalid("请选择候选文件并填写配方。")),
    };
    let r = role(
        recipe["role"]
            .as_str()
            .ok_or_else(|| invalid("请选择素材环节。"))?,
    )?;
    let mut recipe = recipe;
    if recipe.is_object() {
        for (k, v) in [
            ("provider", "local"),
            ("model", "import"),
            ("prompt", "本地上传"),
        ] {
            if recipe[k].as_str().is_none_or(|s| s.trim().is_empty()) {
                recipe[k] = json!(v);
            }
        }
    }
    recipe.as_object_mut().map(|o| o.remove("role"));
    let dir = tempfile::tempdir().map_err(io_error)?;
    let ext = match r {
        "voice" => "bin",
        "brand" => "txt",
        "portrait" | "logo" => "png",
        _ => "mp4",
    };
    let file = dir.path().join(format!("candidate.{ext}"));
    tokio::fs::write(&file, &bytes).await.map_err(io_error)?;
    let recipe_path = dir.path().join("recipe.json");
    tokio::fs::write(
        &recipe_path,
        serde_json::to_vec(&recipe).map_err(AipError::Json)?,
    )
    .await
    .map_err(io_error)?;
    let _guard = ws.lock()?;
    let p = ws.person(&id).await?;
    studio::run(
        &ws.pool,
        &ws.root,
        &id,
        &p.current_branch,
        studio::Action::Import {
            role: r.into(),
            recipe: recipe_path,
            file,
        },
    )
    .await?;
    Ok(Json(overview_inner(&ws, &id).await?))
}

pub(super) async fn productions(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    ws.person(&id).await?;
    let mut list = production::list(&ws.pool, &ws.root, &id).await?;
    if let Some(rows) = list.as_array_mut() {
        for row in rows {
            // 列表没有 current_stage，审核后的任务状态会先于制作阶段更新。
            if row["capability"] == "aie"
                && row["pipeline"] == "interactive"
                && row["stage"] == "preview"
            {
                if let Some(task) = row["stages"]
                    .as_array()
                    .and_then(|stages| {
                        stages
                            .iter()
                            .find(|s| s["operation"] == "interactive.preview")
                    })
                    .and_then(|s| s["task_id"].as_str())
                {
                    if app::task::show(&ws.pool, task).await?.state == "Completed" {
                        row["current_stage"] = json!("export");
                    }
                }
            }
            super::production::for_workshop(row);
        }
    }
    Ok(Json(list))
}
pub(super) async fn tasks(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    ws.person(&id).await?;
    let times: Vec<(String, String,Option<String>,Option<String>)> =
        sqlx::query_as("SELECT t.task_id,t.created_at,
        (SELECT status FROM reviews r WHERE r.task_id=t.task_id ORDER BY revision DESC LIMIT 1),
        c.conversation_id FROM tasks t LEFT JOIN conversation_work w ON w.task_id=t.task_id
        LEFT JOIN conversations c ON c.conversation_id=w.conversation_id AND c.person_id=t.person_id AND c.status='active'
        WHERE t.person_id=?")
            .bind(&id)
            .fetch_all(&ws.pool)
            .await
            .map_err(AipError::Db)?;
    let times: std::collections::HashMap<_, _> = times
        .into_iter()
        .map(|(id, at, status, cid)| (id, (at, status, cid)))
        .collect();
    let rows: Vec<_> = task::list(&ws.pool, Some(&id))
        .await?
        .into_iter()
        .map(|t| {
            let mut row = json!(t);
            if let Some((at, status, cid)) = times.get(&t.task_id) {
                row["created_at"] = json!(at);
                row["review_status"] = json!(status);
                row["conversation"] = json!(cid);
            }
            row
        })
        .collect();
    Ok(Json(json!(rows)))
}

#[derive(serde::Deserialize)]
pub(super) struct Generation {
    role: String,
    recipe: Value,
    allow_remote: bool,
}

pub(super) async fn generate(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Generation>,
) -> Data {
    if !input.allow_remote {
        return Err(invalid("请先确认本次生成和素材发送范围。"));
    }
    let r = role(&input.role)?;
    if r == "brand" || input.recipe["model"] == "import" {
        return Err(invalid("请使用本地导入或选择可生成素材的模型。"));
    }
    let _guard = ws.lock()?;
    let p = ws.person(&id).await?;
    app::capability::ensure_person_feature(&ws.pool, &id, studio::feature(r)?).await?;
    let dir = tempfile::tempdir().map_err(io_error)?;
    let recipe = dir.path().join("recipe.json");
    tokio::fs::write(
        &recipe,
        serde_json::to_vec(&input.recipe).map_err(AipError::Json)?,
    )
    .await
    .map_err(io_error)?;
    studio::run(
        &ws.pool,
        &ws.root,
        &id,
        &p.current_branch,
        studio::Action::Generate {
            role: r.into(),
            recipe,
            allow_remote: input.allow_remote,
        },
    )
    .await?;
    Ok(Json(overview_inner(&ws, &id).await?))
}

async fn media_options(ws: &Workspace) -> Result<Vec<Value>> {
    Ok(providers::media_options(&ws.pool, &ws.root)
        .await?
        .into_iter()
        .filter(|c| c["kind"] == "media")
        .map(|c| {
            json!({
                "id": c["id"], "provider": c["provider"], "models": c["models"],
                "shared": c["shared"], "external": c["external"], "references": c["references"], "issues": c["issues"],
            })
        })
        .collect())
}

pub(super) async fn media_models(State(ws): State<Shared>) -> Data {
    Ok(Json(json!(media_options(&ws).await?)))
}
