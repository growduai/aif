//! 制作（AIV 口播 → 分镜 → 渲染）：镜像 CLI `aip production create/resume` 对
//! `app::production` 的调用。页面只收集用户选择的来源文件；审稿、配音和成片
//! 复核的人工门仍由库控制，Web 层不另造流程。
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

/// multipart：可选 `title`、可选 `max_chars`、恰好一个 `file`（.md/.txt，UTF-8 文本）。
/// 创建制作记录并运行口播草稿任务；审稿在任务详情中完成。
pub(super) async fn create(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> Data {
    let mut title = String::new();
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
                if !matches!(ext.as_str(), "md" | "txt") {
                    return Err(invalid("制作来源只支持 .md 或 .txt 文本。"));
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
    ws.person(&id).await?;
    let created = app::production::create(
        &ws.pool,
        &ws.root,
        &id,
        &path,
        (!title.is_empty()).then_some(title),
        "production",
        max_chars,
        // 字幕字数与口播字数同源：字幕一行放不下就换行。
        max_chars,
        None,
    )
    .await
    .map_err(usage_error)?;
    Ok(Json(json!({
        "production_id": created["production_id"],
        "pipeline": created["pipeline"],
        "stage": created["stage"],
        "task_id": created["task_id"],
        "task_state": created["task_state"],
        "stages": created["stages"],
        "source_name": source_name,
    })))
}

#[derive(Deserialize)]
pub(super) struct Resume {
    #[serde(default)]
    subtitle_chars: Option<i64>,
    #[serde(default)]
    max_chars: Option<i64>,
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
    let max_chars = input.max_chars.map(chars).transpose()?;
    let _guard = ws.lock()?;
    let person = ws.person(&id).await?;
    let result = app::production::resume(
        &ws.pool,
        &ws.root,
        &person.person_id,
        &pid,
        max_chars,
        subtitle_chars,
    )
    .await
    .map_err(usage_error)?;
    let status = app::production::status(&ws.pool, &ws.root, &person.person_id, &pid)
        .await
        .map_err(usage_error)?;
    let p = &status["production"];
    // 人现在要做什么：阶段声明说缺什么就报缺什么，宿主不替能力方编。
    let (pending, open_task) = pending_work(p);
    Ok(Json(json!({
        "resume": result,
        "production": p,
        "pending": pending,
        "open_task": open_task,
    })))
}

/// 制作记录里现在等人做的事：缺上游材料的阶段，或停在人工审核门的阶段。
///
/// 阶段 id 与缺什么由能力清单声明，页面照着显示，不在自己的代码里写死阶段名。
fn pending_work(production: &serde_json::Value) -> (Value, Value) {
    let stages = production["stages"].as_array().cloned().unwrap_or_default();
    for stage in &stages {
        let missing = stage["needs"].as_array().cloned().unwrap_or_default();
        if missing.is_empty() {
            continue;
        }
        let task = stage["context_task_id"]
            .as_str()
            .or(stage["task_id"].as_str())
            .unwrap_or_default();
        return (
            json!({
                "kind": "material",
                "stage_id": stage["stage_id"],
                "title": stage["title"],
                "task_id": task,
                "missing": missing,
            }),
            json!(task),
        );
    }
    for stage in &stages {
        if stage["state"].as_str() == Some("review") {
            let task = stage["task_id"].as_str().unwrap_or_default();
            return (
                json!({
                    "kind": "review",
                    "stage_id": stage["stage_id"],
                    "title": stage["title"],
                    "task_id": task,
                    "missing": [],
                }),
                json!(task),
            );
        }
    }
    (Value::Null, Value::Null)
}
