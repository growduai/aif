//! 制作流程沿用 AIP 的审核和交付状态。
use super::*;
use axum::extract::Multipart;
use serde::Deserialize;

const MAX_SOURCE: usize = 8 * 1024 * 1024;
const DEFAULT_CHARS: i64 = 20;

fn usage_error(e: AipError) -> Error {
    match e {
        AipError::ConfigMissing(s) => Error(StatusCode::NOT_FOUND, s),
        // 库对不存在的制作记录抛 Usage；对页面而言就是未找到
        AipError::Usage(s) if s.starts_with("当前人物没有该制作记录") => missing(),
        AipError::Conflict(s) => Error(StatusCode::CONFLICT, s),
        AipError::FormatNotAllowed(s) | AipError::PolicyDenied(s) | AipError::Usage(s) => {
            Error(StatusCode::BAD_REQUEST, s)
        }
        other => other.into(),
    }
}
fn io_error(_: std::io::Error) -> Error {
    Error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "文件读写失败，请检查磁盘空间和权限。".into(),
    )
}
fn chars(n: i64) -> Result<i64> {
    if (1..=10_000).contains(&n) {
        Ok(n)
    } else {
        Err(invalid("字数上限须在 1 到 10000 之间。"))
    }
}

const AIE: &str = "aie:interactive";
async fn choices_for(ws: &Shared, id: &str) -> Result<Vec<String>> {
    let person = ws.person(id).await?;
    let mut choices = Vec::new();
    if app::capability::is_loaded_for_person(&ws.pool, &person.person_id, "aip.production").await? {
        for flow in app::pipeline::available(&ws.pool, Some(&person.person_id)).await? {
            if flow.entry().review
                && (flow.entry().operation == "script.propose"
                    || (flow.selector() == AIE && flow.entry().operation == "interactive.preview"))
            {
                choices.push(flow.selector());
            }
        }
    }
    Ok(choices)
}

pub(super) async fn choices(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    Ok(Json(json!(choices_for(&ws, &id).await?)))
}

