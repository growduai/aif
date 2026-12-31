//! 任务详情：步骤状态、口播审阅与允许的下一步。动作全部来自 aip 用例，
//! 页面只显示服务端按当前状态算出的 actions。
use super::*;
use axum::{body::Bytes, extract::Multipart, http::header, response::Response};

fn io_error(_: std::io::Error) -> Error {
    Error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "文件读写失败，请检查磁盘空间和权限。".into(),
    )
}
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
async fn owned(ws: &Workspace, id: &str, tid: &str) -> Result<()> {
    ws.person(id).await?;
    let task = app::task::show(&ws.pool, target(tid)?)
        .await
        .map_err(usage_error)?;
    if task.person_id != id {
        return Err(missing());
    }
    Ok(())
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
        "Planned" => actions.push("start"),
        "Running" => actions.push("pause"),
        "ReviewRequired" => match review_status {
            Some("pending") => actions.extend(["accept", "return"]),
            Some("returned")
                if !review
                    .as_ref()
                    .is_some_and(|r| r["artifact_kind"] == "interactive_source") =>
            {
                actions.push("revise")
            }
            // 没有口播稿的审核步骤直接接受
            None => actions.push("accept"),
            _ => {}
        },
        "Paused" => actions.push("resume"),
        _ => {}
    }
    if matches!(state, "NeedsHuman" | "ReviewRequired")
        && info
            .steps
            .iter()
            .any(|s| matches!(s.status.as_str(), "pending" | "running" | "done"))
    {
        actions.push("resolve");
    }
    if !matches!(state, "Completed" | "Cancelled" | "Failed") {
        actions.push("cancel");
    }
    let mut speech = Value::Null;
    if review.as_ref().is_some_and(copy_scene) {
        match speech_plan(ws, id).await {
            Ok(plan) => {
                speech = plan.summary().clone();
                actions.push("experiment");
            }
            Err(e) => speech = json!({"error":e.1}),
        }
    }
    let mut artifacts = vec![];
    for step in &info.steps {
        if let Some(list) = step.output_refs.get("artifacts").and_then(Value::as_array) {
            for (index, a) in list.iter().enumerate() {
                artifacts.push(json!({"step": step.step_id, "index": index, "kind": a["kind"], "path": a["path"], "sha256": a["sha256"]}));
            }
        }
    }
    Ok(
        json!({"task": info, "speech":speech, "review": review, "actions": actions, "artifacts": artifacts}),
    )
    // resolvable 不单独下发：页面按 task.steps 的 status 判断哪些步骤可回填。
}

/// 已登记的产物：按能力响应里的摘要复核后返回，路径不接受浏览器给定。
pub(super) async fn artifact(
    State(ws): State<Shared>,
    Path((id, tid, step, index)): Path<(String, String, String, usize)>,
) -> Result<Response> {
    artifact_response(ws, id, tid, step, index, false).await
}

// iframe 导航无法附加 X-AIF，只接受同源页面内嵌请求。沙箱不给作品同源权限。
pub(super) async fn interactive(
    State(ws): State<Shared>,
    Path((id, tid, step, index)): Path<(String, String, String, usize)>,
    headers: axum::http::HeaderMap,
) -> Result<Response> {
    if !headers
        .get("sec-fetch-site")
        .is_some_and(|h| h == "same-origin")
        || !headers.get("sec-fetch-dest").is_some_and(|h| h == "iframe")
    {
        return Err(Error(
            StatusCode::FORBIDDEN,
            "请从任务详情打开预览。".into(),
        ));
    }
    artifact_response(ws, id, tid, step, index, true).await
}
async fn artifact_response(
    ws: Shared,
    id: String,
    tid: String,
    step: String,
    index: usize,
    interactive: bool,
) -> Result<Response> {
    let p = ws.person(&id).await?;
    let detail = detail_inner(&ws, &p.person_id, target(&tid)?).await?;
    let a = detail["artifacts"]
        .as_array()
        .and_then(|list| {
            list.iter()
                .find(|a| a["step"] == step && a["index"] == index)
        })
        .ok_or_else(missing)?;
    let (path, sha, kind) = (
        a["path"].as_str().unwrap_or_default(),
        a["sha256"].as_str().unwrap_or_default(),
        a["kind"].as_str().unwrap_or_default(),
    );
    if interactive && kind != "interactive_html" {
        return Err(missing());
    }
    let file = app::task::artifact_path(&ws.root, &tid, &step, path).map_err(usage_error)?;
    let bytes = tokio::fs::read(&file).await.map_err(io_error)?;
    if !aip::ids::sha256_hex(&bytes).eq_ignore_ascii_case(sha) {
        return Err(Error(
            StatusCode::CONFLICT,
            "产物已变化，请刷新任务详情。".into(),
        ));
    }
    let mut builder = Response::builder().header(header::CACHE_CONTROL, "no-store");
    builder = match kind {
        "interactive_html" if interactive=>builder.header(header::CONTENT_TYPE,"text/html; charset=utf-8").header(header::CONTENT_SECURITY_POLICY,"sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'; frame-ancestors 'self'"),
        // 预览是本机生成的 HTML，仍按不可信内容对待：禁止脚本与远端加载，沙箱隔离。
        "preview" => builder
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(
                header::CONTENT_SECURITY_POLICY,
                "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:",
            )
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::HeaderName::from_static("sandbox"), ""),
        "check_report" => builder.header(header::CONTENT_TYPE, "text/plain; charset=utf-8"),
        _ => builder
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .header(
                header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"{}\"",
                    path.rsplit('/').next().unwrap_or("artifact")
                ),
            ),
    };
    builder
        .body(axum::body::Body::from(Bytes::from(bytes)))
        .map_err(|_| invalid("无法构造产物响应。"))
}

