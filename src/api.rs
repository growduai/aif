use std::{path::PathBuf, sync::Arc};

use aip::{
    app,
    core::{person::Person, timeline, workspace},
    error::AipError,
};
use axum::{
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{header, Method, StatusCode, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use include_dir::{include_dir, Dir};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::SqlitePool;

mod capabilities;
mod chat;
mod files;
mod growth;
mod market;
mod narration;
mod production;
mod studio;
mod tasks;
#[cfg(test)]
mod tests;
mod versions;
mod work;

static WEB: Dir = include_dir!("$CARGO_MANIFEST_DIR/web/dist");

struct Workspace {
    workers: work::Workers,
    root: PathBuf,
    pool: SqlitePool,
}
type Shared = Arc<Workspace>;
type Result<T> = std::result::Result<T, Error>;
type Data = Result<Json<Value>>;

struct Error(StatusCode, String);
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}
impl From<AipError> for Error {
    fn from(e: AipError) -> Self {
        match e {
            AipError::Busy(_) => Error(StatusCode::CONFLICT, "工作区正在写入，请稍后再试。".into()),
            // 库内 Usage 均为面向用户的校验提示，不含供应商原始错误。
            AipError::Usage(s) => Error(StatusCode::BAD_REQUEST, s),
            // 人物未加载能力等策略拒绝也是面向用户的提示。
            AipError::PolicyDenied(s) => Error(StatusCode::BAD_REQUEST, s),
            AipError::PersonMissing(_) | AipError::ConversationMissing(_) => missing(),
            AipError::ConfigMissing(_) => invalid("模型配置不可用，请检查工作区配置。"),
            _ => {
                // Provider errors may contain request details. Never forward them to logs or the UI.
                eprintln!("AIP: {}", e.code());
                Error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "AIP 操作失败，请刷新核对工作区状态。".into(),
                )
            }
        }
    }
}
fn invalid(msg: &'static str) -> Error {
    Error(StatusCode::BAD_REQUEST, msg.into())
}
fn missing() -> Error {
    Error(StatusCode::NOT_FOUND, "未找到数字人或会话。".into())
}
fn text(s: &str, max: usize) -> Result<&str> {
    let s = s.trim();
    if s.is_empty() || s.contains('\0') || s.chars().count() > max {
        return Err(invalid("请检查内容和长度。"));
    }
    Ok(s)
}
fn safe_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
impl Workspace {
    async fn person(&self, id: &str) -> Result<Person> {
        if !safe_id(id) {
            return Err(missing());
        }
        Ok(app::person::get(&self.pool, id).await?)
    }
    fn lock(&self) -> Result<workspace::WorkspaceGuard> {
        Ok(workspace::acquire_writer_lock(&self.root)?)
    }
}

