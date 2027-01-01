use super::*;
use aip::{
    adapters::model::{for_profile, mock::MockAdapter},
    config::ModelProfile,
    ports::chat_model::{ChatModel, FinishReason, ModelCapabilities, ModelError, ModelRequest},
    services::conversation::{self, Conversation},
};
use axum::response::sse::{Event, KeepAlive, Sse};
use std::convert::Infallible;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

// Limit the provider, not chat_turn: AIP still needs to finish its run and audit writes.
struct TimedModel(Arc<dyn ChatModel>);

#[async_trait::async_trait]
impl ChatModel for TimedModel {
    async fn complete(
        &self,
        req: &ModelRequest,
        sink: &mut (dyn FnMut(String) + Send),
    ) -> std::result::Result<FinishReason, ModelError> {
        tokio::time::timeout(
            std::time::Duration::from_secs(180),
            self.0.complete(req, sink),
        )
        .await
        .unwrap_or(Err(ModelError::Timeout))
    }

    fn capabilities(&self) -> ModelCapabilities {
        self.0.capabilities()
    }
}

#[derive(Deserialize)]
pub(super) struct Profile {
    #[serde(default)]
    id: String,
    #[serde(default)]
    provider: String,
    model: String,
    endpoint: String,
    key: Option<String>,
}

pub(super) async fn model(State(ws): State<Shared>, Json(mut input): Json<Profile>) -> Data {
    let _guard = ws.lock()?;
    if input.provider.is_empty() {
        input.provider = if input.endpoint.trim_end_matches('/').ends_with(":11434")
            && input.key.as_deref().unwrap_or("").is_empty()
        {
            "ollama"
        } else {
            "openai-compatible"
        }
        .into();
    }
    if input.id.is_empty() {
        let existing = app::providers::list(&ws.pool, &ws.root).await?;
        let slug: String = input
            .model
            .chars()
            .take(64)
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        let base = format!("model-{slug}");
        input.id = base.clone();
        let mut n = 2;
        while existing.iter().any(|p| p["id"] == input.id) {
            input.id = format!("{base}-{n}");
            n += 1;
        }
    }
    if !safe_id(&input.id)
        || input.id == "mock"
        || !matches!(input.provider.as_str(), "ollama" | "openai-compatible")
    {
        return Err(invalid(
            "请检查供应商与配置名（字母、数字、下划线或短横线）。",
        ));
    }
    if app::model::list(&ws.pool)
        .await?
        .iter()
        .any(|p| p.id == input.id)
    {
        return Err(Error(
            StatusCode::CONFLICT,
            "配置名已存在，请换一个名称。".into(),
        ));
    }
    let endpoint = text(&input.endpoint, 2048)?.trim_end_matches('/');
    let uri = endpoint
        .parse::<Uri>()
        .map_err(|_| invalid("请输入有效的模型服务地址。"))?;
    if !matches!(uri.scheme_str(), Some("http" | "https"))
        || uri.host().is_none()
        || uri.query().is_some()
        || endpoint.contains('@')
    {
        return Err(invalid("只接受不含凭据和查询参数的 HTTP(S) 地址。"));
    }
    let key = input.key.filter(|s| !s.is_empty());
    if let Some(k) = &key {
        text(k, 4096)?;
        if k.starts_with("keychain:") || input.provider != "openai-compatible" {
            return Err(invalid("仅 OpenAI 兼容服务可填写普通 API Key。"));
        }
        if uri.scheme_str() != Some("https")
            && !matches!(uri.host(), Some("localhost" | "127.0.0.1" | "[::1]"))
        {
            return Err(invalid("远程服务使用密钥时必须启用 HTTPS。"));
        }
    }
    app::model::upsert(
        &ws.pool,
        &ModelProfile {
            id: input.id.clone(),
            provider: input.provider,
            model: text(&input.model, 256)?.into(),
            endpoint: Some(endpoint.into()),
            capabilities: vec!["chat".into(), "streaming".into()],
            api_key: key,
            extra_json: None,
        },
    )
    .await?;
    Ok(Json(json!({"ok":true,"id":input.id})))
}

async fn owned(ws: &Workspace, id: &str, cid: &str) -> Result<Conversation> {
    conversation::get(&ws.pool, cid)
        .await?
        .filter(|c| c.person_id == id && c.status == "active")
        .ok_or_else(missing)
}

pub(super) async fn timeline(
    State(ws): State<Shared>,
    Path((id, cid)): Path<(String, String)>,
) -> Data {
    owned(&ws, &id, &cid).await?;
    Ok(Json(app::work_thread::timeline(&ws.pool, &id, &cid).await?))
}

