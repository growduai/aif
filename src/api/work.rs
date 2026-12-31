//! Person-scoped adapters. Plans, scheduling and acceptance stay in AIP.
use super::*;
use aip::{app::goal, services::tools};
use std::{collections::HashMap, sync::Mutex, time::Duration};

pub(super) type Workers = Mutex<HashMap<String, Arc<Worker>>>;
#[derive(Default)]
pub(super) struct Worker {
    error: Mutex<Option<String>>,
}
async fn poll(ws: &Workspace, id: &str) -> Result<Value> {
    let _shared = app::runtime_lock::shared(&ws.root)?;
    let _lease = app::runtime_lock::reserve(&ws.root, id)?;
    Ok(json!(goal::poll(&ws.pool, &ws.root, id, 8).await?))
}

fn start(ws: &Shared, id: String) {
    let mut workers = ws.workers.lock().unwrap();
    if workers.contains_key(&id) {
        return;
    }
    let state = Arc::new(Worker::default());
    workers.insert(id.clone(), state.clone());
    let weak = Arc::downgrade(ws);
    tokio::spawn(async move {
        loop {
            {
                let Some(ws) = weak.upgrade() else { break };
                if !ws
                    .workers
                    .lock()
                    .unwrap()
                    .get(&id)
                    .is_some_and(|w| Arc::ptr_eq(w, &state))
                {
                    break;
                }
                let err = poll(&ws, &id).await.err().map(|e| e.1);
                *state.error.lock().unwrap() = err;
            }
            tokio::time::sleep(Duration::from_secs(15)).await;
        }
    });
}

pub(super) async fn dashboard(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    ws.person(&id).await?;
    let pool = &ws.pool;
    let jobs = goal::list(pool, &id).await?;
    let agenda = goal::agenda(pool, &id).await?;
    let health = goal::health(pool, &id).await?;
    let lessons = goal::lessons(pool, &id).await?;
    let experience = goal::experience(pool, &id).await?;
    let workers = ws.workers.lock().unwrap();
    let worker = workers.get(&id);
    let error = worker.and_then(|w| w.error.lock().unwrap().clone());
    Ok(Json(
        json!({"jobs":jobs,"agenda":agenda,"health":health,"running":worker.is_some(),"error":error,"lessons":lessons,"experience":experience}),
    ))
}
pub(super) async fn history(
    State(ws): State<Shared>,
    Path((id, key)): Path<(String, String)>,
) -> Data {
    ws.person(&id).await?;
    let g = goal::load(&ws.pool, &id, &key).await?;
    Ok(Json(json!(g.events(&ws.pool).await?)))
}

#[derive(Deserialize)]
pub(super) struct Command {
    origin: Option<(String, i64)>,
    action: String,
    goal: Option<String>,
    revision: Option<i64>,
    source: Option<String>,
    spec: Option<goal::Spec>,
    interval: Option<i64>,
    runs: Option<u32>,
    parent: Option<String>,
    deadline: Option<i64>,
}

pub(super) async fn dispatch(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(c): Json<Command>,
) -> Data {
    ws.person(&id).await?;
    let pool = &ws.pool;
    let bad = || invalid("请检查目标及操作参数。");
    if c.action == "stop" {
        ws.workers.lock().unwrap().remove(&id);
        return Ok(Json(json!({"running":false})));
    }
    app::person::ensure_active(pool, &id).await?;
    if c.action == "start" {
        start(&ws, id);
        return Ok(Json(json!({"running":true})));
    }
    if c.action == "tick" {
        return Ok(Json(poll(&ws, &id).await?));
    }
    let _shared = app::runtime_lock::shared(&ws.root)?;
    let _lease = app::runtime_lock::reserve(&ws.root, &id)?;
    if c.action == "create" {
        let spec = c.spec.ok_or_else(bad)?;
        let source = c
            .source
            .filter(|s| !s.trim().is_empty() && s.len() <= 65536)
            .ok_or_else(bad)?;
        let dir = ws.root.join("people").join(&id).join("work-inputs");
        std::fs::create_dir_all(&dir).map_err(|_| invalid("无法建立输入目录"))?;
        let mut file = tempfile::Builder::new()
            .suffix(".txt")
            .tempfile_in(dir)
            .map_err(|_| bad())?;
        std::io::Write::write_all(&mut file, source.as_bytes()).map_err(|_| bad())?;
        let g =
            app::work_thread::manual(c.origin, goal::create(pool, &id, spec, file.path())).await?;
        file.keep().map_err(|_| bad())?;
        return Ok(Json(json!(g)));
    }
    let mut g = goal::load(pool, &id, &c.goal.ok_or_else(bad)?).await?;
    if Some(g.revision) != c.revision {
        return Err(Error(
            StatusCode::CONFLICT,
            "目标已变化，请刷新后重新确认。".into(),
        ));
    }
    match c.action.as_str() {
        "preview" => {
            let plan = g.preview(pool).await.map_err(|e| match e {
                AipError::ConfigMissing(msg) => Error(StatusCode::BAD_REQUEST, msg),
                e => e.into(),
            })?;
            return Ok(Json(
                json!({"route":&plan[g.cursor..],"available":g.spec.max_actions.saturating_sub(g.actions)}),
            ));
        }
        "run" => g.run(pool, &ws.root).await?,
        "pause" | "resume" | "cancel" => g.control(pool, &c.action).await?,
        "schedule" => {
            g.schedule(pool, c.interval.ok_or_else(bad)?, c.runs.ok_or_else(bad)?)
                .await?
        }
        "after" => g.after(pool, &c.parent.ok_or_else(bad)?).await?,
        "deadline" => g.deadline(pool, c.deadline.ok_or_else(bad)?).await?,
        "useful" | "unhelpful" => g.feedback(pool, c.action == "useful").await?,
        _ => return Err(bad()),
    }
    Ok(Json(json!(g)))
}