/// multipart：可选 `title`、可选 `max_chars`、恰好一个 `file`（.md/.txt/.json，UTF-8 文本）。
/// 创建制作记录并运行首阶段任务；审稿在任务详情中完成。
pub(super) async fn create(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> Data {
    let mut title = String::new();
    let mut pipeline = None;
    let mut max_chars = None;
    let mut source: Option<(std::path::PathBuf, String)> = None;
    let dir = tempfile::tempdir().map_err(|_| {
        Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "临时文件操作失败。".into(),
        )
    })?;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| invalid("上传内容不完整。"))?
    {
        match field.name() {
            Some("pipeline") => {
                pipeline = Some(field.text().await.map_err(|_| invalid("流水线名称无效"))?)
            }
            Some("title") => {
                title = field
                    .text()
                    .await
                    .map_err(|_| invalid("上传内容不完整。"))?
            }
            Some("max_chars") => {
                let raw = field
                    .text()
                    .await
                    .map_err(|_| invalid("上传内容不完整。"))?;
                max_chars = Some(
                    raw.trim()
                        .parse()
                        .map_err(|_| invalid("字数上限必须是整数。"))?,
                );
            }
            Some("file") => {
                if source.is_some() {
                    return Err(invalid("只能选择一个来源文件。"));
                }
                let name = field.file_name().unwrap_or("").to_string();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| invalid("上传内容不完整。"))?;
                let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
                if !matches!(ext.as_str(), "md" | "txt" | "json") {
                    return Err(invalid("制作来源只支持 .md、.txt 或 .json。"));
                }
                if bytes.is_empty() || bytes.len() > MAX_SOURCE {
                    return Err(invalid("来源文件不能为空，且不超过 8 MiB。"));
                }
                let text = std::str::from_utf8(&bytes)
                    .map_err(|_| invalid("制作来源必须是 UTF-8 文本。"))?;
                if text.trim().is_empty() {
                    return Err(invalid("来源文件不能只有空白。"));
                }
                // 保留原文件名：制作记录用它标识来源，任务以 in/<原名> 登记输入。
                let mut safe: String = name
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect();
                if safe.is_empty() || matches!(safe.as_str(), "." | "..") {
                    safe = format!("source.{ext}");
                }
                let path = dir.path().join(aip::ids::new_id()).join(&safe);
                std::fs::create_dir_all(path.parent().unwrap()).map_err(io_error)?;
                tokio::fs::write(&path, &bytes).await.map_err(io_error)?;
                source = Some((path, safe));
            }
            _ => {}
        }
    }
    let (path, source_name) = source.ok_or_else(|| invalid("请选择来源文件。"))?;
    let title = title.trim();
    if title.chars().count() > 200 {
        return Err(invalid("标题不超过 200 字。"));
    }
    let max_chars = chars(max_chars.unwrap_or(DEFAULT_CHARS))?;
    let _guard = ws.lock()?;
    let choices = choices_for(&ws, &id).await?;
    let selected = match pipeline {
        Some(name) if choices.contains(&name) => name,
        None if choices.len() == 1 => choices[0].clone(),
        _ => return Err(invalid("请选择当前人物已授权并加载的制作流水线。")),
    };
    let is_json = source_name.to_ascii_lowercase().ends_with(".json");
    if selected == AIE {
        if !is_json {
            return Err(invalid("互动作品需要 .json 文件。"));
        }
        let bytes = tokio::fs::read(&path).await.map_err(io_error)?;
        if !serde_json::from_slice::<Value>(&bytes).is_ok_and(|v| v.is_object()) {
            return Err(invalid("互动作品必须是有效的 JSON 对象。"));
        }
    } else if is_json {
        return Err(invalid("口播制作需要 .md 或 .txt 文件。"));
    }
    let created = app::production::create(
        &ws.pool,
        &ws.root,
        &id,
        &path,
        (!title.is_empty()).then_some(title),
        "production",
        max_chars,
        DEFAULT_CHARS,
        Some(&selected),
    )
    .await
    .map_err(usage_error)?;
    Ok(Json(json!({
        "production_id": created["production_id"],
        "task_id": created["task_id"],
        "script_task_id": created["task_id"],
        "task_state": created["task_state"],
        "source_name": source_name,
    })))
}

#[derive(Deserialize)]
pub(super) struct Resume {
    #[serde(default)]
    subtitle_chars: Option<i64>,
}

/// 推进到下一个人工门。返回制作记录和最需要人工处理的任务（若有），
/// 页面据此刷新列表并打开任务详情。
pub(super) async fn resume(
    State(ws): State<Shared>,
    Path((id, pid)): Path<(String, String)>,
    Json(input): Json<Resume>,
) -> Data {
    if !safe_id(&pid) {
        return Err(missing());
    }
    let subtitle_chars = input.subtitle_chars.map(chars).transpose()?;
    let _guard = ws.lock()?;
    let person = ws.person(&id).await?;
    let result = app::production::resume(
        &ws.pool,
        &ws.root,
        &person.person_id,
        &pid,
        None,
        subtitle_chars,
    )
    .await
    .map_err(usage_error)?;
    let status = app::production::status(&ws.pool, &ws.root, &person.person_id, &pid)
        .await
        .map_err(usage_error)?;
    let mut p = status["production"].clone();
    for_workshop(&mut p);
    let open_task = result["task_id"].as_str();
    Ok(Json(json!({
        "resume": result,
        "production": p,
        "open_task": open_task,
    })))
}

