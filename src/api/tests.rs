use super::*;
use axum::body::{to_bytes, Body};
use tower::ServiceExt;

const HOST: &str = "127.0.0.1:17701";
async fn setup() -> (tempfile::TempDir, Router) {
    let root = tempfile::tempdir().unwrap();
    let app = router(root.path().into(), HOST.into()).await.unwrap();
    (root, app)
}
async fn call(app: &Router, path: &str, body: Option<Vec<u8>>, status: StatusCode) -> Vec<u8> {
    let req = Request::builder()
        .uri(path)
        .method(if body.is_some() { "POST" } else { "GET" })
        .header("origin", format!("http://{HOST}"))
        .header("host", HOST)
        .header("x-aif", "1")
        .header("content-type", "application/json")
        .body(Body::from(body.unwrap_or_default()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let code = res.status();
    let bytes = to_bytes(res.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap()
        .to_vec();
    assert_eq!(code, status, "{path}: {}", String::from_utf8_lossy(&bytes));
    bytes
}
async fn json_call(app: &Router, path: &str, body: Value) -> Value {
    let bytes = call(
        app,
        path,
        (!body.is_null()).then(|| body.to_string().into_bytes()),
        StatusCode::OK,
    )
    .await;
    serde_json::from_slice(&bytes).unwrap()
}
async fn person(app: &Router) -> String {
    let p = json_call(app, "/api/people", json!({"name":"小满"})).await;
    format!("/api/people/{}", p["person_id"].as_str().unwrap())
}

#[tokio::test]
async fn embedded_home_and_local_access_only() {
    let (_root, app) = setup().await;
    let html = String::from_utf8(call(&app, "/", None, StatusCode::OK).await).unwrap();
    let script = html
        .split("src=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert!(call(&app, script, None, StatusCode::OK).await.len() > 1000);
    for (host, origin, marker) in [
        ("other.invalid", "http://127.0.0.1:17701", "1"),
        (HOST, "http://other.invalid", "1"),
        (HOST, "http://127.0.0.1:17701", ""),
    ] {
        let req = Request::builder()
            .uri("/api/home")
            .header("origin", origin)
            .header("host", host)
            .header("x-aif", marker)
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
    }
}

#[tokio::test]
async fn stream_resume_same_name_isolation_and_restart() {
    let (root, app) = setup().await;
    let a = person(&app).await;
    let b = person(&app).await;
    let data = json!({"model":"mock","message":"第一行\n第二行"});
    let bytes = call(
        &app,
        &format!("{a}/chat"),
        Some(data.to_string().into_bytes()),
        StatusCode::OK,
    )
    .await;
    let events: Vec<Value> = std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .filter_map(|s| s.strip_prefix("data:"))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    let cid = events[0]["conversation"].as_str().unwrap();
    assert!(events.iter().any(|e| e.get("delta").is_some()));
    assert_eq!(
        events.last().unwrap()["reply"],
        "[mock] echo: 第一行\n第二行"
    );
    call(
        &app,
        &format!("{b}/messages/{cid}"),
        None,
        StatusCode::NOT_FOUND,
    )
    .await;
    let next = json!({"conversation":cid,"model":"mock","message":"继续"})
        .to_string()
        .into_bytes();
    call(
        &app,
        &format!("{b}/chat"),
        Some(next.clone()),
        StatusCode::NOT_FOUND,
    )
    .await;
    call(&app, &format!("{a}/chat"), Some(next), StatusCode::OK).await;
    drop(app);
    let reopened = router(root.path().into(), HOST.into()).await.unwrap();
    let rows = json_call(&reopened, &format!("{a}/messages/{cid}"), Value::Null).await;
    assert_eq!(rows.as_array().unwrap().len(), 4);
    assert_eq!(rows[3]["content"], "[mock] echo: 继续");
}

#[tokio::test]
async fn write_conflict_revision_export_and_import_as_copy() {
    let (root, app) = setup().await;
    let a = person(&app).await;
    let url = format!("{a}/persona");
    let draft = json!({"content":"简短回答","base":null});
    let lock = workspace::acquire_writer_lock(root.path()).unwrap();
    call(
        &app,
        &url,
        Some(draft.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    drop(lock);
    json_call(&app, &url, draft.clone()).await;
    call(
        &app,
        &url,
        Some(draft.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    json_call(&app, &format!("{a}/commits"), json!({"message":"初版"})).await;
    let package = call(&app, &format!("{a}/export"), Some(vec![]), StatusCode::OK).await;
    let result = call(&app, "/api/import", Some(package), StatusCode::OK).await;
    let imported: Value = serde_json::from_slice(&result).unwrap();
    let copy = format!("/api/people/{}", imported["person_id"].as_str().unwrap());
    assert_ne!(a, copy);
    assert_eq!(
        json_call(&app, &copy, Value::Null).await["persona"],
        "简短回答"
    );
    call(
        &app,
        "/api/import",
        Some(b"not a package".to_vec()),
        StatusCode::BAD_REQUEST,
    )
    .await;
}

#[tokio::test]
async fn model_settings_are_create_only_and_private() {
    let (_root, app) = setup().await;
    let profile = json!({"id":"demo","model":"example","provider":"openai-compatible","endpoint":"https://example.invalid/v1","key":"fixture-private-value"});
    json_call(&app, "/api/models", profile.clone()).await;
    call(
        &app,
        "/api/models",
        Some(profile.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    let home = json_call(&app, "/api/home", Value::Null).await;
    assert_eq!(
        home["models"],
        json!([{"id":"demo","model":"example","provider":"openai-compatible"}])
    );
}

fn multipart(fields: &[(&str, &str, &[u8])]) -> Vec<u8> {
    let boundary = "aif-test-boundary";
    let mut body = vec![];
    for (name, kind, bytes) in fields {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"").as_bytes(),
        );
        if *kind != "json" {
            body.extend_from_slice(format!("; filename=\"{name}.bin\"").as_bytes());
        }
        body.extend_from_slice(format!("\r\nContent-Type: {kind}\r\n\r\n").as_bytes());
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}
fn fake(role: &str) -> Vec<u8> {
    match role {
        "voice" => b"RIFF$\0\0\0WAVEfmt ".to_vec(),
        "brand" => "AIP 学堂".as_bytes().to_vec(),
        "portrait" | "logo" => b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec(),
        _ => b"\0\0\0\x18ftypmp42\0\0\0\0".to_vec(),
    }
}
#[tokio::test]
async fn studio_import_confirm_save_and_preview() {
    let (_root, app) = setup().await;
    let base = person(&app).await;
    let before = json_call(&app, &base, Value::Null).await;
    assert_eq!(before["studio"]["confirmed"], 0);
    assert_eq!(before["studio"]["total"], 6);
    for role in ["voice", "portrait", "brand", "logo", "intro", "outro"] {
        // 跳步导入被拒绝
        let recipe = json!({"role": role, "provider": "local", "model": "import", "prompt": "测试", "voice_id": "zh"});
        let body = multipart(&[
            ("recipe", "application/json", recipe.to_string().as_bytes()),
            ("file", "application/octet-stream", &fake(role)),
        ]);
        let req = Request::builder()
            .uri(format!("{base}/studio/import"))
            .method("POST")
            .header("host", HOST)
            .header("origin", format!("http://{HOST}"))
            .header("x-aif", "1")
            .header(
                "content-type",
                "multipart/form-data; boundary=aif-test-boundary",
            )
            .body(Body::from(body))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let res = to_bytes(res.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec();
        let state: Value = serde_json::from_slice(&res).unwrap();
        let candidate = state["steps"][role]["candidate"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(state["steps"][role]["valid"], false);
        let preview = call(
            &app,
            &format!("{base}/studio/{role}/preview?candidate={candidate}"),
            None,
            StatusCode::OK,
        )
        .await;
        assert_eq!(preview, fake(role));
        json_call(
            &app,
            &format!("{base}/studio/confirm"),
            json!({"role": role, "candidate": candidate}),
        )
        .await;
    }
    // 候选编号不合法
    call(
        &app,
        &format!("{base}/studio/confirm"),
        Some(br#"{"role":"voice","candidate":"../x"}"#.to_vec()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    let after = json_call(&app, &base, Value::Null).await;
    assert_eq!(after["studio"]["confirmed"], 6);
    let saved = json_call(
        &app,
        &format!("{base}/studio/save"),
        json!({"message": "素材包"}),
    )
    .await;
    assert!(
        saved["saved"]
            .as_str()
            .is_some_and(|s| s.starts_with("sha256:")),
        "{saved}"
    );
    let committed = json_call(&app, &base, Value::Null).await;
    assert!(
        committed["commits"][0]["message"] == "素材包",
        "{committed}"
    );
    let tasks = json_call(&app, &format!("{base}/tasks"), Value::Null).await;
    assert!(tasks.is_array());
    json_call(&app, &format!("{base}/productions"), Value::Null).await;
}

#[tokio::test]
async fn capability_management_reports_issues_and_toggles() {
    let (root, app) = setup().await;
    let list = "/api/capabilities";
    assert_eq!(json_call(&app, list, Value::Null).await, json!([]));
    let pool = app::open_workspace(root.path()).await.unwrap();
    let ext = root.path().join("extensions");
    std::fs::create_dir_all(ext.join("lesson/bin")).unwrap();
    std::fs::write(ext.join("lesson/bin/fixture"), "echo").unwrap();
    std::fs::write(
        ext.join("lesson/capability.toml"),
        "id=\"lesson\"\nversion=\"0.1.0\"\nprotocol=1\nentry=\"bin/fixture\"\noperations=[\"document.propose\"]\npermissions=[\"input.read\",\"output.write\"]\n",
    )
    .unwrap();
    let cap = app::capability::load(&ext.join("lesson")).unwrap();
    app::capability::install(&pool, &cap).await.unwrap();
    let rows = json_call(&app, list, Value::Null).await;
    assert_eq!(rows[0]["id"], "lesson");
    assert_eq!(rows[0]["issues"], json!([]), "{rows}");
    assert_eq!(rows[0]["enabled"], false);
    assert_eq!(rows[0]["operations"], json!(["document.propose"]));
    // 未声明的权限不能授予
    call(
        &app,
        "/api/capabilities/lesson/grant",
        Some(br#"{"permission":"account.delete"}"#.to_vec()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    let rows = json_call(
        &app,
        "/api/capabilities/lesson/grant",
        json!({"permission":"input.read"}),
    )
    .await;
    assert_eq!(rows[0]["granted"], json!(["input.read"]));
    let rows = json_call(
        &app,
        "/api/capabilities/lesson/enabled",
        json!({"enabled":true}),
    )
    .await;
    assert_eq!(rows[0]["enabled"], true);
    let rows = json_call(
        &app,
        "/api/capabilities/lesson/revoke",
        json!({"permission":"input.read"}),
    )
    .await;
    assert_eq!(rows[0]["granted"], json!([]));
    // 目录被移走：报告缺失项而不是整体失败，且仍可卸载
    std::fs::rename(ext.join("lesson"), ext.join("moved")).unwrap();
    let rows = json_call(&app, list, Value::Null).await;
    assert!(!rows[0]["issues"].as_array().unwrap().is_empty(), "{rows}");
    let rows = json_call(&app, "/api/capabilities/lesson/uninstall", json!({})).await;
    assert_eq!(rows, json!([]));
    call(
        &app,
        "/api/capabilities/lesson/uninstall",
        Some(b"{}".to_vec()),
        StatusCode::NOT_FOUND,
    )
    .await;
    pool.close().await;
}

#[tokio::test]
async fn task_detail_rejects_unknown_and_foreign_tasks() {
    let (_root, app) = setup().await;
    let base = person(&app).await;
    call(
        &app,
        &format!("{base}/tasks/missing"),
        None,
        StatusCode::NOT_FOUND,
    )
    .await;
    call(
        &app,
        &format!("{base}/tasks/bad%20id"),
        None,
        StatusCode::NOT_FOUND,
    )
    .await;
    call(
        &app,
        &format!("{base}/tasks/missing/accept"),
        Some(br#"{"sha256":"abc"}"#.to_vec()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    call(
        &app,
        &format!("{base}/tasks/missing/cancel"),
        Some(b"{}".to_vec()),
        StatusCode::NOT_FOUND,
    )
    .await;
}

#[tokio::test]
async fn task_review_flow_without_script() {
    let (root, app) = setup().await;
    let base = person(&app).await;
    let pool = aip::app::open_workspace(root.path()).await.unwrap();
    let pid = aip::app::person::list(&pool).await.unwrap()[0]
        .person_id
        .clone();
    let steps = vec![
        aip::app::task::StepSpec {
            kind: "draft".into(),
            name: Some("草稿".into()),
            content: Some("# 草稿\n\n内容\n".into()),
        },
        aip::app::task::StepSpec {
            kind: "review".into(),
            name: None,
            content: None,
        },
    ];
    let tid = aip::app::task::create(&pool, &pid, "纪要任务", "起草并交付", &steps)
        .await
        .unwrap();
    assert_eq!(
        aip::app::task::run(&pool, root.path(), &tid).await.unwrap(),
        "ReviewRequired"
    );
    let d = json_call(&app, &format!("{base}/tasks/{tid}"), Value::Null).await;
    assert_eq!(d["task"]["state"], "ReviewRequired");
    assert!(d["review"].is_null());
    assert_eq!(d["actions"], json!(["accept", "cancel"]));
    // 带口播稿摘要会被拒绝
    call(
        &app,
        &format!("{base}/tasks/{tid}/accept"),
        Some(
            br#"{"sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#
                .to_vec(),
        ),
        StatusCode::BAD_REQUEST,
    )
    .await;
    // 退回需要口播稿
    call(
        &app,
        &format!("{base}/tasks/{tid}/return"),
        Some(r#"{"note":"revise"}"#.as_bytes().to_vec()),
        StatusCode::CONFLICT,
    )
    .await;
    let d = json_call(&app, &format!("{base}/tasks/{tid}/accept"), json!({})).await;
    assert_eq!(d["task"]["state"], "Completed");
    assert_eq!(d["actions"], json!([]));
    call(
        &app,
        &format!("{base}/tasks/{tid}/cancel"),
        Some(b"{}".to_vec()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    pool.close().await;
}

#[tokio::test]
async fn operations_registry_and_article_task_validation() {
    let (_root, app) = setup().await;
    let ops = json_call(&app, "/api/operations", Value::Null).await;
    let ops = ops.as_array().unwrap();
    assert_eq!(ops.len(), 4, "{ops:?}");
    let adapt = ops
        .iter()
        .find(|o| o["operation"] == "article.adapt")
        .unwrap();
    assert_eq!(adapt["platforms"], json!(["wechat"]));
    assert_eq!(adapt["installed"], false);
    assert!(ops
        .iter()
        .any(|o| o["operation"] == "publish.submit" && o["external"] == "publish"));
    let base = person(&app).await;
    // 多部分表单：平台不受支持 → 400；没有文档 → 400
    let body = |fields: &[(&str, &str, &[u8])]| {
        let mut body = vec![];
        for (name, kind, bytes) in fields {
            body.extend_from_slice(
                format!("--b\r\nContent-Disposition: form-data; name=\"{name}\"\r\nContent-Type: {kind}\r\n\r\n").as_bytes(),
            );
            body.extend_from_slice(bytes);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(b"--b--\r\n");
        body
    };
    async fn send(app: &Router, base: &str, body: Vec<u8>) -> StatusCode {
        let req = Request::builder()
            .uri(format!("{base}/tasks/article"))
            .method("POST")
            .header("host", HOST)
            .header("origin", format!("http://{HOST}"))
            .header("x-aif", "1")
            .header("content-type", "multipart/form-data; boundary=b")
            .body(Body::from(body))
            .unwrap();
        app.clone().oneshot(req).await.unwrap().status()
    }
    let bad = body(&[
        ("platform", "text/plain", b"toutiao"),
        ("file", "text/markdown", b"# t\n"),
    ]);
    assert_eq!(send(&app, &base, bad).await, StatusCode::BAD_REQUEST);
    let no_doc = body(&[
        ("platform", "text/plain", b"wechat"),
        ("file", "image/png", b"\x89PNG"),
    ]);
    assert_eq!(send(&app, &base, no_doc).await, StatusCode::BAD_REQUEST);
    call(
        &app,
        &format!("{base}/tasks/missing/artifacts/s/0"),
        None,
        StatusCode::NOT_FOUND,
    )
    .await;
}
