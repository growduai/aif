use super::*;

pub(super) async fn branches(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    ws.person(&id).await?;
    let names: Vec<String> =
        sqlx::query_scalar("SELECT name FROM branches WHERE person_id=? ORDER BY name")
            .bind(id)
            .fetch_all(&ws.pool)
            .await
            .map_err(AipError::Db)?;
    Ok(Json(json!(names)))
}
async fn tree(ws: &Workspace, id: &str, commit: &str) -> Result<String> {
    sqlx::query_scalar("SELECT tree_hash FROM commits WHERE person_id=? AND commit_id=?")
        .bind(id)
        .bind(commit)
        .fetch_optional(&ws.pool)
        .await
        .map_err(AipError::Db)?
        .ok_or_else(missing)
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(super) enum Change {
    Diff {
        from: String,
        to: String,
    },
    Create {
        name: String,
        from: String,
    },
    Checkout {
        name: String,
    },
    Restore {
        target: String,
        head: String,
        branch: String,
        confirm: bool,
    },
}
pub(super) async fn change(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Change>,
) -> Data {
    let _lock = ws.lock()?;
    let p = ws.person(&id).await?;
    let pool = &ws.pool;
    match input {
        Change::Diff { from, to } => {
            let a = timeline::tree_entries(pool, &ws.root, &tree(&ws, &id, &from).await?).await?;
            let b = timeline::tree_entries(pool, &ws.root, &tree(&ws, &id, &to).await?).await?;
            Ok(Json(json!(timeline::diff_trees(&a, &b))))
        }
        Change::Create { name, from } => {
            tree(&ws, &id, &from).await?;
            if !safe_id(&name) || name.len() > 64 {
                return Err(invalid("分支名请用英文字母、数字、短横线或下划线。"));
            }
            if timeline::head(pool, &id, &name).await?.is_some() {
                return Err(invalid("分支已存在。"));
            }
            timeline::branch_create(pool, &id, &name, Some(&from)).await?;
            Ok(Json(json!({"branch":name})))
        }
        Change::Checkout { name } => {
            timeline::checkout(pool, &id, &name).await?;
            Ok(Json(json!({"branch":name})))
        }
        Change::Restore {
            target,
            head,
            branch,
            confirm,
        } => {
            if !confirm
                || branch != p.current_branch
                || timeline::head(pool, &id, &branch).await?.as_deref() != Some(&head)
            {
                return Err(invalid("请刷新版本记录后重新确认。"));
            }
            tree(&ws, &id, &target).await?;
            if timeline::build_tree(pool, &ws.root, &id).await?.1 != tree(&ws, &id, &head).await? {
                return Err(invalid("人物有未保存的变化，请先保存版本。"));
            }
            let commit = app::timeline_ops::revert(pool, &ws.root, &id, &branch, &target).await?;
            Ok(Json(json!({"commit":commit})))
        }
    }
}