pub async fn router(root: PathBuf, host: String) -> std::result::Result<Router, AipError> {
    if !workspace::db_path(&root).exists() {
        if root.exists() && std::fs::read_dir(&root)?.next().is_some() {
            return Err(AipError::Usage(
                "请选择已有 AIP 工作区或一个空目录。".into(),
            ));
        }
        app::workspace::init(&root, false).await?;
    }
    let root = root.canonicalize()?;
    let pool = {
        // Allow a finishing turn to release the lock during a quick restart.
        let mut retries = 5;
        let _guard = loop {
            match workspace::acquire_writer_lock(&root) {
                Err(AipError::Busy(_)) if retries > 0 => {
                    retries -= 1;
                    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                }
                result => break result?,
            }
        };
        app::open_workspace(&root).await?
    };
    let upload_limit = DefaultBodyLimit::max(32 * 1024 * 1024);
    let install_limit = DefaultBodyLimit::max(64 * 1024 * 1024);
    Ok(Router::new()
        .route("/api/home", get(home))
        .route(
            "/api/people/{id}/documents",
            get(growth::documents)
                .post(growth::upload)
                .layer(DefaultBodyLimit::max(4 * 1024 * 1024)),
        )
        .route(
            "/api/people/{id}/citations",
            post(work::compare).layer(DefaultBodyLimit::max(6 * 1024 * 1024)),
        )
        .route(
            "/api/people/{id}/citations/verify",
            post(work::verify_sources),
        )
        .route("/api/people/{id}/documents/search", post(growth::search))
        .route(
            "/api/people/{id}/memories",
            get(growth::memories).post(growth::decide),
        )
        .route(
            "/api/people/{id}/growth",
            get(growth::history).post(growth::learn),
        )
        .route("/api/operations", get(tasks::operations))
        .route(
            "/api/accounts",
            get(tasks::accounts).post(tasks::add_wechat),
        )
        .route("/api/capabilities", get(capabilities::get))
        .route(
            "/api/capabilities/builtins",
            get(capabilities::builtins_get),
        )
        .route("/api/capabilities/market", get(market::market))
        .route("/api/capabilities/guide", get(market::guide))
        .route("/api/capabilities/scaffold", post(market::scaffold))
        .route("/api/capabilities/install-dir", post(market::install_dir))
        .route("/api/capabilities/try", post(market::try_run))
        .route(
            "/api/capabilities/trials/{trial}/files/{name}",
            get(market::trial_file),
        )
        .route(
            "/api/capabilities/install",
            post(capabilities::install).layer(install_limit),
        )
        .route(
            "/api/capabilities/{id}/enabled",
            post(capabilities::set_enabled),
        )
        .route("/api/capabilities/{id}/grant", post(capabilities::grant))
        .route("/api/capabilities/{id}/revoke", post(capabilities::revoke))
        .route(
            "/api/capabilities/{id}/uninstall",
            post(capabilities::uninstall),
        )
        .route("/api/models", post(chat::model))
        .route("/api/media-models", get(studio::media_models))
        .route("/api/people", post(create))
        .route("/api/import", post(files::import).layer(upload_limit))
        .route("/api/people/{id}", get(detail))
        .route("/api/people/{id}/profile", post(update_profile))
        .route("/api/people/{id}/persona/{rid}/diff", get(persona_diff))
        .route(
            "/api/people/{id}/persona/{rid}/restore",
            post(restore_persona),
        )
        .route("/api/people/{id}/persona", post(publish))
        .route(
            "/api/people/{id}/versions",
            get(versions::branches).post(versions::change),
        )
        .route("/api/people/{id}/commits", post(commit))
        .route("/api/people/{id}/export", post(files::export))
        .route(
            "/api/people/{id}/assets/{ext}",
            post(files::asset).layer(upload_limit),
        )
        .route(
            "/api/people/{id}/conversations/{cid}/work",
            get(chat::timeline),
        )
        .route("/api/people/{id}/messages/{cid}", get(chat::messages))
        .route(
            "/api/people/{id}/work",
            get(work::dashboard).post(work::dispatch),
        )
        .route("/api/people/{id}/work/{goal}", get(work::history))
        .route("/api/people/{id}/code", post(work::code))
        .route("/api/people/{id}/chat", post(chat::turn))
        .route("/api/people/{id}/studio", get(studio::overview))
        .route(
            "/api/people/{id}/studio/import",
            post(studio::import).layer(upload_limit),
        )
        .route("/api/people/{id}/studio/select", post(studio::select))
        .route("/api/people/{id}/studio/generate", post(studio::generate))
        .route("/api/people/{id}/studio/confirm", post(studio::confirm))
        .route("/api/people/{id}/studio/save", post(studio::save))
        .route(
            "/api/people/{id}/studio/{role}/preview",
            get(studio::preview),
        )
        .route(
            "/api/people/{id}/tasks/{tid}/narration",
            get(narration::list).post(narration::update),
        )
        .route(
            "/api/people/{id}/tasks/{tid}/narration/{candidate}",
            get(narration::preview),
        )
        .route(
            "/api/people/{id}/production-pipelines",
            get(production::choices),
        )
        .route("/api/people/{id}/productions", get(studio::productions))
        .route("/api/people/{id}/tasks", get(studio::tasks))
        .route(
            "/api/people/{id}/capabilities",
            get(tasks::person_capabilities),
        )
        .route(
            "/api/people/{id}/capabilities/{cap}",
            post(tasks::set_person_capability),
        )
        .route("/api/people/{id}/tasks/{tid}", get(tasks::detail))
        .route("/api/people/{id}/tasks/{tid}/pause", post(tasks::pause))
        .route("/api/people/{id}/tasks/{tid}/cancel", post(tasks::cancel))
        .route("/api/people/{id}/tasks/{tid}/resolve", post(tasks::resolve))
        .route("/api/people/{id}/tasks/{tid}/resume", post(tasks::resume))
        .route("/api/people/{id}/tasks/{tid}/accept", post(tasks::accept))
        .route(
            "/api/people/{id}/tasks/{tid}/return",
            post(tasks::return_note),
        )
        .route("/api/people/{id}/tasks/{tid}/revise", post(tasks::revise))
        .route(
            "/api/people/{id}/lesson-sources",
            get(growth::lesson_sources),
        )
        .route("/api/people/{id}/tasks/{tid}/narrate", post(tasks::narrate))
        .route("/api/people/{id}/tasks/lesson", post(tasks::lesson))
        .route("/api/people/{id}/tasks/check", post(tasks::check))
        .route("/api/people/{id}/tasks/status", post(tasks::publish_status))
        .route(
            "/api/people/{id}/tasks/submit",
            post(tasks::submit).layer(upload_limit),
        )
        .route(
            "/api/people/{id}/tasks/article",
            post(tasks::article).layer(upload_limit),
        )
        .route(
            "/api/people/{id}/tasks/production",
            post(production::create).layer(upload_limit),
        )
        .route(
            "/api/people/{id}/productions/{pid}/resume",
            post(production::resume),
        )
        .route(
            "/api/people/{id}/tasks/{tid}/artifacts/{step}/{index}",
            get(tasks::artifact),
        )
        .route(
            "/api/people/{id}/productions/{pid}/export-html",
            post(production::export_html),
        )
        .route(
            "/interactive/{id}/{tid}/{step}/{index}",
            get(tasks::interactive),
        )
        .fallback(get(static_file))
        .with_state(Arc::new(Workspace {
            root,
            pool,
            workers: Default::default(),
        }))
        .layer(middleware::from_fn_with_state(host, local_only)))
}