pub(super) async fn messages(
    State(ws): State<Shared>,
    Path((id, cid)): Path<(String, String)>,
) -> Data {
    owned(&ws, &id, &cid).await?;
    // Only expose successful tool names, never their arguments or raw output.
    let calls: Vec<(i64,String)> = sqlx::query_as(
        "SELECT DISTINCT m.seq, t.tool_id FROM messages m JOIN tool_calls t ON t.run_id=m.run_id
         WHERE m.conversation_id=? AND m.role='assistant' AND t.status='ok' ORDER BY m.seq,t.tool_id"
    ).bind(&cid).fetch_all(&ws.pool).await.map_err(AipError::Db)?;
    let mut tools = std::collections::HashMap::<i64, Vec<String>>::new();
    for (seq, name) in calls {
        tools.entry(seq).or_default().push(name);
    }
    let rows: Vec<_> = app::conversation::messages(&ws.pool, &cid)
        .await?
        .into_iter()
        .filter(|m| matches!(m.role.as_str(), "user" | "assistant"))
        .map(|m| {
            let mut row =
                json!({"seq":m.seq,"role":m.role,"content":m.content_text.unwrap_or_default()});
            if let Some(names) = tools.remove(&m.seq) {
                row["tools"] = json!(names)
            }
            row
        })
        .collect();
    Ok(Json(json!(rows)))
}

#[derive(Deserialize)]
pub(super) struct Input {
    conversation: Option<String>,
    model: String,
    message: String,
    check: Option<app::chat::ReviewCheck>,
    gap_seq: Option<i64>,
    video: Option<app::production::DocumentVideo>,
}

fn event(value: Value) -> std::result::Result<Event, Infallible> {
    Ok(Event::default().data(value.to_string()))
}

pub(super) async fn turn(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Input>,
) -> Result<Response> {
    if input.video.is_some()
        && (input.gap_seq.is_some()
            || input.check.is_some()
            || input.message.trim_start().starts_with("/work "))
    {
        return Err(invalid("请单独发送制作请求"));
    }
    if input.gap_seq.is_some()
        && (input.conversation.is_none()
            || input.check.is_some()
            || input.message.trim_start().starts_with("/work "))
    {
        return Err(invalid("请从原会话的缺口说明单独确认原型开发"));
    }
    if input.check.is_some()
        && (input.conversation.is_none() || input.message.trim_start().starts_with("/work "))
    {
        return Err(invalid("请在发起对话中自检"));
    }
    let shared = app::runtime_lock::shared(&ws.root)?;
    // Goal commands acquire their own person lease inside cognition.
    let lease = if input.message.trim().starts_with("/work ") {
        None
    } else {
        Some(app::runtime_lock::reserve(&ws.root, &id)?)
    };
    let guard = (shared, lease);
    ws.person(&id).await?;
    let message = text(&input.message, 16000)?.to_owned();
    let existing = match input.conversation {
        Some(cid) => {
            let c = owned(&ws, &id, &cid).await?;
            if !c.model_profile.is_empty() && input.model != c.model_profile {
                return Err(invalid("切换模型请新建对话。"));
            }
            Some(c)
        }
        None => None,
    };
    let (adapter, model): (Arc<dyn ChatModel>, String) = if input.model == "mock" {
        (Arc::new(MockAdapter::new()), "mock".into())
    } else {
        let profile = app::model::get(&ws.pool, &input.model).await?;
        (Arc::new(TimedModel(for_profile(&profile)?)), profile.model)
    };
    let c = match existing {
        Some(mut c) => {
            if c.model_profile.is_empty() {
                app::work_thread::bind_first_model(&ws.pool, &id, &c.conversation_id, &input.model)
                    .await?;
                c.model_profile = input.model.clone();
            }
            c
        }
        None => {
            conversation::create(&ws.pool, &id, &input.model, &app::chat::m0_policy_hash()).await?
        }
    };
    let (tx, rx) = mpsc::channel(128);
    // The turn owns the lock even if the browser leaves. Only previews may be
    // dropped for a slow reader; the final event carries AIP's persisted reply.
    tokio::spawn(async move {
        let _ = tx
            .send(event(json!({"conversation":c.conversation_id})))
            .await;
        let mut preview = |delta| {
            if input.gap_seq.is_none() {
                let _ = tx.try_send(event(json!({"delta":delta})));
            }
        };
        let result = app::chat::turn_with_video(
            &ws.root,
            &ws.pool,
            &adapter,
            &model,
            &c,
            &message,
            &mut preview,
            input.check.as_ref(),
            input.gap_seq,
            input.video.as_ref(),
        )
        .await;
        drop(guard);
        let end = match result {
            Ok(out) => json!({"reply":out.reply}),
            Err(_) => json!({"error":"生成失败，请检查模型并核对会话记录，不要重复发送。"}),
        };
        let _ = tx.send(event(end)).await;
    });
    Ok(Sse::new(ReceiverStream::new(rx))
        .keep_alive(KeepAlive::default())
        .into_response())
}