pub(super) async fn code(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Value>,
) -> Data {
    ws.person(&id).await?;
    let action = input["action"].as_str().unwrap_or("");
    let _exclusive = (action == "install_text").then(|| ws.lock()).transpose()?;
    let _shared = (action != "install_text")
        .then(|| app::runtime_lock::shared(&ws.root))
        .transpose()?;
    let _lease = app::runtime_lock::reserve(&ws.root, &id)?;
    app::capability::ensure_person_loaded(&ws.pool, &id, "aip.code").await?;
    if matches!(
        action,
        "snapshot" | "test" | "install_text" | "approve_source" | "withdraw_source"
    ) {
        let project = input["project"]
            .as_str()
            .filter(|s| safe_id(s))
            .ok_or_else(|| invalid("项目名无效"))?;
        #[cfg(unix)]
        if action == "install_text" {
            let description = text(input["description"].as_str().unwrap_or(""), 240)?;
            let digest = input["confirm"]
                .as_str()
                .ok_or_else(|| invalid("请确认源码版本"))?;
            return Ok(Json(
                app::code::install_text(&ws.pool, &ws.root, &id, project, digest, description)
                    .await
                    .map_err(|e| match e {
                        AipError::Conflict(_) => Error(
                            StatusCode::CONFLICT,
                            "请检查源码确认状态，升级前需先卸载旧版。".into(),
                        ),
                        AipError::Usage(msg) => Error(StatusCode::BAD_REQUEST, msg),
                        e => e.into(),
                    })?,
            ));
        }
        if matches!(action, "approve_source" | "withdraw_source") {
            let digest = input["confirm"]
                .as_str()
                .ok_or_else(|| invalid("请核对快照"))?;
            return Ok(Json(
                app::code::mark_reusable(
                    &ws.root,
                    &id,
                    project,
                    digest,
                    action == "approve_source",
                )
                .await
                .map_err(|e| match e {
                    AipError::Conflict(_) => {
                        Error(StatusCode::CONFLICT, "请重新检查快照并通过测试。".into())
                    }
                    e => e.into(),
                })?,
            ));
        }
        if action == "install_text" {
            return Err(invalid("当前平台不支持安装文本原型"));
        }
        let confirm = if action == "test" {
            Some(
                input["confirm"]
                    .as_str()
                    .ok_or_else(|| invalid("需确认项目快照"))?,
            )
        } else {
            None
        };
        return Ok(Json(
            app::code::project(&ws.root, &id, project, confirm)
                .await
                .map_err(|e| match e {
                    AipError::Conflict(_) => {
                        Error(StatusCode::CONFLICT, "快照已变化，请重新检查。".into())
                    }
                    e => e.into(),
                })?,
        ));
    }
    if !matches!(
        action,
        "list" | "read" | "search" | "diff" | "write" | "check"
    ) {
        return Err(invalid("不支持此编程操作"));
    }
    let ctx = tools::ToolCtx {
        pool: &ws.pool,
        ws_root: &ws.root,
        person_id: &id,
    };
    Ok(Json(
        tools::execute(&format!("code.{action}"), &input, &ctx)
            .await?
            .result,
    ))
}

#[derive(Deserialize)]
pub(super) struct Compare {
    document: String,
    revision: i64,
    file: String,
    old: String,
    new: String,
}

pub(super) async fn compare(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(c): Json<Compare>,
) -> Data {
    ws.person(&id).await?;
    app::capability::ensure_person_loaded(&ws.pool, &id, "aip.document").await?;
    let doc = app::document::doc_list(&ws.pool, &id)
        .await?
        .into_iter()
        .find(|d| {
            d.document_id == c.document && d.current_revision == c.revision && d.status == "active"
        })
        .ok_or_else(|| invalid("文档不可用或版本已变，请重新选择。"))?;
    let text =
        app::document::revision_text(&ws.pool, &ws.root, &id, &doc.document_id, c.revision).await?;
    let mut report = app::citations::compare(&text, &c.file, &c.old, &c.new)?;
    report["document"] = json!(doc.rel_path);
    report["revision"] = json!(c.revision);
    report["document_id"] = json!(doc.document_id);
    Ok(Json(report))
}

pub(super) async fn verify_sources(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Value>,
) -> Data {
    ws.person(&id).await?;
    app::capability::ensure_person_loaded(&ws.pool, &id, "aip.document").await?;
    let ctx = tools::ToolCtx {
        pool: &ws.pool,
        ws_root: &ws.root,
        person_id: &id,
    };
    Ok(Json(
        tools::execute("document.verify_sources", &input, &ctx)
            .await?
            .result,
    ))
}
