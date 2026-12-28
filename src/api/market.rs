//! 能力市场：目录与安装状态合并、协议与制作指南、脚手架 ZIP、本地目录安装、试运行。
//! 页面只展示与收集参数；安装、授权、调用的规则全部来自 aip 用例。
use super::*;
use serde::Deserialize;
use std::io::Write;

fn bad(msg: impl Into<String>) -> Error {
    Error(StatusCode::BAD_REQUEST, msg.into())
}
fn io_error(e: std::io::Error) -> Error {
    Error(
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("文件读写失败：{e}"),
    )
}
fn db(e: sqlx::Error) -> Error {
    AipError::from(e).into()
}
fn cap_error(e: AipError) -> Error {
    match e {
        AipError::ConfigMissing(s) => Error(StatusCode::NOT_FOUND, s),
        AipError::Conflict(s) => Error(StatusCode::CONFLICT, s),
        AipError::PolicyDenied(s) | AipError::Usage(s) => Error(StatusCode::BAD_REQUEST, s),
        other => other.into(),
    }
}

pub(super) async fn market(State(ws): State<Shared>) -> Data {
    Ok(Json(json!(app::capability::market(&ws.pool).await?)))
}

pub(super) async fn guide() -> Data {
    Ok(Json(json!({
        "protocol": app::capability_kit::PROTOCOL_GUIDE,
        "steps": app::capability_kit::MAKE_STEPS,
    })))
}

/// 按表单生成脚手架并打成 ZIP（capability.toml 在压缩包根）。
pub(super) async fn scaffold(
    State(ws): State<Shared>,
    Json(spec): Json<app::capability_kit::ScaffoldSpec>,
) -> Result<Response> {
    let _guard = ws.lock()?;
    let kit = app::capability_kit::scaffold(&spec).map_err(cap_error)?;
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (path, body) in &kit.files {
            zip.start_file(format!("{}/{}", kit.id, path), options)
                .map_err(|_| bad("打包失败。"))?;
            zip.write_all(body.as_bytes())
                .map_err(|_| bad("打包失败。"))?;
        }
        zip.finish().map_err(|_| bad("打包失败。"))?;
    }
    let body = buffer.into_inner();
    Ok((
        [
            (
                header::CONTENT_TYPE,
                header::HeaderValue::from_static("application/zip"),
            ),
            (
                header::CONTENT_DISPOSITION,
                header::HeaderValue::from_str(&format!("attachment; filename=\"{}.zip\"", kit.id))
                    .unwrap_or_else(|_| header::HeaderValue::from_static("attachment")),
            ),
        ],
        body,
    )
        .into_response())
}

/// 从本机目录安装（与 CLI `aip capability install <目录>` 相同）。只接受目录，不复制文件。
#[derive(Deserialize)]
pub(super) struct InstallDir {
    path: String,
}
pub(super) async fn install_dir(State(ws): State<Shared>, Json(input): Json<InstallDir>) -> Data {
    let _guard = ws.lock()?;
    let path = PathBuf::from(input.path.trim());
    let installed = app::capability::load(&path).map_err(cap_error)?;
    let id = installed.manifest.id.clone();
    if !safe_id(&id) {
        return Err(bad("能力 ID 无效。"));
    }
    let existing: Option<(String,)> =
        sqlx::query_as("SELECT capability_id FROM capability_installations WHERE capability_id=?")
            .bind(&id)
            .fetch_optional(&ws.pool)
            .await
            .map_err(db)?;
    if existing.is_some() {
        return Err(Error(
            StatusCode::CONFLICT,
            format!("{id} 已安装，请先卸载。"),
        ));
    }
    app::capability::install(&ws.pool, &installed)
        .await
        .map_err(cap_error)?;
    Ok(Json(json!(app::capability::report(&ws.pool).await?)))
}