async fn local_only(State(host): State<String>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    let origin = format!("http://{host}");
    let api = req.uri().path().starts_with("/api/");
    let host_ok = headers.get(header::HOST).is_some_and(|h| h == &host);
    let origin_ok = headers.get(header::ORIGIN).is_none_or(|h| h == &origin);
    let marker_ok = !api || headers.get("x-aif").is_some_and(|h| h == "1");
    let post_ok = req.method() != Method::POST || headers.contains_key(header::ORIGIN);
    if !(host_ok && origin_ok && marker_ok && post_ok) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = app::work_thread::manual(None, next.run(req)).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    if !headers.contains_key(header::CONTENT_SECURITY_POLICY) {
        headers.insert(header::CONTENT_SECURITY_POLICY, "default-src 'self'; img-src 'self' blob: data:; media-src 'self' blob:; frame-src 'self' blob:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'".parse().unwrap());
    }
    response
}

async fn static_file(uri: Uri) -> Response {
    let path = if uri.path() == "/" {
        "index.html"
    } else {
        &uri.path()[1..]
    };
    match WEB.get_file(path) {
        Some(file) => (
            [(
                header::CONTENT_TYPE,
                mime_guess::from_path(path)
                    .first_or_octet_stream()
                    .to_string(),
            )],
            file.contents(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn conversation_title(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = if let Some(cmd) = line.strip_prefix("/work ") {
        let (action, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
        match action {
            "review" => "引用复核",
            "reflect" => "工作复盘",
            "plan" | "research" => rest,
            "project" | "repair" | "revise" | "code" => "项目协作",
            _ => "工作记录",
        }
    } else {
        &line
    };
    title.chars().take(48).collect()
}

async fn home(State(ws): State<Shared>) -> Data {
    let models: Vec<_> = app::model::list(&ws.pool)
        .await?
        .into_iter()
        .filter(|m| m.id != "mock")
        .map(|m| json!({"id":m.id,"provider":m.provider,"model":m.model}))
        .collect();
    // Latest review decides which action to show. Keep the kernel state unchanged.
    let counts: Vec<(String, i64, i64, i64, i64, i64)> = sqlx::query_as(
        "WITH queue AS (
           SELECT person_id,state,coalesce((SELECT status FROM reviews r WHERE r.task_id=t.task_id
           ORDER BY revision DESC LIMIT 1),'') AS decision FROM tasks t
         ) SELECT person_id,SUM(state='ReviewRequired' AND decision!='returned'),
         SUM(state IN ('NeedsHuman','Failed','Paused')),SUM(state='Running'),
         SUM(state='Planned'),SUM(state='ReviewRequired' AND decision='returned')
         FROM queue GROUP BY person_id",
    )
    .fetch_all(&ws.pool)
    .await
    .map_err(AipError::Db)?;
    let mut sessions = app::conversation::list(&ws.pool, None).await?;
    // Compute display titles locally without mutating the conversation or making model calls.
    let snippets: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT c.conversation_id, (SELECT substr(m.content_text,1,96) FROM messages m
          WHERE m.conversation_id=c.conversation_id AND m.role='user'
          ORDER BY m.seq LIMIT 1) FROM conversations c
          WHERE c.status='active' AND trim(c.title) IN ('','未命名对话')",
    )
    .fetch_all(&ws.pool)
    .await
    .map_err(AipError::Db)?;
    let snippets: std::collections::HashMap<_, _> = snippets.into_iter().collect();
    for session in &mut sessions {
        if let Some(Some(text)) = snippets.get(&session.conversation_id) {
            session.title = conversation_title(text);
        }
    }
    let mut people = vec![];
    for p in app::person::list(&ws.pool).await? {
        let completion = completion(&ws, &p).await?;
        let work = counts.iter().find(|row|row.0==p.person_id).map(|(_,review,attention,running,planned,returned)|json!({"planned":planned,"returned":returned,"review":review,"attention":attention,"running":running}));
        people.push(json!({"work":work,"person_id":p.person_id,"display_name":p.display_name,"bio":p.bio,"gender":p.gender,"age":p.age,"birth_month":p.birth_month,"current_branch":p.current_branch,"lifecycle_state":p.lifecycle_state,"completion":completion}));
    }
    Ok(Json(
        json!({"workspace":ws.root.file_name().unwrap_or_default().to_string_lossy(), "people":people,
        "models":models, "sessions":sessions}),
    ))
}

/// 基础构成进度统计人格与表现素材；能力单独返回加载情况，因为能力是否就绪取决于具体任务。
async fn completion(ws: &Workspace, p: &Person) -> Result<Value> {
    let persona = revision(ws, &p.person_id).await?.is_some();
    let studio = app::studio::run(
        &ws.pool,
        &ws.root,
        &p.person_id,
        &p.current_branch,
        app::studio::Action::Status,
    )
    .await?;
    let steps = &studio["steps"];
    let voice = app::studio::valid_candidate(&ws.root, steps, "voice").await;
    let image = app::studio::valid_candidate(&ws.root, steps, "portrait").await;
    let brand = app::studio::valid_candidate(&ws.root, steps, "logo").await
        && app::studio::valid_candidate(&ws.root, steps, "brand").await;
    let video = app::studio::valid_candidate(&ws.root, steps, "intro").await
        && app::studio::valid_candidate(&ws.root, steps, "outro").await;
    let caps = app::capability::person_report(&ws.pool, &p.person_id).await?;
    let parts = [
        ("人格", persona),
        ("声音", voice),
        ("图像", image),
        ("品牌", brand),
        ("视频", video),
    ];
    let done = parts.iter().filter(|(_, d)| *d).count();
    let next = parts
        .iter()
        .find(|(_, d)| !*d)
        .map(|(t, _)| *t)
        .unwrap_or("");
    let loaded = caps.iter().filter(|c| c.loaded).count();
    let external_loaded = caps.iter().filter(|c| c.loaded && c.external).count();
    Ok(
        json!({"avatar":if brand {steps["logo"]["candidate"].as_str()}else{None},"done": done, "total": parts.len(), "next": next,
        "capabilities": {"loaded": loaded, "external_loaded": external_loaded}}),
    )
}

#[derive(Deserialize)]
struct NewPerson {
    name: String,
    #[serde(default)]
    bio: String,
    #[serde(flatten)]
    details: app::person::Details,
}
async fn create(State(ws): State<Shared>, Json(input): Json<NewPerson>) -> Data {
    let name = text(&input.name, 40)?;
    if input.bio.chars().count() > 160 || input.bio.contains('\0') {
        return Err(invalid("简介不超过 160 字。"));
    }
    let _guard = ws.lock()?;
    let p = app::person::create_with_details(
        &ws.pool,
        &ws.root.join("people"),
        name,
        &input.bio,
        input.details,
    )
    .await?;
    Ok(Json(json!(p)))
}

#[derive(Deserialize)]
struct Profile {
    name: String,
    bio: String,
    #[serde(flatten)]
    details: app::person::Details,
    state: String,
    base: Person,
}

async fn update_profile(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Profile>,
) -> Data {
    let _guard = ws.lock()?;
    let p = ws.person(&id).await?;
    if json!(p) != json!(input.base) {
        return Err(Error(
            StatusCode::CONFLICT,
            "资料已变化，请刷新后重试".into(),
        ));
    }
    if input.bio.chars().count() > 160 || input.bio.contains('\0') {
        return Err(invalid("简介不超过 160 字。"));
    }
    let updated = app::person::update_with_details(
        &ws.pool,
        &ws.root.join("people"),
        &id,
        Some(text(&input.name, 40)?),
        Some(&input.bio),
        Some(&input.state),
        input.details,
    )
    .await?;
    Ok(Json(json!(updated)))
}

async fn persona_diff(State(ws): State<Shared>, Path((id, rid)): Path<(String, String)>) -> Data {
    ws.person(&id).await?;
    Ok(Json(
        json!({"diff":app::persona::compare(&ws.pool,&ws.root,&id,&rid).await?}),
    ))
}

#[derive(Deserialize)]
struct RestorePersona {
    base: Option<String>,
}
async fn restore_persona(
    State(ws): State<Shared>,
    Path((id, rid)): Path<(String, String)>,
    Json(input): Json<RestorePersona>,
) -> Data {
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    if revision(&ws, &id).await? != input.base {
        return Err(Error(
            StatusCode::CONFLICT,
            "人格已更新，请刷新后重新比较".into(),
        ));
    }
    let new = app::persona::restore(&ws.pool, &ws.root, &id, &rid).await?;
    Ok(Json(json!({"revision":new})))
}

async fn revision(ws: &Workspace, id: &str) -> Result<Option<String>> {
    Ok(app::persona::list(&ws.pool, id)
        .await?
        .into_iter()
        .find(|r| r.status == "published")
        .map(|r| r.revision_id))
}
async fn detail(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    let p = ws.person(&id).await?;
    let head = timeline::head(&ws.pool, &id, &p.current_branch).await?;
    let commits = match &head {
        Some(h) => timeline::log(&ws.pool, h, 50).await?,
        None => vec![],
    };
    let assets: Vec<_> = app::asset::list(&ws.pool, &id)
        .await?
        .into_iter()
        .map(|a| {
            json!({
                "kind":a.kind,"id":a.asset_id,"name":a.notes,"date":a.registered_at
            })
        })
        .collect();
    let base = revision(&ws, &id).await?;
    let content = app::persona::published_content(&ws.pool, &ws.root, &id).await?;
    Ok(Json(
        json!({"person":p,"history":app::persona::list(&ws.pool,&id).await?,"snapshot_matches":app::persona::snapshot_matches(&ws.pool,&ws.root,&id).await?,"base":base,"persona":content,"commits":commits,"assets":assets,
        "model":app::presentation::chat_profile(&ws.pool,&id).await?,
        "studio":{"confirmed":studio::confirmed(&ws,&id,&p).await?,"total":aip::app::studio::STEPS.len()}}),
    ))
}

#[derive(Deserialize)]
struct Persona {
    content: String,
    base: Option<String>,
}
async fn publish(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Persona>,
) -> Data {
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    if revision(&ws, &id).await? != input.base {
        return Err(Error(
            StatusCode::CONFLICT,
            "人格已在其他窗口更新，请复制你的编辑并刷新核对。".into(),
        ));
    }
    let rid = app::persona::edit(&ws.pool, &ws.root, &id, text(&input.content, 32000)?).await?;
    app::persona::publish(&ws.pool, &id, &rid).await?;
    Ok(Json(json!({"revision":rid})))
}

#[derive(Deserialize)]
struct Commit {
    message: String,
}
async fn commit(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Commit>,
) -> Data {
    let _guard = ws.lock()?;
    let p = ws.person(&id).await?;
    let cid = timeline::commit(
        &ws.pool,
        &ws.root,
        &id,
        &p.current_branch,
        text(&input.message, 160)?,
        "user",
    )
    .await?;
    Ok(Json(json!({"commit":cid})))
}