pub(super) async fn operations(State(ws): State<Shared>) -> Data {
    Ok(Json(json!(app::operations::overview(&ws.pool).await?)))
}

const MAX_IMAGE: usize = 20;
fn is_image(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "webp")
}

/// multipart：`platform`、可选 `title`、多个 `file`。一篇 .md/.txt 文档加最多 20 张图片。
pub(super) async fn article(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> Data {
    let mut platform = String::new();
    let mut title = String::new();
    let dir = tempfile::tempdir().map_err(|_| {
        Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "临时文件操作失败。".into(),
        )
    })?;
    let mut files: Vec<(std::path::PathBuf, &'static str)> = vec![];
    let mut total = 0usize;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| invalid("上传内容不完整。"))?
    {
        match field.name() {
            Some("platform") => {
                platform = field
                    .text()
                    .await
                    .map_err(|_| invalid("上传内容不完整。"))?
            }
            Some("title") => {
                title = field
                    .text()
                    .await
                    .map_err(|_| invalid("上传内容不完整。"))?
            }
            Some("file") => {
                let name = field.file_name().unwrap_or("").to_string();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| invalid("上传内容不完整。"))?;
                total += bytes.len();
                let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
                let kind = match ext.as_str() {
                    "md" | "txt" => "document",
                    e if is_image(e) => "image",
                    _ => {
                        return Err(invalid(
                            "只支持 .md、.txt 文档和 png、jpg、gif、webp 图片。",
                        ))
                    }
                };
                if bytes.is_empty() || bytes.len() > 32 * 1024 * 1024 || total > 128 * 1024 * 1024 {
                    return Err(invalid("单个文件不超过 32 MiB，合计不超过 128 MiB。"));
                }
                // 保留原文件名：文档里的图片引用按相对路径解析，改名会让引用失配。
                let safe = name
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect::<String>();
                let path = dir
                    .path()
                    .join(aip::ids::new_id())
                    .join(if safe.is_empty() {
                        format!("file.{ext}")
                    } else {
                        safe
                    });
                std::fs::create_dir_all(path.parent().unwrap()).map_err(io_error)?;
                tokio::fs::write(&path, &bytes).await.map_err(io_error)?;
                files.push((path, kind));
            }
            _ => {}
        }
    }
    if title.chars().count() > 200 {
        return Err(invalid("标题不超过 200 字。"));
    }
    // 支持的平台由能力清单声明，界面不内置平台名。
    let platforms = app::operations::platforms(&ws.pool)
        .await
        .map_err(usage_error)?;
    if !platforms.is_empty() && !platforms.iter().any(|p| p == &platform) {
        return Err(invalid("请选择支持的平台。"));
    }
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    // 文档必须恰好一篇，由库校验；图片超过上限的部分不静默丢弃，直接拒绝。
    if files.iter().filter(|(_, k)| *k == "image").count() > MAX_IMAGE {
        return Err(invalid("图片最多 20 张。"));
    }
    let mut inputs: Vec<app::adapt::ArticleInput<'_>> = vec![];
    for (path, kind) in &files {
        inputs.push(match *kind {
            "document" => app::adapt::ArticleInput::Document(path),
            _ => app::adapt::ArticleInput::Image(path),
        });
    }
    let (tid, _state) = app::adapt::create_article_task(
        &ws.pool,
        &ws.root,
        &id,
        &platform,
        Some(title.trim()),
        &inputs,
    )
    .await
    .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, &tid).await?))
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
    owned(&ws, &id, &tid).await?;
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
    owned(&ws, &id, &tid).await?;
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
    if input.sha256.as_ref().is_some_and(|s| s.len() != 64) {
        return Err(invalid("审阅版本无效"));
    }
    owned(&ws, &id, tid).await?;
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
    owned(&ws, &id, &tid).await?;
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
    owned(&ws, &id, &tid).await?;
    let dir = tempfile::tempdir().map_err(|_| {
        Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "临时文件操作失败。".into(),
        )
    })?;
    if app::script_review::review(&ws.pool, &ws.root, &tid, None, None)
        .await
        .map_err(usage_error)?["artifact_kind"]
        == "interactive_source"
    {
        return Err(invalid("请上传修改后的 JSON 重新生成预览。"));
    }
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