/// 试运行：在 staging/trials/<id> 下按协议调用一次，返回响应与产物下载路径。
#[derive(Deserialize)]
pub(super) struct Try {
    capability: String,
    /// 完整请求 JSON；服务端只补 protocol / capability / request_id / output_dir 的缺省值。
    request: Value,
    /// 对登记为 publish 的操作，必须显式确认。
    #[serde(default)]
    confirm: bool,
    timeout: Option<u64>,
}
pub(super) async fn try_run(State(ws): State<Shared>, Json(input): Json<Try>) -> Data {
    let _guard = ws.lock()?;
    let cap_id = input.capability.trim().to_string();
    if !safe_id(&cap_id) {
        return Err(bad("能力 ID 无效。"));
    }
    let installed: Option<(String,)> =
        sqlx::query_as("SELECT root_path FROM capability_installations WHERE capability_id=?")
            .bind(&cap_id)
            .fetch_optional(&ws.pool)
            .await
            .map_err(db)?;
    let root = installed
        .ok_or_else(|| Error(StatusCode::NOT_FOUND, format!("{cap_id} 尚未安装。")))?
        .0;
    let capability = app::capability::load(std::path::Path::new(&root)).map_err(cap_error)?;
    app::capability::ensure_authorized(&ws.pool, &capability)
        .await
        .map_err(cap_error)?;
    let mut request = input.request;
    let object = request
        .as_object_mut()
        .ok_or_else(|| bad("request 必须是 JSON 对象。"))?;
    let operation = object
        .get("operation")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("request 缺少 operation。"))?
        .to_string();
    if !capability.manifest.operations.contains(&operation) {
        return Err(bad(format!(
            "{} 未声明操作 {operation}。可用：{}",
            cap_id,
            capability.manifest.operations.join("、")
        )));
    }
    let trial = aip::ids::new_id();
    object.insert("protocol".into(), json!(1));
    object.insert("capability".into(), json!(cap_id));
    object.insert("request_id".into(), json!(format!("trial-{trial}")));
    object.insert("output_dir".into(), json!("out"));
    // inputs 的 path 必须在任务目录内：试运行只允许引用 trial 目录下用户先上传的文件，当前不提供上传，故禁止外部路径。
    if let Some(inputs) = object.get("inputs") {
        let items = inputs
            .as_array()
            .ok_or_else(|| bad("inputs 必须是数组。"))?;
        for item in items {
            let path = item.get("path").and_then(Value::as_str).unwrap_or_default();
            if !path.starts_with("in/") || path.contains("..") {
                return Err(bad(
                    "试运行的 inputs 只能引用 in/ 下的示例文件（请先用「准备示例输入」）。",
                ));
            }
        }
    }
    let mut account_env: Option<(String, String)> = None;
    // 操作约束来自能力清单声明，界面不内置登记。
    if let Some(spec) = app::operations::spec(&ws.pool, &cap_id, &operation)
        .await
        .map_err(cap_error)?
    {
        let options = object.get("options").cloned().unwrap_or_default();
        if let Some(message) = app::operations::confirmation_error(&spec, &options) {
            return Err(bad(message));
        }
        if spec.external == "publish" && !input.confirm {
            return Err(bad("这个操作会在外部平台产生结果，请勾选确认后再试运行。"));
        }
        if spec.account {
            let account = options["account"].as_str().unwrap_or_default();
            let platform = options["platform"].as_str().unwrap_or_default();
            let credentials = app::accounts::credentials(&ws.root, platform, account)?;
            account_env = Some(app::accounts::env_for(platform, account, &credentials));
        }
    }
    let task_dir = ws.root.join("staging").join("trials").join(&trial);
    std::fs::create_dir_all(task_dir.join("in")).map_err(io_error)?;
    // 示例输入：供没有真实文件的试运行使用；请求里用 sha256 "$sample" 引用它。
    let sample_body =
        "# 示例输入\n\n这是 AIF 为试运行准备的一段正文，可以用来验证能力能否读取输入并产出文件。\n";
    std::fs::write(task_dir.join("in").join("sample.md"), sample_body).map_err(io_error)?;
    let sample_sha = aip::ids::sha256_hex(sample_body.as_bytes());
    if let Some(inputs) = object.get_mut("inputs").and_then(Value::as_array_mut) {
        for item in inputs.iter_mut() {
            let uses_sample = item.get("sha256").and_then(Value::as_str) == Some("$sample");
            if uses_sample {
                if let Some(o) = item.as_object_mut() {
                    o.insert("sha256".into(), json!(sample_sha));
                }
            }
        }
    }
    let response = app::capability::invoke(
        &capability,
        &operation,
        &task_dir,
        request,
        input.timeout.unwrap_or(120).clamp(1, 600),
        account_env.as_ref().map(|(n, v)| (n.as_str(), v.as_str())),
    )
    .await;
    Ok(Json(json!({
        "trial": trial,
        "sample_input": {"path": "in/sample.md", "sha256": format!("$sample")},
        "task_dir": task_dir.display().to_string(),
        "response": match &response { Ok(r) => json!(r), Err(_) => Value::Null },
        "error": match &response { Ok(_) => Value::Null, Err(e) => json!({"code": e.code(), "message": e.to_string()}) },
    })))
}

/// 试运行产物下载：只允许 trial 目录 out/ 内的文件。
pub(super) async fn trial_file(
    State(ws): State<Shared>,
    Path((trial, name)): Path<(String, String)>,
) -> Result<Response> {
    if !safe_id(&trial)
        || name.is_empty()
        || name.len() > 200
        || name.contains(['/', '\\'])
        || name == ".."
    {
        return Err(missing());
    }
    let root = ws
        .root
        .join("staging")
        .join("trials")
        .join(&trial)
        .join("out");
    let Ok(file) = root.join(&name).canonicalize() else {
        return Err(missing());
    };
    let Ok(real_root) = root.canonicalize() else {
        return Err(missing());
    };
    if !file.starts_with(real_root) || !file.is_file() {
        return Err(missing());
    }
    let body = std::fs::read(file).map_err(io_error)?;
    let mime = mime_guess(&name);
    Ok((
        [
            (
                header::CONTENT_TYPE,
                header::HeaderValue::from_str(mime).unwrap_or_else(|_| {
                    header::HeaderValue::from_static("application/octet-stream")
                }),
            ),
            (
                header::CONTENT_DISPOSITION,
                header::HeaderValue::from_str(&format!("attachment; filename=\"{name}"))
                    .unwrap_or_else(|_| header::HeaderValue::from_static("attachment")),
            ),
        ],
        body,
    )
        .into_response())
}

fn mime_guess(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "json" => "application/json",
        "md" | "txt" => "text/plain; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "mp3" | "wav" => "application/octet-stream",
        _ => "application/octet-stream",
    }
}
