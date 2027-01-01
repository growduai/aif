use super::*;
use aip::{app::document, services::memory};

async fn check(ws: &Workspace, id: &str, feature: &str) -> Result<()> {
    ws.person(id).await?;
    app::capability::ensure_person_feature(&ws.pool, id, feature).await?;
    Ok(())
}

pub(super) async fn documents(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    check(&ws, &id, "aip.document").await?;
    Ok(Json(json!(document::doc_list(&ws.pool, &id).await?)))
}
#[derive(Deserialize)]
pub(super) struct Search {
    query: String,
}
pub(super) async fn search(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Search>,
) -> Data {
    check(&ws, &id, "aip.document").await?;
    let query = text(&input.query, 200)?;
    if query.contains('"') {
        return Err(invalid("请去掉英文双引号。"));
    }
    Ok(Json(json!(
        document::search_with_sources(&ws.pool, &id, query, 20, true).await?
    )))
}

#[derive(Deserialize)]
pub(super) struct Upload {
    name: String,
    content: String,
}
pub(super) async fn upload(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Upload>,
) -> Data {
    let _guard = ws.lock()?;
    check(&ws, &id, "aip.document").await?;
    let name = text(&input.name, 120)?;
    if name.contains(['/', '\\', ':']) || !(name.ends_with(".md") || name.ends_with(".txt")) {
        return Err(invalid("请选择 .md 或 .txt 文件。"));
    }
    text(&input.content, 500_000)?;
    let io = |_| invalid("无法保存文件副本，请检查工作区。");
    let parent = ws
        .root
        .join("people")
        .join(&id)
        .join("documents")
        .join("uploads");
    std::fs::create_dir_all(&parent).map_err(io)?;
    let dir = tempfile::tempdir_in(parent).map_err(io)?;
    let path = dir.path().join(name);
    std::fs::write(&path, input.content).map_err(io)?;
    let grant = document::grant_add(
        &ws.pool,
        dir.path(),
        &["read".into()],
        &["md".into(), "txt".into()],
    )
    .await?;
    match document::import(&ws.pool, &ws.root, &id, &path).await {
        Ok(result) => {
            let _ = dir.keep();
            Ok(Json(json!(result)))
        }
        Err(e) => {
            document::grant_revoke(&ws.pool, &grant.grant_id).await?;
            Err(e.into())
        }
    }
}
pub(super) async fn memories(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    check(&ws, &id, "aip.memory").await?;
    let refs = memory::active_review_refs(&ws.pool, &id).await?;
    let mut active = json!(memory::active_for_context(&ws.pool, &id, 100).await?);
    if let Some(rows) = active.as_array_mut() {
        for row in rows {
            if let Some(source) = row["memory_id"].as_str().and_then(|key| refs.get(key)) {
                row["source_refs"] = source.clone();
            }
        }
    }
    Ok(Json(
        json!({"pending":memory::list_pending(&ws.pool,&id).await?,"active":active}),
    ))
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(super) enum Decision {
    FromReview {
        task: String,
        excerpt: Option<String>,
        revision: i64,
    },
    Propose {
        content: String,
        category: String,
    },
    Accept {
        candidate: String,
        #[serde(default)]
        original_conversation: bool,
    },
    Reject {
        candidate: String,
    },
    Expire {
        memory: String,
    },
}
pub(super) async fn decide(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(d): Json<Decision>,
) -> Data {
    let _guard = ws.lock()?;
    check(&ws, &id, "aip.memory").await?;
    match d {
        Decision::FromReview {
            task,
            revision,
            excerpt,
        } => {
            app::work_thread::propose_review_excerpt(
                &ws.pool,
                &id,
                &task,
                revision,
                excerpt.as_deref(),
            )
            .await?;
        }
        Decision::Propose { content, category } => {
            if !matches!(category.as_str(), "fact" | "preference") {
                return Err(invalid("请选择事实或偏好。"));
            }
            memory::propose(
                &ws.pool,
                &id,
                text(&content, 2000)?,
                &category,
                json!([{"source":"aif.manual","person_id":id,"at":aip::ids::now_iso()}]),
            )
            .await?;
        }
        Decision::Accept {
            candidate,
            original_conversation,
        } => {
            if !memory::list_pending(&ws.pool, &id)
                .await?
                .iter()
                .any(|c| c.candidate_id == candidate && c.category != "rule")
            {
                return Err(invalid("候选不可用，规则请通过学习评估流程处理。"));
            }
            memory::accept_scoped(&ws.pool, &id, &candidate, None, original_conversation).await?;
        }
        Decision::Reject { candidate } => {
            memory::reject(&ws.pool, &id, &candidate, "用户退回").await?
        }
        Decision::Expire { memory: m } => memory::expire(&ws.pool, &id, &m).await?,
    }
    Ok(Json(json!({"ok":true})))
}
pub(super) async fn history(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    check(&ws, &id, "aip.learning").await?;
    let activities:Vec<(String,String,String)>=sqlx::query_as("SELECT goal,status,started_at FROM learning_activities WHERE person_id=? ORDER BY started_at DESC LIMIT 50").bind(&id).fetch_all(&ws.pool).await.map_err(AipError::Db)?;
    let skills: Vec<(String, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT name,state,skill_id,goal,suite_id FROM skills WHERE person_id=? ORDER BY name",
    )
    .bind(&id)
    .fetch_all(&ws.pool)
    .await
    .map_err(AipError::Db)?;
    Ok(Json(json!({"activities":activities,"skills":skills})))
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(super) enum Learn {
    Start {
        name: String,
        goal: String,
    },
    Practice {
        skill: String,
    },
    Evaluate {
        skill: String,
        document: String,
        required: String,
    },
    Master {
        skill: String,
        run: String,
        confirm: bool,
    },
}
pub(super) async fn learn(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(action): Json<Learn>,
) -> Data {
    use app::learning;
    let _guard = ws.lock()?;
    check(&ws, &id, "aip.learning").await?;
    let pool = &ws.pool;
    match action {
        Learn::Start { name, goal } => {
            let (_, skill) =
                learning::start(pool, &id, text(&goal, 500)?, Some(text(&name, 80)?)).await?;
            Ok(Json(json!({"skill":skill})))
        }
        Learn::Practice { skill } => {
            learning::practice(pool, &id, &skill).await?;
            Ok(Json(json!({"ok":true})))
        }
        Learn::Evaluate {
            skill,
            document,
            required,
        } => {
            check(&ws, &id, "aip.document").await?;
            let (state, bound): (String, Option<String>) = sqlx::query_as(
                "SELECT state,suite_id FROM skills WHERE person_id=? AND skill_id=?",
            )
            .bind(&id)
            .bind(&skill)
            .fetch_optional(pool)
            .await
            .map_err(AipError::Db)?
            .ok_or_else(missing)?;
            if state != "practicing" {
                return Err(invalid("请先开始练习。"));
            }
            let suite = if let Some(s) = bound {
                if !safe_id(&s) {
                    return Err(invalid("此评测集请在命令行运行。"));
                }
                s
            } else {
                let terms: Vec<_> = text(&required, 500)?
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
                let s = aip::ids::new_id();
                let dir = ws
                    .root
                    .join("people")
                    .join(&id)
                    .join("evaluations")
                    .join(&s);
                let body = json!({"schema_version":1,"suite_id":s,"task_template":"document","cases":[{"case_id":"文档检查","frozen":true,"expected":{"must_contain_sections":terms,"require_citations":false}}]});
                std::fs::create_dir_all(&dir).map_err(AipError::from)?;
                std::fs::write(dir.join("suite.json"), body.to_string()).map_err(AipError::from)?;
                s
            };
            let report = learning::evaluate(
                pool,
                &ws.root,
                &id,
                &skill,
                Some(&suite),
                &document,
                "scripted",
            )
            .await?;
            Ok(Json(json!(report)))
        }
        Learn::Master {
            skill,
            run,
            confirm,
        } => {
            let latest:Option<(String,String)>=sqlx::query_as("SELECT e.eval_run_id,e.verdict FROM evaluation_runs e JOIN skills s ON s.person_id=e.person_id AND s.suite_id=e.suite_id WHERE s.person_id=? AND s.skill_id=? AND s.state='practicing' ORDER BY e.started_at DESC,e.rowid DESC LIMIT 1").bind(&id).bind(&skill).fetch_optional(pool).await.map_err(AipError::Db)?;
            if !confirm || latest != Some((run.clone(), "pass".into())) {
                return Err(invalid("请使用本技能最新通过的评测并人工确认。"));
            }
            learning::master(pool, &id, &skill, &run).await?;
            Ok(Json(json!({"ok":true})))
        }
    }
}

pub(super) async fn lesson_sources(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    check(&ws, &id, "aip.document").await?;
    let assets = app::asset::list(&ws.pool, &id).await?;
    let mut list = Vec::new();
    for doc in document::doc_list(&ws.pool, &id).await? {
        let mut item = json!(doc);
        if let Ok(source) = document::revision_text(
            &ws.pool,
            &ws.root,
            &id,
            &doc.document_id,
            doc.current_revision,
        )
        .await
        {
            let key = format!("lesson.v1/{}", aip::ids::sha256_hex(source.as_bytes()));
            if !assets.iter().any(|a| a.notes.as_deref() == Some(&key)) {
                continue;
            }
            if let Some(title) = source.lines().find_map(|line| line.strip_prefix("# ")) {
                item["title"] = json!(title.chars().take(100).collect::<String>());
            }
            list.push(item);
        }
    }
    Ok(Json(json!(list)))
}

pub(super) async fn sources(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    check(&ws, &id, "aip.document").await?;
    Ok(Json(json!(app::sources::list(&ws.pool, &id).await?)))
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(super) enum SourceAction {
    Bind {
        repo: String,
        path: String,
        #[serde(default)]
        share: bool,
    },
    Sync {
        id: String,
    },
    Revoke {
        id: String,
    },
}
pub(super) async fn change_source(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<SourceAction>,
) -> Data {
    let _guard = ws.lock()?;
    check(&ws, &id, "aip.document").await?;
    match input {
        SourceAction::Bind { repo, path, share } => {
            app::sources::bind(&ws.pool, &id, repo.trim(), path.trim(), share).await?
        }
        SourceAction::Sync { id: key } => app::sources::update(&ws.pool, &id, &key, false).await?,
        SourceAction::Revoke { id: key } => app::sources::update(&ws.pool, &id, &key, true).await?,
    }
    Ok(Json(json!(app::sources::list(&ws.pool, &id).await?)))
}

pub(super) async fn claims(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    check(&ws, &id, "aip.document").await?;
    Ok(Json(json!(app::sources::claims(&ws.pool, &id).await?)))
}