/// 保留制作页的配音入口。新版流水线将录音作为分镜的前置材料。
pub(super) fn for_workshop(p: &mut Value) {
    let Some(stages) = p["stages"].as_array() else {
        return;
    };
    if p["capability"] == "aie" && p["pipeline"] == "interactive" {
        let delivery = stages
            .iter()
            .find(|s| s["operation"] == "interactive.deliver" && s["state"] == "completed")
            .map(|s| s["task_id"].clone());
        let stage = p["current_stage"].clone();
        if stage.is_string() {
            p["stage"] = stage;
        }
        if let Some(task) = delivery {
            p["delivery_task_id"] = task;
        }
        return;
    }
    let Some(script) = stages.iter().find(|s| s["operation"] == "script.propose") else {
        return;
    };
    let task = script["task_id"].clone();
    let current = stages.iter().find(|s| s["state"] != "completed");
    let stage = current.map(|s| {
        if task.is_string()
            && s["context_task_id"] == task
            && s["needs"]
                .as_array()
                .is_some_and(|needs| needs.iter().any(|n| n["item"] == "recording"))
        {
            json!("narration")
        } else {
            s["stage_id"].clone()
        }
    });
    p["script_task_id"] = task;
    if let Some(stage) = stage {
        p["stage"] = stage;
    }
}

pub(super) async fn export_html(
    State(ws): State<Shared>,
    Path((id, pid)): Path<(String, String)>,
) -> Result<Response> {
    let _guard = ws.lock()?;
    let person = ws.person(&id).await?;
    let mut p = app::production::status(&ws.pool, &ws.root, &person.person_id, &pid)
        .await
        .map_err(usage_error)?["production"]
        .clone();
    for_workshop(&mut p);
    if !p["delivery_task_id"].is_string() {
        return Err(invalid("请先审核互动作品并完成交付任务。"));
    }
    let dir = tempfile::tempdir().map_err(io_error)?;
    let file = dir.path().join("index.html");
    let result = app::production::export(&ws.pool, &ws.root, &person.person_id, &pid, &file)
        .await
        .map_err(usage_error)?;
    let bytes = tokio::fs::read(file).await.map_err(io_error)?;
    if result["sha256"] != aip::ids::sha256_hex(&bytes) {
        return Err(Error(StatusCode::CONFLICT, "交付文件已变化。".into()));
    }
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=index.html",
            ),
        ],
        bytes,
    )
        .into_response())
}

/// Local template shortcut. Reopen an active preview instead of starting a duplicate.
pub(super) async fn template(
    State(ws): State<Shared>,
    Path((id, topic)): Path<(String, String)>,
) -> Data {
    let (source, title) = match topic.as_str() {
        "copy" => (include_str!("scenes/pages.json"), "写时复制实验"),
        "quadratic" => (include_str!("scenes/parabola.json"), "二次函数实验"),
        "projectile" => (include_str!("scenes/flight.json"), "平抛运动实验"),
        _ => return Err(invalid("未知实验模板。")),
    };
    let _guard = ws.lock()?;
    if !choices_for(&ws, &id)
        .await?
        .iter()
        .any(|choice| choice == AIE)
    {
        return Err(invalid("请先为当前人物加载 AIE 和制作流程。"));
    }
    let digest = aip::ids::sha256_hex(source.as_bytes());
    let list = app::production::list(&ws.pool, &ws.root, &id)
        .await
        .map_err(usage_error)?;
    if let Some(task) = list
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| {
            row["source_sha256"] == digest
                && row["capability"] == "aie"
                && row["pipeline"] == "interactive"
                && matches!(row["status"].as_str(), Some("active" | "paused"))
        })
        .and_then(|row| row["stages"].as_array())
        .and_then(|stages| {
            stages
                .iter()
                .find(|s| s["operation"] == "interactive.preview")
        })
        .and_then(|s| s["task_id"].as_str())
    {
        return Ok(Json(json!({"task_id":task,"reused":true})));
    }
    let dir = tempfile::tempdir().map_err(io_error)?;
    let file = dir.path().join(format!("{topic}.json"));
    tokio::fs::write(&file, source).await.map_err(io_error)?;
    let created = app::production::create(
        &ws.pool,
        &ws.root,
        &id,
        &file,
        Some(title),
        "production",
        DEFAULT_CHARS,
        DEFAULT_CHARS,
        Some(AIE),
    )
    .await
    .map_err(usage_error)?;
    Ok(Json(json!({"task_id":created["task_id"],"reused":false})))
}