#[derive(Deserialize)]
pub(super) struct Check {
    source: String,
    step: String,
    index: usize,
    platform: String,
    account: String,
    visibility: String,
    #[serde(default)]
    title: Option<String>,
}
/// 从已审核交付物创建只读的分发检查任务。
pub(super) async fn check(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Check>,
) -> Data {
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    let source = target(&input.source)?;
    let step = target(&input.step)?;
    let (tid, _state, _intent) = app::publish::create_check_task(
        &ws.pool,
        &ws.root,
        &id,
        app::publish::CheckRequest {
            source_task: source,
            source_step: step,
            artifact_index: input.index,
            platform: &input.platform,
            account: &input.account,
            visibility: &input.visibility,
            title: input.title.as_deref(),
        },
    )
    .await
    .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, &tid).await?))
}

#[derive(Deserialize)]
pub(super) struct StatusQuery {
    source: String,
    step: String,
    index: usize,
}

/// 从已保存的公众号草稿回执发起只读状态查询。
pub(super) async fn publish_status(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<StatusQuery>,
) -> Data {
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    let (tid, _state) = app::publish::create_status_task(
        &ws.pool,
        &ws.root,
        &id,
        app::publish::StatusRequest {
            source_task: target(&input.source)?,
            source_step: target(&input.step)?,
            artifact_index: input.index,
        },
    )
    .await
    .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, &tid).await?))
}

/// 已配置账号的元信息，不含 secret。
pub(super) async fn accounts(State(ws): State<Shared>) -> Data {
    Ok(Json(json!(app::accounts::list(&ws.root)?)))
}

/// multipart：`source`、`step`、`index`、`account`、可选 `title`、`cover`（png/jpg）。
/// 从已审核的 article_bundle 创建公众号草稿任务；凭据由任务引擎注入，不经过浏览器。
pub(super) async fn submit(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> Data {
    let mut fields: std::collections::BTreeMap<String, String> = Default::default();
    let mut cover_ext = String::new();
    let mut cover: Option<Bytes> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| invalid("上传内容不完整。"))?
    {
        match field.name() {
            Some("cover") => {
                // 保留上传文件的后缀，库按扩展名校验封面格式。
                cover_ext = field
                    .file_name()
                    .unwrap_or("")
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                cover = Some(
                    field
                        .bytes()
                        .await
                        .map_err(|_| invalid("上传内容不完整。"))?,
                );
            }
            Some(name) => {
                fields.insert(
                    name.into(),
                    field
                        .text()
                        .await
                        .map_err(|_| invalid("上传内容不完整。"))?,
                );
            }
            None => {}
        }
    }
    let cover = cover
        .filter(|c| !c.is_empty() && c.len() <= 2 * 1024 * 1024)
        .ok_or_else(|| invalid("请选择不超过 2 MiB 的封面图。"))?;
    let source = target(fields.get("source").map(String::as_str).unwrap_or_default())?;
    let step = target(fields.get("step").map(String::as_str).unwrap_or_default())?;
    let index: usize = fields
        .get("index")
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| invalid("产物序号无效。"))?;
    let dir = tempfile::tempdir().map_err(|_| {
        Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "临时文件操作失败。".into(),
        )
    })?;
    let cover_path = dir.path().join(format!(
        "cover.{}",
        if matches!(cover_ext.as_str(), "png" | "jpg" | "jpeg") {
            cover_ext.as_str()
        } else {
            "img"
        }
    ));
    tokio::fs::write(&cover_path, &cover)
        .await
        .map_err(io_error)?;
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    let (tid, _state, _intent) = app::publish::create_submit_task(
        &ws.pool,
        &ws.root,
        &id,
        app::publish::SubmitRequest {
            source_task: source,
            source_step: step,
            artifact_index: index,
            account: fields
                .get("account")
                .map(String::as_str)
                .unwrap_or_default(),
            title: fields.get("title").map(String::as_str),
            cover: &cover_path,
        },
    )
    .await
    .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, &tid).await?))
}

/// 人物视角的能力清单：内置能力与已安装的外部能力，带该人物是否加载。
pub(super) async fn person_capabilities(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    let p = ws.person(&id).await?;
    Ok(Json(json!(
        app::capability::person_report(&ws.pool, &p.person_id).await?
    )))
}

#[derive(Deserialize)]
pub(super) struct Loaded {
    enabled: bool,
}
pub(super) async fn set_person_capability(
    State(ws): State<Shared>,
    Path((id, cap)): Path<(String, String)>,
    Json(input): Json<Loaded>,
) -> Data {
    // 能力 ID 允许点号（内置能力形如 aip.studio），其余与 safe_id 一致。
    if cap.is_empty()
        || cap.len() > 64
        || !cap.bytes().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_' | b'.')
        })
    {
        return Err(invalid("能力 ID 无效。"));
    }
    let _guard = ws.lock()?;
    let p = ws.person(&id).await?;
    app::capability::set_person(&ws.pool, &p.person_id, &cap, input.enabled)
        .await
        .map_err(usage_error)?;
    Ok(Json(json!(
        app::capability::person_report(&ws.pool, &p.person_id).await?
    )))
}

#[derive(Deserialize)]
pub(super) struct Resolve {
    step: String,
    #[serde(default)]
    confirm: bool,
    #[serde(default)]
    reset: bool,
    #[serde(default)]
    output_refs: Option<Value>,
}

/// 人工回填步骤结果：confirm 必须附证据；reset 表示核实副作用未落地、允许重试。
/// 回填后任务转 Paused，由页面再发起 resume 继续。
pub(super) async fn resolve(
    State(ws): State<Shared>,
    Path((id, tid)): Path<(String, String)>,
    Json(input): Json<Resolve>,
) -> Data {
    if input.confirm == input.reset {
        return Err(invalid("confirm 与 reset 必须且只能选一个。"));
    }
    let _guard = ws.lock()?;
    owned(&ws, &id, &tid).await?;
    let tid = target(&tid)?;
    let step = target(&input.step)?;
    app::task::resolve_step(&ws.pool, tid, step, input.confirm, input.output_refs)
        .await
        .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, tid).await?))
}

/// 继续已暂停的任务（与 CLI `aip task resume` 相同用例）。
pub(super) async fn resume(
    State(ws): State<Shared>,
    Path((id, tid)): Path<(String, String)>,
) -> Data {
    let _guard = ws.lock()?;
    owned(&ws, &id, &tid).await?;
    let tid = target(&tid)?;
    app::task::run(&ws.pool, &ws.root, tid)
        .await
        .map_err(usage_error)?;
    Ok(Json(detail_inner(&ws, &id, tid).await?))
}

#[derive(Deserialize)]
pub(super) struct NewWechat {
    id: String,
    appid: String,
    secret: String,
}

pub(super) async fn add_wechat(State(ws): State<Shared>, Json(input): Json<NewWechat>) -> Data {
    let _guard = ws.lock()?;
    let accounts = app::accounts::list(&ws.root)?;
    if accounts
        .iter()
        .any(|a| a["platform"] == "wechat" && a["id"] == input.id.as_str())
    {
        return Err(Error(
            StatusCode::CONFLICT,
            "账号引用已存在，请使用其他名称。".into(),
        ));
    }
    app::accounts::set(
        &ws.root,
        "wechat",
        &input.id,
        &input.appid,
        &input.secret,
        "",
    )?;
    Ok(Json(json!(app::accounts::list(&ws.root)?)))
}

pub(super) async fn lesson(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Data {
    ws.person(&id).await?;
    let _shared = app::runtime_lock::shared(&ws.root)?;
    let _lease = app::runtime_lock::reserve(&ws.root, &id)?;
    let (tid, state) = app::file_task::from_revision(
        &ws.pool,
        &ws.root,
        &id,
        body["document"].as_str().unwrap_or_default(),
        body["revision"].as_i64().unwrap_or_default(),
        "lesson.render",
        json!({}),
    )
    .await
    .map_err(usage_error)?;
    Ok(Json(json!({"task_id":tid,"state":state})))
}

fn copy_scene(review: &Value) -> bool {
    review["artifact_kind"] == "interactive_source"
        && matches!(review["status"].as_str(), Some("pending" | "accepted"))
        && review["body"]
            .as_str()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .is_some_and(|v| v["model"] == "copy")
}

async fn speech_plan(ws: &Workspace, id: &str) -> Result<app::speech::SpeechPlan> {
    app::capability::require_provider(&ws.pool, Some(id), "experiment.narrated")
        .await
        .map_err(|_| invalid("请在人物能力中加载互动实验讲解插件 0.2。"))?;
    let lines = serde_json::from_str(include_str!("copy-lines.json"))
        .map_err(|_| invalid("讲解模板损坏。"))?;
    app::speech::prepare(&ws.pool, &ws.root, id, lines)
        .await
        .map_err(usage_error)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Experiment {
    sha256: String,
    plan: String,
    allow_remote: bool,
}

pub(super) async fn experiment(
    State(ws): State<Shared>,
    Path((id, tid)): Path<(String, String)>,
    Json(input): Json<Experiment>,
) -> Data {
    let _shared = app::runtime_lock::shared(&ws.root)?;
    let _lease = app::runtime_lock::reserve(&ws.root, &id)?;
    owned(&ws, &id, &tid).await?;
    let review = app::script_review::review(&ws.pool, &ws.root, &tid, None, None)
        .await
        .map_err(usage_error)?;
    let source = review["body"].as_str().ok_or_else(missing)?;
    let hash = aip::ids::sha256_hex(source.as_bytes());
    if !copy_scene(&review) || review["sha256"] != hash || input.sha256 != hash {
        return Err(invalid("作品状态已变化，请刷新后重新核对。"));
    }
    let person = ws.person(&id).await?;
    let head = timeline::head(&ws.pool, &id, &person.current_branch).await?;
    let dir = tempfile::tempdir().map_err(io_error)?;
    let profile = app::identity::stage(&ws.pool, &ws.root, &id, head.as_deref(), dir.path(), true)
        .await
        .map_err(usage_error)?
        .ok_or_else(|| invalid("请先保存人物品牌素材。"))?;
    let speech = speech_plan(&ws, &id).await?;
    let clips = speech
        .render(&ws.pool, &ws.root, &input.plan, input.allow_remote)
        .await
        .map_err(usage_error)?;
    if head != timeline::head(&ws.pool, &id, &person.current_branch).await? {
        return Err(invalid("人物版本已变化，请重新核对。"));
    }
    tokio::fs::write(dir.path().join("scene.json"), source)
        .await
        .map_err(io_error)?;
    let mut paths = vec![("scene.json".to_string(), "document")];
    for role in ["logo", "intro", "outro"] {
        paths.push((format!("identity-{role}"), role));
    }
    for (i, bytes) in clips.iter().enumerate() {
        let name = format!("voice-{i}.mp3");
        tokio::fs::write(dir.path().join(&name), bytes)
            .await
            .map_err(io_error)?;
        paths.push((name, "voice"));
    }
    let files: Vec<_> = paths
        .iter()
        .map(|(name, kind)| (format!("in/{name}"), dir.path().join(name), *kind))
        .collect();
    let inputs: Vec<_> = files
        .iter()
        .map(|(name, path, kind)| (name.clone(), path.as_path(), *kind))
        .collect();
    let options = json!({"source_task":tid,"source_sha256":hash,"brand":profile["brand"],"commit":head,"speech":speech.summary(),"title":"写时复制 · 人物配音样片"});
    let (task_id, state) = app::file_task::run(
        &ws.pool,
        &ws.root,
        &id,
        "experiment.narrated",
        options,
        &inputs,
        true,
    )
    .await
    .map_err(usage_error)?;
    Ok(Json(json!({"task_id":task_id,"state":state})))
}
