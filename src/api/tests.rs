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
    let home = json_call(&reopened, "/api/home", Value::Null).await;
    let item = home["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["conversation_id"] == cid)
        .unwrap();
    assert_eq!(item["title"], "第一行 第二行");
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
    for role in [
        "presenter",
        "outro",
        "logo",
        "brand",
        "portrait",
        "intro",
        "voice",
    ] {
        let recipe = json!({"role":role});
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
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            ext.join("lesson/bin/fixture"),
            std::fs::Permissions::from_mode(0o700),
        )
        .unwrap();
    }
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
    let create = || aip::app::task::create(&pool, &pid, "纪要任务", "起草并交付", &steps);
    assert!(
        app::work_thread::manual(Some(("missing".into(), 1)), create())
            .await
            .is_err()
    );
    let tid = app::work_thread::manual(None, create()).await.unwrap();
    let other = person(&app).await;
    for action in ["resume", "cancel"] {
        call(
            &app,
            &format!("{other}/tasks/{tid}/{action}"),
            Some(b"{}".to_vec()),
            StatusCode::NOT_FOUND,
        )
        .await;
    }
    let pending = json_call(&app, &format!("{base}/tasks/{tid}"), Value::Null).await;
    let cid = pending["conversation"].as_str().unwrap();
    let trace = format!("{base}/conversations/{cid}/work");
    call(
        &app,
        &format!("{other}/conversations/{cid}/work"),
        None,
        StatusCode::NOT_FOUND,
    )
    .await;
    assert!(
        app::work_thread::propose_review_memory(&pool, &pid, &tid, 1)
            .await
            .is_err()
    );
    let before = json_call(&app, &trace, Value::Null).await;
    assert_eq!(before["tasks"][0]["id"], tid);
    assert_eq!(before["tasks"][0]["origin"]["kind"], "manual");
    assert!(before["tasks"][0]["origin"]["model"].is_null());
    let profile: String =
        sqlx::query_scalar("SELECT model_profile FROM conversations WHERE conversation_id=?")
            .bind(cid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(profile, "");
    assert!(
        app::work_thread::bind_first_model(&pool, "other", cid, "mock")
            .await
            .is_err()
    );
    call(
        &app,
        &format!("{base}/chat"),
        Some(
            json!({"conversation":cid,"model":"mock","message":"查看工作"})
                .to_string()
                .into_bytes(),
        ),
        StatusCode::OK,
    )
    .await;
    assert!(app::work_thread::bind_first_model(&pool, &pid, cid, "mock")
        .await
        .is_err());
    let reopened = router(root.path().into(), HOST.into()).await.unwrap();
    let persisted = json_call(&reopened, &trace, Value::Null).await;
    assert_eq!(
        persisted["tasks"][0]["origin"],
        before["tasks"][0]["origin"]
    );
    assert_eq!(pending["actions"], json!(["start", "cancel"]));
    json_call(&app, &format!("{base}/tasks/{tid}/resume"), json!({})).await;
    let d = json_call(&app, &format!("{base}/tasks/{tid}"), Value::Null).await;
    assert_eq!(d["task"]["state"], "ReviewRequired");
    assert!(d["review"].is_null());
    assert_eq!(d["actions"], json!(["accept", "resolve", "cancel"]));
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
    let after = json_call(&app, &trace, Value::Null).await;
    let events = after["tasks"][0]["events"].as_array().unwrap();
    assert!(events.iter().any(|e| e["state"] == "ReviewRequired"));
    assert_eq!(events.last().unwrap()["state"], "Completed");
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
    let (root, app) = setup().await;
    assert_eq!(
        json_call(&app, "/api/operations", Value::Null).await,
        json!([])
    );
    let pool = app::open_workspace(root.path()).await.unwrap();
    let dir = fake_aiv(root.path());
    let manifest = dir.join("capability.toml");
    let original = std::fs::read_to_string(&manifest).unwrap();
    let header = original.split_once("operations=").unwrap().0;
    std::fs::write(
        manifest,
        format!(
            r#"{header}operations=["article.adapt","publish.submit"]
permissions=["input.read","output.write"]
[operation_specs."article.adapt"]
title="图文适配"
platforms=["wechat"]
[operation_specs."publish.submit"]
title="草稿"
external="publish"
platforms=["wechat"]
"#
        ),
    )
    .unwrap();
    let cap = app::capability::load(&dir).unwrap();
    app::capability::install(&pool, &cap).await.unwrap();
    let ops = json_call(&app, "/api/operations", Value::Null).await;
    let ops = ops.as_array().unwrap();
    assert_eq!(ops.len(), 2, "{ops:?}");
    let adapt = ops
        .iter()
        .find(|o| o["operation"] == "article.adapt")
        .unwrap();
    assert_eq!(adapt["platforms"], json!(["wechat"]));
    assert_eq!(adapt["installed"], true);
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

/// 假 aiv：按协议 v1 回一个 kind=script 的产物。Windows 用 cmd 调 PowerShell，其余平台用 sh。
fn fake_aiv(root: &std::path::Path) -> std::path::PathBuf {
    let cap = root.join("extensions").join("aiv");
    let bin = cap.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    #[cfg(windows)]
    let entry = {
        std::fs::write(bin.join("aiv.cmd"), "@echo off\r\npowershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"%~dp0aiv.ps1\"\r\n").unwrap();
        std::fs::write(bin.join("aiv.ps1"), r##"[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$payload = [Console]::In.ReadToEnd()
$rid = [regex]::Match($payload, '"request_id":"([^"]*)"').Groups[1].Value
New-Item -ItemType Directory -Force -Path out | Out-Null
$body = "# Script" + [char]10 + [char]10 + "Fixture narration script." + [char]10
[IO.File]::WriteAllText((Join-Path (Get-Location) 'out/script.md'), $body, [Text.UTF8Encoding]::new($false))
$sha = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes((Join-Path (Get-Location) 'out/script.md')))).Replace('-','').ToLower()
[Console]::Out.Write('{"protocol":1,"request_id":"' + $rid + '","ok":true,"artifacts":[{"kind":"script","path":"out/script.md","sha256":"' + $sha + '"}]}')
"##).unwrap();
        "bin/aiv.cmd"
    };
    #[cfg(not(windows))]
    let entry = {
        let path = bin.join("aiv");
        std::fs::write(&path, r##"#!/bin/sh
payload=$(cat)
rid=$(printf '%s' "$payload" | sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
mkdir -p out
printf '# Script\n\nFixture narration script.\n' > out/script.md
if command -v sha256sum >/dev/null 2>&1; then sha=$(sha256sum out/script.md | cut -d' ' -f1); else sha=$(shasum -a 256 out/script.md | cut -d' ' -f1); fi
printf '{"protocol":1,"request_id":"%s","ok":true,"artifacts":[{"kind":"script","path":"out/script.md","sha256":"%s"}]}' "$rid" "$sha"
"##).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        "bin/aiv"
    };
    std::fs::write(
        cap.join("capability.toml"),
        format!("id=\"aiv\"\nversion=\"0.0.0-test\"\nprotocol=1\nentry=\"{entry}\"\noperations=[\"script.propose\",\"storyboard.plan\"]\npermissions=[\"input.read\",\"output.write\"]\n\n[operation_specs.\"script.propose\"]\ntitle=\"口播候选\"\nreview=true\nreview_artifact=\"script\"\n[operation_specs.\"storyboard.plan\"]\ntitle=\"分镜\"\n[pipelines.oral-video]\nstages=[{{id=\"script\",operation=\"script.propose\",review=true}},{{id=\"storyboard\",operation=\"storyboard.plan\",context=[\"recording\"]}}]\n"),
    )
    .unwrap();
    cap
}

#[tokio::test]
async fn production_create_review_and_resume_with_fake_aiv() {
    let (root, app) = setup().await;
    let base = person(&app).await;
    // multipart：字段名、可选文件名、内容
    let form = |fields: &[(&str, Option<&str>, &[u8])]| {
        let mut body = vec![];
        for (name, file, bytes) in fields {
            body.extend_from_slice(
                format!("--b\r\nContent-Disposition: form-data; name=\"{name}\"").as_bytes(),
            );
            if let Some(file) = file {
                body.extend_from_slice(format!("; filename=\"{file}\"").as_bytes());
            }
            body.extend_from_slice(b"\r\nContent-Type: application/octet-stream\r\n\r\n");
            body.extend_from_slice(bytes);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(b"--b--\r\n");
        body
    };
    async fn send(app: &Router, path: &str, body: Vec<u8>) -> (StatusCode, Value) {
        let req = Request::builder()
            .uri(path)
            .method("POST")
            .header("host", HOST)
            .header("origin", format!("http://{HOST}"))
            .header("x-aif", "1")
            .header("content-type", "multipart/form-data; boundary=b")
            .body(Body::from(body))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        let code = res.status();
        let bytes = to_bytes(res.into_body(), 4 * 1024 * 1024).await.unwrap();
        (code, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }
    let create = format!("{base}/tasks/production");
    let doc = "# 标题\n\n正文。\n".as_bytes();
    // 输入校验先于能力检查：类型、字数、空内容
    for bad in [
        form(&[("file", Some("cover.png"), b"\x89PNG")]),
        form(&[("max_chars", None, b"abc"), ("file", Some("a.md"), doc)]),
        form(&[("file", Some("a.md"), b"   ")]),
        form(&[]),
    ] {
        assert_eq!(send(&app, &create, bad).await.0, StatusCode::BAD_REQUEST);
    }
    // 缺少视频流水线时明确提示
    let (code, body) = send(&app, &create, form(&[("file", Some("brief.md"), doc)])).await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");
    assert!(body["error"].as_str().unwrap().contains("流水线"), "{body}");

    let cap_dir = fake_aiv(root.path());
    // 同一操作由不同 ID 和流水线名提供，页面不依赖发行包名称。
    let manifest = cap_dir.join("capability.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        text.replace("id=\"aiv\"", "id=\"alternate\"")
            .replace("pipelines.oral-video", "pipelines.lesson"),
    )
    .unwrap();
    let pool = app::open_workspace(root.path()).await.unwrap();
    let cap = app::capability::load(&cap_dir).unwrap();
    app::capability::install(&pool, &cap).await.unwrap();
    app::capability::set_enabled(&pool, "alternate", true)
        .await
        .unwrap();
    for permission in ["input.read", "output.write"] {
        app::capability::grant_installed(&pool, "alternate", permission, "user")
            .await
            .unwrap();
    }
    // 外部能力安装后默认不加载给任何人物，这里显式加载给测试人物
    for p in app::person::list(&pool).await.unwrap() {
        app::capability::set_person(&pool, &p.person_id, "alternate", true)
            .await
            .unwrap();
    }
    let caps = json_call(&app, "/api/capabilities", Value::Null).await;
    assert_eq!(caps[0]["enabled"], true, "{caps}");
    assert_eq!(caps[0]["issues"], json!([]));

    let choices = json_call(&app, &format!("{base}/production-pipelines"), Value::Null).await;
    assert_eq!(choices, json!(["alternate:lesson"]));
    assert_eq!(
        send(
            &app,
            &create,
            form(&[
                ("pipeline", None, b"other:oral-video"),
                ("file", Some("brief.md"), doc)
            ])
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    // 新建制作：口播任务运行到待审核，审稿快照来自能力回执
    let (code, created) = send(
        &app,
        &create,
        form(&[
            ("title", None, "产品介绍".as_bytes()),
            ("file", Some("brief.md"), doc),
        ]),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{created}");
    assert_eq!(created["task_state"], "ReviewRequired", "{created}");
    assert_eq!(created["source_name"], "brief.md");
    let tid = created["script_task_id"].as_str().unwrap();
    // 同一来源已有进行中的制作 → 409
    assert_eq!(
        send(&app, &create, form(&[("file", Some("brief.md"), doc)]))
            .await
            .0,
        StatusCode::CONFLICT
    );
    let detail = json_call(&app, &format!("{base}/tasks/{tid}"), Value::Null).await;
    assert_eq!(detail["review"]["status"], "pending", "{detail}");
    assert!(detail["review"]["body"]
        .as_str()
        .unwrap()
        .contains("Fixture"));
    assert!(detail["actions"]
        .as_array()
        .unwrap()
        .contains(&json!("accept")));
    let list = json_call(&app, &format!("{base}/productions"), Value::Null).await;
    assert_eq!(list[0]["stage"], "script", "{list}");
    assert_eq!(list[0]["title"], "产品介绍");
    assert_eq!(list[0]["script_task_id"], tid);
    let pid = list[0]["production_id"].as_str().unwrap();

    let task = format!("{base}/tasks/{tid}");
    let old = json!({"revision":1,"sha256":detail["review"]["sha256"],"note":"精简开头"});
    json_call(&app, &format!("{task}/return"), old.clone()).await;
    let mut revision = old.clone();
    revision["body"] = json!("Fixture revised");
    let detail = json_call(&app, &format!("{task}/revise"), revision).await;
    assert_eq!(detail["review"]["revision"], 2);
    call(
        &app,
        &format!("{task}/return"),
        Some(old.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    let current = json_call(&app, &task, Value::Null).await;
    assert_eq!(current["review"]["status"], "pending");
    assert_eq!(current["review"]["body"], "Fixture revised");
    // Even an identical content digest cannot authorize a different revision.
    let stale = json!({"revision":1,"sha256":detail["review"]["sha256"]});
    call(
        &app,
        &format!("{task}/accept"),
        Some(stale.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    let unchanged = json_call(&app, &task, Value::Null).await;
    assert_eq!(unchanged["task"]["state"], "ReviewRequired");
    assert_eq!(unchanged["review"]["status"], "pending");
    // Simulate an unreadable revision in the isolated workspace.
    sqlx::query("UPDATE reviews SET body='broken' WHERE task_id=? AND revision=2")
        .bind(tid)
        .execute(&pool)
        .await
        .unwrap();
    let broken = json_call(&app, &task, Value::Null).await;
    assert_eq!(broken["verified"], false);
    assert!(!broken["actions"]
        .as_array()
        .unwrap()
        .contains(&json!("accept")));
    call(
        &app,
        &format!("{task}/accept"),
        Some(b"{}".to_vec()),
        StatusCode::CONFLICT,
    )
    .await;
    sqlx::query("UPDATE reviews SET body='Fixture revised' WHERE task_id=? AND revision=2")
        .bind(tid)
        .execute(&pool)
        .await
        .unwrap();
    // 接受口播稿后继续：没有配音候选时停在配音阶段，不自动生成
    let accepted = json_call(
        &app,
        &format!("{base}/tasks/{tid}/accept"),
        json!({"revision":detail["review"]["revision"],"sha256": detail["review"]["sha256"]}),
    )
    .await;
    assert_eq!(accepted["task"]["state"], "Completed", "{accepted}");
    let resumed = json_call(&app, &format!("{base}/productions/{pid}/resume"), json!({})).await;
    assert_eq!(resumed["production"]["stage"], "narration", "{resumed}");
    assert_eq!(resumed["open_task"], Value::Null);
    assert_eq!(resumed["resume"]["needs"][0]["item"], "recording");
    assert_eq!(resumed["production"]["script_task_id"], tid);
    let list = json_call(&app, &format!("{base}/productions"), Value::Null).await;
    assert_eq!(list[0]["stage"], "narration");
    let voice_url = format!("{base}/tasks/{tid}/narration");
    let plan = json_call(&app, &voice_url, Value::Null).await;
    assert_eq!(plan["script"], "Fixture revised");
    assert!(plan["issue"].is_string());
    call(
        &app,
        &voice_url,
        Some(
            json!({"action":"generate","allow_remote":true,"token":"obsolete"})
                .to_string()
                .into_bytes(),
        ),
        StatusCode::CONFLICT,
    )
    .await;
    let docs = format!("{base}/documents");
    json_call(
        &app,
        &docs,
        json!({"name":"fresh.md","content":"# 新文章\n\n从知识库生成口播。"}),
    )
    .await;
    let rows = json_call(&app, &docs, Value::Null).await;
    let key = rows[0]["document_id"].as_str().unwrap();
    let start = |version: &'static [u8]| {
        form(&[
            ("document", None, key.as_bytes()),
            ("revision", None, version),
        ])
    };
    assert_eq!(
        send(&app, &create, start(b"2")).await.0,
        StatusCode::BAD_REQUEST
    );
    let (code, draft) = send(&app, &create, start(b"1")).await;
    assert_eq!(code, StatusCode::OK, "{draft}");
    assert_eq!(draft["task_state"], "ReviewRequired");
    assert_eq!(draft["source_name"], format!("{key}-v1.md"));
    // 字幕字数非法、制作不存在
    call(
        &app,
        &format!("{base}/productions/{pid}/resume"),
        Some(br#"{"subtitle_chars":0}"#.to_vec()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    call(
        &app,
        &format!("{base}/productions/missing/resume"),
        Some(b"{}".to_vec()),
        StatusCode::NOT_FOUND,
    )
    .await;
    pool.close().await;
}

#[tokio::test]
async fn person_capabilities_bind_builtin_and_external() {
    let (_root, app) = setup().await;
    let base = person(&app).await;
    let caps = json_call(&app, &format!("{base}/capabilities"), Value::Null).await;
    let arr = caps.as_array().unwrap();
    assert!(
        arr.iter().all(|c| c["external"] == false),
        "no external installed"
    );
    assert_eq!(
        arr.iter().filter(|c| c["loaded"] == true).count(),
        app::catalog::BUILTINS.len(),
        "{caps}"
    );
    // 基本能力不能卸下
    call(
        &app,
        &format!("{base}/capabilities/aip.persona"),
        Some(br#"{"enabled":false}"#.to_vec()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    // 卸下工作室后导入被拒，再加载恢复
    let caps = json_call(
        &app,
        &format!("{base}/capabilities/aip.studio"),
        json!({"enabled": false}),
    )
    .await;
    assert_eq!(
        caps.as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "aip.studio")
            .unwrap()["ready"],
        false
    );
    let recipe = multipart(&[
        (
            "recipe",
            "application/json",
            br#"{"role":"voice","provider":"local","model":"import","prompt":"x","voice_id":"v"}"#,
        ),
        ("file", "application/octet-stream", b"RIFFxxxxWAVEfmt "),
    ]);
    call(
        &app,
        &format!("{base}/studio/import"),
        Some(recipe),
        StatusCode::BAD_REQUEST,
    )
    .await;
    json_call(
        &app,
        &format!("{base}/capabilities/aip.studio"),
        json!({"enabled": true}),
    )
    .await;
    // 非法 ID
    call(
        &app,
        &format!("{base}/capabilities/Bad%20id"),
        Some(br#"{"enabled":true}"#.to_vec()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    call(
        &app,
        &format!("{base}/capabilities/nope.unknown"),
        Some(br#"{"enabled":true}"#.to_vec()),
        StatusCode::NOT_FOUND,
    )
    .await;
}

#[tokio::test]
async fn wechat_registration_never_overwrites_or_returns_secret() {
    let (root, app) = setup().await;
    let payload = |secret: &str| {
        json!({"id":"main","appid":"wx1234567890abcdef","secret":secret})
            .to_string()
            .into_bytes()
    };
    let url = "/api/accounts";
    let data = call(&app, url, Some(payload("test-only")), StatusCode::OK).await;
    assert!(!String::from_utf8_lossy(&data).contains("test-only"));
    call(&app, url, Some(payload("other")), StatusCode::CONFLICT).await;
    assert_eq!(data, call(&app, url, None, StatusCode::OK).await);
    assert_eq!(
        app::accounts::credentials(root.path(), "wechat", "main")
            .unwrap()
            .secret,
        "test-only"
    );
}

#[tokio::test]
async fn growth_is_scoped_to_person_id() {
    let (_root, app) = setup().await;
    let a = person(&app).await;
    let b = person(&app).await;
    assert_ne!(a, b);
    json_call(
        &app,
        &format!("{a}/documents"),
        json!({"name":"笔记.md","content":"核心知识点数据库恢复"}),
    )
    .await;
    for (who, expected) in [(&a, 1), (&b, 0)] {
        let hits = json_call(
            &app,
            &format!("{who}/documents/search"),
            json!({"query":"数据库"}),
        )
        .await;
        assert_eq!(hits.as_array().unwrap().len(), expected);
        let history = json_call(&app, &format!("{who}/growth"), Value::Null).await;
        assert!(history["skills"].is_array());
    }
    let ma = format!("{a}/memories");
    let mb = format!("{b}/memories");
    json_call(
        &app,
        &ma,
        json!({"action":"propose","content":"讲解时举例","category":"preference"}),
    )
    .await;
    let pending = json_call(&app, &ma, Value::Null).await;
    let action = json!({"action":"accept","candidate":pending["pending"][0]["candidate_id"]});
    call(
        &app,
        &mb,
        Some(action.to_string().into_bytes()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    json_call(&app, &ma, action).await;
    let active = json_call(&app, &ma, Value::Null).await;
    assert_eq!(active["active"][0]["content"], "讲解时举例");
    assert_eq!(json_call(&app, &mb, Value::Null).await["active"], json!([]));
    json_call(
        &app,
        &ma,
        json!({"action":"expire","memory":active["active"][0]["memory_id"]}),
    )
    .await;
    assert_eq!(json_call(&app, &ma, Value::Null).await["active"], json!([]));
}

#[tokio::test]
async fn skill_requires_latest_pass_and_owner_confirmation() {
    let (_root, app) = setup().await;
    let who = person(&app).await;
    let url = format!("{who}/growth");
    let other = format!("{}/growth", person(&app).await);
    let skill = json_call(
        &app,
        &url,
        json!({"action":"start","name":"总结","goal":"包含结论"}),
    )
    .await["skill"]
        .clone();
    json_call(&app, &url, json!({"action":"practice","skill":skill})).await;
    let mut pass = json!(null);
    for content in ["结论", "缺失", "结论"] {
        let doc = json_call(
            &app,
            &format!("{who}/documents"),
            json!({"name":"报告.md","content":content}),
        )
        .await;
        let report=json_call(&app,&url,json!({"action":"evaluate","skill":skill,"required":"结论","document":doc["document_id"]})).await;
        if content == "结论" {
            assert_eq!(report["verdict"], "pass");
            pass =
                json!({"action":"master","skill":skill,"run":report["eval_run_id"],"confirm":true});
        } else {
            assert_ne!(report["verdict"], "pass");
            call(
                &app,
                &url,
                Some(pass.to_string().into_bytes()),
                StatusCode::BAD_REQUEST,
            )
            .await;
        }
    }
    call(
        &app,
        &other,
        Some(pass.to_string().into_bytes()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    json_call(&app, &url, pass).await;
    assert_eq!(
        json_call(&app, &url, Value::Null).await["skills"][0][1],
        "mastered"
    );
}

#[tokio::test]
async fn versions_preserve_history_and_isolate_people() {
    let (_root, app) = setup().await;
    let a = person(&app).await;
    let b = person(&app).await;
    let url = format!("{a}/versions");
    let save = format!("{a}/commits");
    let old = json_call(&app, &save, json!({"message":"原始"})).await["commit"].clone();
    let create = json!({"action":"create","name":"trial","from":old});
    call(
        &app,
        &format!("{b}/versions"),
        Some(create.to_string().into_bytes()),
        StatusCode::NOT_FOUND,
    )
    .await;
    json_call(&app, &url, create).await;
    json_call(&app, &url, json!({"action":"checkout","name":"trial"})).await;
    json_call(
        &app,
        &format!("{a}/documents"),
        json!({"name":"试验.md","content":"试验资料"}),
    )
    .await;
    let restore =
        json!({"action":"restore","branch":"trial","head":old,"target":old,"confirm":true});
    call(
        &app,
        &url,
        Some(restore.to_string().into_bytes()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    let head = json_call(&app, &save, json!({"message":"加入资料"})).await["commit"].clone();
    let diff = json_call(&app, &url, json!({"action":"diff","from":old,"to":head})).await;
    assert!(!diff.as_array().unwrap().is_empty());
    let restored = json_call(
        &app,
        &url,
        json!({"action":"restore","branch":"trial","head":head,"target":old,"confirm":true}),
    )
    .await;
    assert_ne!(restored["commit"], head);
    let detail = json_call(&app, &a, Value::Null).await;
    assert_eq!(detail["commits"][1]["commit_id"], head);
    assert_eq!(
        json_call(&app, &format!("{a}/documents"), Value::Null).await,
        json!([])
    );
}

#[tokio::test]
async fn profile_history_and_stale_restore() {
    let (_root, app) = setup().await;
    let base = person(&app).await;
    let original = json_call(&app, &base, Value::Null).await;
    let change = json!({"base":original["person"],"state":"paused","name":"新名字","bio":"简介"});
    let profile = json_call(&app, &format!("{base}/profile"), change.clone()).await;
    assert_eq!(profile["lifecycle_state"], "paused");
    call(
        &app,
        &format!("{base}/profile"),
        Some(change.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    json_call(
        &app,
        &format!("{base}/profile"),
        json!({"base":profile,"state":"active","name":"新名字","bio":"简介"}),
    )
    .await;
    let a = json_call(
        &app,
        &format!("{base}/persona"),
        json!({"base":null,"content":"第一版"}),
    )
    .await;
    let b = json_call(
        &app,
        &format!("{base}/persona"),
        json!({"base":a["revision"],"content":"第二版"}),
    )
    .await;
    let path = format!("{base}/persona/{}", a["revision"].as_str().unwrap());
    let diff = json_call(&app, &format!("{path}/diff"), Value::Null).await;
    assert!(diff["diff"].as_str().unwrap().contains("+第一版"));
    let body = json!({"base":b["revision"]});
    json_call(&app, &format!("{path}/restore"), body.clone()).await;
    call(
        &app,
        &format!("{path}/restore"),
        Some(body.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    let detail = json_call(&app, &base, Value::Null).await;
    assert_eq!(detail["persona"], "第一版");
    assert_eq!(detail["snapshot_matches"], false);
    assert_eq!(detail["history"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn profile_age_can_be_fixed_derived_or_cleared() {
    let (_root, app) = setup().await;
    let mut p = json_call(
        &app,
        "/api/people",
        json!({"name":"小夏","gender":"女","age":"27"}),
    )
    .await;
    assert_eq!(p["age"], 27);
    let url = format!("/api/people/{}/profile", p["person_id"].as_str().unwrap());
    for month in ["2000-05", ""] {
        p = json_call(
            &app,
            &url,
            json!({"base":p,"name":"小夏","state":"active","bio":"","birth_month":month,"age":""}),
        )
        .await;
        assert_eq!(p["gender"], "女");
        assert_eq!(p["age"].is_number(), !month.is_empty());
    }
}

#[tokio::test]
async fn goal_controls_check_person_revision_and_schedule() {
    let (_root, app) = setup().await;
    let a = person(&app).await;
    let b = person(&app).await;
    let url = format!("{a}/work");
    let g=json_call(&app,&url,json!({"action":"create","source":"one two","spec":{"objective":"核对字数","targets":[{"kind":"document","operation":"text.word_count"}]}})).await;
    let id = g["id"].as_str().unwrap();
    let home = json_call(&app, "/api/home", Value::Null).await;
    let cid = home["sessions"][0]["conversation_id"].as_str().unwrap();
    let trace = format!("{a}/conversations/{cid}/work");
    let data = json_call(&app, &trace, Value::Null).await;
    assert_eq!(data["goals"][0]["id"], id);
    assert_eq!(data["goals"][0]["title"], "核对字数");
    assert_eq!(data["tasks"], json!([]));
    let cmd = |action: &str, revision: i64| json!({"action":action,"revision":revision,"goal":id});
    assert_eq!(
        json_call(&app, &url, Value::Null).await["agenda"][0]["goal"],
        id
    );
    assert_eq!(
        json_call(&app, &format!("{b}/work"), Value::Null).await["jobs"],
        json!([])
    );
    call(
        &app,
        &format!("{b}/work/{id}"),
        None,
        StatusCode::BAD_REQUEST,
    )
    .await;
    call(
        &app,
        &format!("{b}/work"),
        Some(cmd("cancel", 1).to_string().into_bytes()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert_eq!(
        json_call(&app, &url, cmd("pause", 1)).await["status"],
        "paused"
    );
    call(
        &app,
        &url,
        Some(cmd("run", 1).to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    json_call(&app, &url, cmd("resume", 2)).await;
    json_call(
        &app,
        &url,
        json!({"action":"schedule","revision":3,"goal":id,"interval":30,"runs":2}),
    )
    .await;
    let history = json_call(&app, &format!("{url}/{id}"), Value::Null).await;
    assert_eq!(history[3]["event"], "scheduled");
    assert_eq!(
        json_call(&app, &url, cmd("cancel", 4)).await["status"],
        "cancelled"
    );
    let data = json_call(&app, &trace, Value::Null).await;
    assert_eq!(data["goals"][0]["state"], "cancelled");
    for action in ["start", "stop"] {
        let r = json_call(&app, &url, json!({"action":action})).await;
        assert_eq!(r["running"], action == "start");
    }
}

#[tokio::test]
async fn code_snapshot_and_project_isolation() {
    let (_root, app) = setup().await;
    let url = format!("{}/code", person(&app).await);
    let file =
        |action: &str| json!({"action":action,"project":"demo","path":"main.py","content":"x=1"});
    let saved = json_call(&app, &url, file("write")).await;
    assert_eq!(json_call(&app, &url, file("read")).await["content"], "x=1");
    let snapshot = json_call(&app, &url, file("snapshot")).await;
    assert_eq!(snapshot["files"]["main.py"], saved["sha256"]);
    assert_eq!(snapshot["reusable"], false);
    let mut approve = file("approve_source");
    approve["confirm"] = snapshot["snapshot"].clone();
    call(
        &app,
        &url,
        Some(approve.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    let mut change = file("write");
    change["sha256"] = saved["sha256"].clone();
    change["content"] = json!("x=2");
    json_call(&app, &url, change).await;
    let mut test = file("test");
    test["confirm"] = snapshot["snapshot"].clone();
    call(
        &app,
        &url,
        Some(test.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    let other = format!("{}/code", person(&app).await);
    assert_eq!(
        json_call(&app, &other, json!({"action":"list"})).await["items"],
        json!([])
    );
}

#[tokio::test]
async fn citations_use_owned_revision_and_include_tables() {
    let (_root, app) = setup().await;
    let a = person(&app).await;
    let b = person(&app).await;
    json_call(&app,&format!("{a}/documents"),json!({"name":"sample.md","content":"| Name | File |\n|---|---|\n| entry | `example.c:2` |"})).await;
    let docs = json_call(&app, &format!("{a}/documents"), Value::Null).await;
    let mut req = json!({"document":docs[0]["document_id"],"revision":1,"file":"example.c","old":"a\nb\nc","new":"start\na\nb\nc"});
    let report = json_call(&app, &format!("{a}/citations"), req.clone()).await;
    assert_eq!(report["rows"][0]["target"], 3);
    call(
        &app,
        &format!("{b}/citations"),
        Some(req.to_string().into_bytes()),
        StatusCode::BAD_REQUEST,
    )
    .await;
    req["revision"] = json!(2);
    call(
        &app,
        &format!("{a}/citations"),
        Some(req.to_string().into_bytes()),
        StatusCode::BAD_REQUEST,
    )
    .await;
}

#[tokio::test]
async fn global_chat_profile_supplies_media_without_copying_credentials() {
    let (root, app) = setup().await;
    let path = person(&app).await;
    let profile = json!({"model":"MiniMax-M3.1-Flash","endpoint":"https://api.minimaxi.com/v1","key":"fixture-secret"});
    let id = json_call(&app, "/api/models", profile.clone()).await["id"].clone();
    assert!(id.is_string());
    let mut other = profile;
    other["endpoint"] = json!("https://api.minimaxi.com.example.org/v1");
    json_call(&app, "/api/models", other).await;
    let list = json_call(&app, "/api/media-models", Value::Null).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], id);
    assert_eq!(list[0]["models"]["tts"], "speech-2.8-hd");
    let studio = json_call(&app, &format!("{path}/studio"), Value::Null).await;
    assert!(studio["providers"].as_array().unwrap().contains(&list[0]));
    assert!(!studio.to_string().contains("fixture-secret"));
    assert!(
        !std::fs::read_to_string(root.path().join("config/models.json"))
            .unwrap_or_default()
            .contains("fixture-secret")
    );
}

#[test]
fn conversation_titles_hide_work_payloads() {
    assert_eq!(conversation_title("/work review {payload}"), "引用复核");
    assert_eq!(conversation_title("/work plan 整理  资料"), "整理 资料");
    assert_eq!(conversation_title(&"资料".repeat(50)).chars().count(), 48);
}

#[tokio::test]
#[ignore = "需要在相邻的 aie 仓库先运行 npm run package，并提供 Node.js 20+"]
async fn aie_flow() {
    let (root, app) = setup().await;
    let base = person(&app).await;
    let pool = app::open_workspace(root.path()).await.unwrap();
    let cap = app::capability::load(&std::fs::canonicalize("../aie/dist/aie").unwrap()).unwrap();
    app::capability::install(&pool, &cap).await.unwrap();
    app::capability::set_enabled(&pool, "aie", true)
        .await
        .unwrap();
    let person = base.split('/').next_back().unwrap();
    app::capability::set_person(&pool, person, "aie", true)
        .await
        .unwrap();
    assert_eq!(
        json_call(&app, &format!("{base}/production-pipelines"), Value::Null).await,
        json!(["aie:interactive"])
    );
    let upload = |file: &str, doc: &str| {
        app.clone().oneshot(Request::builder().uri(format!("{base}/tasks/production")).method("POST").header("host",HOST).header("origin",format!("http://{HOST}")).header("x-aif","1").header("content-type","multipart/form-data; boundary=b").body(Body::from(format!("--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file}\"\r\n\r\n{doc}\r\n--b\r\nContent-Disposition: form-data; name=\"pipeline\"\r\n\r\naie:interactive\r\n--b--\r\n"))).unwrap())
    };
    for (file, doc) in [("a.md", "{}"), ("a.json", "{")] {
        assert_eq!(
            upload(file, doc).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }
    let res = upload(
        "pages.json",
        &std::fs::read_to_string("../aie/examples/pages.json").unwrap(),
    )
    .await
    .unwrap();
    let created: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(created["task_state"], "ReviewRequired", "{created}");
    let tid = created["task_id"].as_str().unwrap();
    let task = format!("{base}/tasks/{tid}");
    let detail = json_call(&app, &task, Value::Null).await;
    assert_eq!(
        detail["review"]["artifact_kind"], "interactive_source",
        "{detail}"
    );
    let a = detail["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["kind"] == "interactive_html")
        .unwrap();
    let frame = format!(
        "/interactive/{person}/{tid}/{}/{}",
        a["step"].as_str().unwrap(),
        a["index"]
    );
    call(&app, &frame, None, StatusCode::FORBIDDEN).await;
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(frame)
                .header("host", HOST)
                .header("sec-fetch-site", "same-origin")
                .header("sec-fetch-dest", "iframe")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers()[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .unwrap()
        .starts_with("sandbox allow-scripts; default-src 'none'"));
    let prod = format!(
        "{base}/productions/{}",
        created["production_id"].as_str().unwrap()
    );
    let export = format!("{prod}/export-html");
    call(&app, &export, Some(b"{}".to_vec()), StatusCode::BAD_REQUEST).await;
    json_call(
        &app,
        &format!("{task}/accept"),
        json!({"revision":detail["review"]["revision"],"sha256":detail["review"]["sha256"]}),
    )
    .await;
    assert_eq!(
        json_call(&app, &format!("{base}/productions"), Value::Null).await[0]["stage"],
        "export"
    );
    let r = json_call(&app, &format!("{prod}/resume"), json!({})).await;
    assert!(r["production"]["delivery_task_id"].is_string(), "{r}");
    let bytes = call(&app, &export, Some(b"{}".to_vec()), StatusCode::OK).await;
    assert!(String::from_utf8(bytes).unwrap().contains("<script"));
    assert_eq!(
        json_call(&app, &format!("{base}/productions"), Value::Null).await[0]["status"],
        "completed"
    );
    // Protocol integration only: emulate a model proposal in an isolated workspace.
    use aip::services::tools::{execute, ToolCtx};
    let ctx = ToolCtx {
        pool: &pool,
        person_id: person,
        ws_root: root.path(),
    };
    let ops = execute("capability.list", &json!({}), &ctx)
        .await
        .unwrap()
        .result;
    assert!(ops["operations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["operation"] == "interactive.preview" && v["input"] == "json_document"));
    let proposal =
        |text: &str| json!({"capability":"aie","operation":"interactive.preview","text":text});
    assert!(execute("capability.propose", &proposal("bad"), &ctx)
        .await
        .is_err());
    let doc = std::fs::read_to_string("../aie/examples/narrated.json").unwrap();
    let proposed =
        app::work_thread::manual(None, execute("capability.propose", &proposal(&doc), &ctx))
            .await
            .unwrap()
            .result;
    let uri = format!("{base}/tasks/{}", proposed["task_id"].as_str().unwrap());
    assert_eq!(
        json_call(&app, &uri, Value::Null).await["task"]["state"],
        "Planned"
    );
    let preview = json_call(&app, &format!("{uri}/resume"), json!({})).await;
    assert_eq!(preview["task"]["state"], "ReviewRequired", "{preview}");
    assert_eq!(preview["verified"], true);
    assert_eq!(preview["review"]["body"], doc);
    assert!(preview["speech"]["error"].is_string());
    call(
        &app,
        &format!("{uri}/narrate"),
        Some(
            json!({"sha256":preview["review"]["sha256"],"plan":"stale","allow_remote":false})
                .to_string()
                .into_bytes(),
        ),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert_eq!(
        json_call(&app, &uri, Value::Null).await["review"]["status"],
        "pending"
    );
    let cid = preview["conversation"].as_str().unwrap();
    let history = format!("{base}/conversations/{cid}/work");
    // Read-only review uses the stored snapshot, never a client-provided body.
    let check = |hash: &str| {
        json!({"conversation":cid,"model":"mock","message":"请自检",
        "check":{"task":proposed["task_id"],"revision":preview["review"]["revision"],"sha256":hash}})
    };
    for (hash, valid) in [
        ("stale", false),
        (preview["review"]["sha256"].as_str().unwrap(), true),
    ] {
        let events = call(
            &app,
            &format!("{base}/chat"),
            Some(check(hash).to_string().into_bytes()),
            StatusCode::OK,
        )
        .await;
        let events = String::from_utf8(events).unwrap();
        assert_eq!(events.contains("待审证据"), valid, "{events}");
        assert_eq!(events.contains("生成失败"), !valid, "{events}");
    }
    assert_eq!(
        json_call(&app, &uri, Value::Null).await["review"]["status"],
        "pending"
    );
    let feedback = "讲解时先给出直观例子";
    json_call(&app, &format!("{uri}/return"), json!({"note":feedback,"revision":preview["review"]["revision"],"sha256":preview["review"]["sha256"]})).await;
    let trace = json_call(&app, &history, Value::Null).await;
    let review = &trace["tasks"][0]["reviews"][0];
    assert_eq!(review["note"], feedback);
    assert_eq!(review["status"], "returned");
    let rows = json_call(&app, &format!("{base}/tasks"), Value::Null).await;
    let item = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["task_id"] == proposed["task_id"])
        .unwrap();
    assert_eq!(item["review_status"], "returned");
    assert_eq!(item["display_state"], "Returned");
    assert_eq!(trace["tasks"][0]["display_state"], item["display_state"]);
    let returned = json_call(&app, &uri, Value::Null).await;
    assert_eq!(returned["display_state"], item["display_state"]);
    assert!(!returned["actions"]
        .as_array()
        .unwrap()
        .contains(&json!("accept")));
    assert_eq!(item["conversation"], cid);
    let home = json_call(&app, "/api/home", Value::Null).await;
    assert_eq!(
        home["people"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["person_id"] == person)
            .unwrap()["work"]["returned"],
        1
    );
    let tid = proposed["task_id"].as_str().unwrap();
    let rev = review["revision"].as_i64().unwrap();
    assert!(
        app::work_thread::propose_review_excerpt(&pool, "foreign", tid, rev, None)
            .await
            .is_err()
    );
    assert!(
        app::work_thread::propose_review_excerpt(&pool, person, tid, rev, Some("找不到这段"))
            .await
            .is_err()
    );
    let memories = format!("{base}/memories");
    json_call(
        &app,
        &memories,
        json!({"action":"from_review","excerpt":"逐步增加写入的不同页数","task":proposed["task_id"],"revision":review["revision"]}),
    )
    .await;
    let candidates = json_call(&app, &memories, Value::Null).await;
    assert_eq!(candidates["pending"][0]["content"], feedback);
    assert_eq!(candidates["active"], json!([]));
    let decision = json!({"action":"accept","candidate":candidates["pending"][0]["candidate_id"],"original_conversation":true});
    json_call(&app, &memories, decision).await;
    let active = json_call(&app, &memories, Value::Null).await;
    assert_eq!(active["active"][0]["scope"]["conversation"], cid);
    let reference = &active["active"][0]["source_refs"][0];
    assert_eq!(reference["anchor"]["line"], 5);
    assert_eq!(reference["anchor"]["text"], "逐步增加写入的不同页数");
    assert_eq!(reference["sha256"], preview["review"]["sha256"]);
    assert_eq!(reference["task"], tid);
    for (conversation, expected) in [(Some(cid), 1), (Some("unrelated"), 0), (None, 0)] {
        assert_eq!(
            aip::services::memory::select_for_turn(&pool, person, None, conversation, feedback, 10)
                .await
                .unwrap()
                .len(),
            expected
        );
    }
    json_call(
        &app,
        &memories,
        json!({"action":"expire","memory":active["active"][0]["memory_id"]}),
    )
    .await;
    assert!(
        aip::services::memory::select_for_turn(&pool, person, None, Some(cid), feedback, 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[test]
fn narration_rejects_audio_and_unconfirmed_overrides() {
    let valid = json!({"sha256":"revision","plan":"digest","allow_remote":true});
    assert!(serde_json::from_value::<tasks::Narrate>(valid.clone()).is_ok());
    for name in ["audio", "file", "voice_id", "provider", "lines"] {
        let mut input = valid.clone();
        input[name] = json!("override");
        assert!(serde_json::from_value::<tasks::Narrate>(input).is_err());
    }
    assert!(serde_json::from_value::<tasks::Narrate>(json!({"sha256":"old"})).is_err());
}

#[tokio::test]
async fn task_controls_remain_available_during_person_lease() {
    let (root, app) = setup().await;
    let a = person(&app).await;
    let b = person(&app).await;
    let pool = aip::app::open_workspace(root.path()).await.unwrap();
    let steps = [app::task::StepSpec {
        kind: "review".into(),
        name: None,
        content: None,
    }];
    let pid = a.rsplit('/').next().unwrap();
    let tid = app::task::create(&pool, pid, "测试", "审核", &steps)
        .await
        .unwrap();
    let other = app::task::create(&pool, b.rsplit('/').next().unwrap(), "测试", "审核", &steps)
        .await
        .unwrap();
    sqlx::query("UPDATE tasks SET state='Running' WHERE task_id=?")
        .bind(&tid)
        .execute(&pool)
        .await
        .unwrap();
    let _maintenance = app::runtime_lock::shared(root.path()).unwrap();
    let _person = app::runtime_lock::reserve(root.path(), pid).unwrap();
    let path = format!("{a}/tasks/{tid}");
    call(
        &app,
        &format!("{path}/resume"),
        Some(b"{}".to_vec()),
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(
        json_call(
            &app,
            &format!("{b}/tasks/{other}/resume?background=true"),
            json!({})
        )
        .await["task"]["state"],
        "ReviewRequired"
    );
    for (operation, status) in [("pause", "Paused"), ("cancel", "Cancelled")] {
        assert_eq!(
            json_call(&app, &format!("{path}/{operation}"), json!({})).await["task"]["state"],
            status
        );
    }
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires host OS sandbox"]
async fn install_verified_text_prototype() {
    let (root, app) = setup().await;
    let base = person(&app).await;
    let pid = base.rsplit('/').next().unwrap();
    let url = format!("{base}/code");
    for (path,content) in [("main.py","def transform(text): return text.upper()"),("test_main.py","import unittest, main\nclass Case(unittest.TestCase):\n def test_upper(self): self.assertEqual(main.transform('ab'),'AB')")]{
    json_call(&app,&url,json!({"action":"write","project":"demo","path":path,"content":content})).await;
 }
    let digest = json_call(&app, &url, json!({"action":"snapshot","project":"demo"})).await
        ["snapshot"]
        .clone();
    let request = |action: &str| json!({"action":action,"project":"demo","confirm":digest,"description":"转为大写"});
    let install = request("install_text");
    call(
        &app,
        &url,
        Some(install.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(
        json_call(&app, &url, request("test")).await["tests"]["ok"],
        true
    );
    json_call(&app, &url, request("approve_source")).await;
    let registered = json_call(&app, &url, install.clone()).await;
    let id = registered["id"].as_str().unwrap();
    let pool = app::open_workspace(root.path()).await.unwrap();
    assert!(app::capability::ensure_person_loaded(&pool, pid, id)
        .await
        .is_err());
    app::capability::set_enabled(&pool, id, true).await.unwrap();
    app::capability::set_person(&pool, pid, id, true)
        .await
        .unwrap();
    let cap = app::capability::installed_by_id(&mut *pool.acquire().await.unwrap(), id)
        .await
        .unwrap()
        .unwrap();
    let task = tempfile::tempdir().unwrap();
    let response=app::capability::invoke(&cap,"text.transform",task.path(),json!({"capability":id,"protocol":1,"request_id":"test","operation":"text.transform","inputs":[],"output_dir":"out","options":{"text":"ab"}}),5,None).await.unwrap();
    assert!(response.ok);
    assert_eq!(
        std::fs::read_to_string(task.path().join("out/result.txt")).unwrap(),
        "AB"
    );
    call(
        &app,
        &url,
        Some(install.to_string().into_bytes()),
        StatusCode::CONFLICT,
    )
    .await;
    app::capability::uninstall(&pool, id).await.unwrap();
    assert_eq!(json_call(&app, &url, install).await["enabled"], false);
}

#[tokio::test]
async fn git_source_scope_and_sync() {
    let (root, app) = setup().await;
    let a = person(&app).await;
    let b = person(&app).await;
    let url = format!("{a}/sources");
    let repo = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        assert!(std::process::Command::new("git")
            .current_dir(repo.path())
            .args([
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.com",
                "-c",
                "commit.gpgsign=false"
            ])
            .args(args)
            .output()
            .unwrap()
            .status
            .success())
    };
    git(&["init"]);
    std::fs::write(repo.path().join("article.md"), "localOnly").unwrap();
    std::fs::write(repo.path().join("page.c"), "firstSymbol").unwrap();
    git(&["add", "."]);
    git(&["commit", "-m", "base"]);
    for (path, share) in [("article.md", false), ("page.c", true)] {
        json_call(
            &app,
            &url,
            json!({"action":"bind","repo":repo.path(),"path":path,"share":share}),
        )
        .await;
    }
    let pool = app::open_workspace(root.path()).await.unwrap();
    let pid = a.rsplit('/').next().unwrap();
    assert!(app::document::search(&pool, pid, "localOnly", 3)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        json_call(
            &app,
            &format!("{a}/documents/search"),
            json!({"query":"localOnly"})
        )
        .await
        .as_array()
        .unwrap()
        .len(),
        1
    );
    assert!(json_call(&app, &format!("{b}/sources"), Value::Null)
        .await
        .as_array()
        .unwrap()
        .is_empty());
    let items = json_call(&app, &url, Value::Null).await;
    let id = &items[1]["id"];
    let plan = json!({"tool":"knowledge.investigate","params":{"question":"定位代码与文章","queries":["firstSymbol","localOnly","unknownSymbol"]}});
    let response = call(
        &app,
        &format!("{a}/chat"),
        Some(
            json!({"model":"mock","message":plan.to_string()})
                .to_string()
                .into_bytes(),
        ),
        StatusCode::OK,
    )
    .await;
    let stream = String::from_utf8(response).unwrap();
    let cid = stream
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line.strip_prefix("data: ")?).ok())
        .find_map(|v| v["conversation"].as_str().map(str::to_owned))
        .unwrap();
    let work = json_call(&app, &format!("{a}/conversations/{cid}/work"), Value::Null).await;
    let calls = work["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 1, "{work}");
    let progress = &calls[0]["progress"];
    assert_eq!(progress["steps"][0]["hits"], 1, "{work}");
    assert_eq!(progress["steps"][1]["hits"], 0);
    assert_eq!(progress["steps"][2]["hits"], 0);
    assert!(progress.get("excerpts").is_none());
    let claims = format!("{a}/claims");
    let proposal = |key: &Value, quote: &str| json!({"model":"mock","message":json!({"tool":"knowledge.propose","params":{"statement":"待核对的判断","evidence":[{"source_id":key,"revision":1,"quote":quote,"relation":"supports"}]}}).to_string()});
    for (key, quote) in [
        (&items[0]["id"], "localOnly"),
        (id, "notPresent"),
        (id, "firstSymbol"),
    ] {
        call(
            &app,
            &format!("{a}/chat"),
            Some(proposal(key, quote).to_string().into_bytes()),
            StatusCode::OK,
        )
        .await;
    }
    let pending = json_call(&app, &claims, Value::Null).await;
    assert_eq!(pending.as_array().unwrap().len(), 1, "{pending}");
    assert_eq!(pending[0]["stale"], 0);
    assert_eq!(pending[0]["evidence"][0]["commit"], items[1]["head"]);
    assert_eq!(
        json_call(&app, &format!("{b}/claims"), Value::Null).await,
        json!([])
    );
    let sync = json!({"action":"sync","id":id});
    std::fs::write(repo.path().join("page.c"), "secondSymbol").unwrap();
    assert_eq!(json_call(&app, &url, sync.clone()).await[1]["revision"], 1);
    git(&["commit", "-am", "update"]);
    assert_eq!(json_call(&app, &url, sync.clone()).await[1]["revision"], 2);
    assert_eq!(json_call(&app, &url, sync).await[1]["revision"], 2);
    assert_eq!(
        app::document::search(&pool, pid, "secondSymbol", 3)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(json_call(&app, &claims, Value::Null).await[0]["stale"], 1);
    json_call(&app, &url, json!({"action":"revoke","id":id})).await;
    assert_eq!(json_call(&app, &claims, Value::Null).await, json!([]));
    assert!(app::document::search(&pool, pid, "secondSymbol", 3)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
#[ignore = "需要相邻 aiv 仓库的 release 构建"]
async fn library_to_real_aiv() {
    let (root, app) = setup().await;
    let base = person(&app).await;
    let pool = app::open_workspace(root.path()).await.unwrap();
    let cap = app::capability::load(&std::fs::canonicalize("../aiv").unwrap()).unwrap();
    app::capability::install(&pool, &cap).await.unwrap();
    app::capability::set_enabled(&pool, "aiv", true)
        .await
        .unwrap();
    for permission in ["input.read", "output.write"] {
        app::capability::grant_installed(&pool, "aiv", permission, "user")
            .await
            .unwrap();
    }
    app::capability::set_person(&pool, base.rsplit('/').next().unwrap(), "aiv", true)
        .await
        .unwrap();
    let docs = format!("{base}/documents");
    let url = format!("{base}/production-mode");
    assert_eq!(json_call(&app, &url, Value::Null).await["enabled"], false);
    json_call(&app, &url, json!({"enabled":true})).await;
    assert_eq!(json_call(&app, &url, Value::Null).await["enabled"], true);
    let line = "数据库服务启动后，可以先检查当前连接所使用的数据库名称。";
    json_call(
        &app,
        &docs,
        json!({"name":"query.md","content":format!("# 查询\n\n{line}")}),
    )
    .await;
    let rows = json_call(&app, &docs, Value::Null).await;
    let key = rows[0]["document_id"].as_str().unwrap();
    let body=format!("--b\r\nContent-Disposition: form-data; name=\"document\"\r\n\r\n{key}\r\n--b\r\nContent-Disposition: form-data; name=\"revision\"\r\n\r\n1\r\n--b--\r\n");
    let req = Request::builder()
        .uri(format!("{base}/tasks/production"))
        .method("POST")
        .header("host", HOST)
        .header("origin", format!("http://{HOST}"))
        .header("x-aif", "1")
        .header("content-type", "multipart/form-data; boundary=b")
        .body(Body::from(body))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let draft: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(draft["task_state"], "Completed", "{draft}");
    let tid = draft["task_id"].as_str().unwrap();
    let detail = json_call(&app, &format!("{base}/tasks/{tid}"), Value::Null).await;
    assert_eq!(detail["review"]["body"].as_str().unwrap().trim(), line);
    json_call(
        &app,
        &docs,
        json!({"name":"second.md","content":"# 测试文档\n另一份文档用于演示从会话制作视频。"}),
    )
    .await;
    let rows = json_call(&app, &docs, Value::Null).await;
    let doc = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["document_id"] != key)
        .unwrap();
    let pid = base.rsplit('/').next().unwrap();
    let resolved = app::production::resolve_video(
        &pool,
        root.path(),
        pid,
        "请把《测试文档》做成视频",
        "测试文档",
    )
    .await
    .unwrap();
    assert_eq!(resolved.document, doc["document_id"]);
    assert!(resolved.auto);
    for (input, title) in [
        ("不要把《测试文档》做成视频", "测试文档"),
        ("请把《测试文档》做成视频", "second.md"),
        ("把《测试文档》和《其他》做成视频", "测试文档"),
        ("介绍《测试文档》", "测试文档"),
    ] {
        assert!(
            app::production::resolve_video(&pool, root.path(), pid, input, title)
                .await
                .is_err()
        );
    }
    let body = json!({"model":"mock","message":"制作视频","video":{"document":doc["document_id"],"revision":1,"pipeline":"aiv:oral-video","auto":true}});
    let bytes = call(
        &app,
        &format!("{base}/chat"),
        Some(body.to_string().into_bytes()),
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
    let trace = json_call(
        &app,
        &format!("{base}/conversations/{cid}/work"),
        Value::Null,
    )
    .await;
    assert_eq!(trace["tasks"].as_array().unwrap().len(), 1, "{events:?}");
    assert_eq!(trace["tasks"][0]["state"], "Completed");
    assert_eq!(trace["calls"][0]["tool"], "production.create");
    assert!(!events.last().unwrap()["reply"]
        .as_str()
        .unwrap()
        .contains("视频已生成"));
}

#[tokio::test]
async fn auto_mode_persists_per_person_until_disabled() {
    let (root, app) = setup().await;
    let base = person(&app).await;
    let other = json_call(&app, "/api/people", json!({"name":"独立人物"})).await;
    let url = format!("{base}/production-mode");
    let id = base.rsplit('/').next().unwrap();
    json_call(&app, &url, json!({"enabled":true})).await;
    let pool = app::open_workspace(root.path()).await.unwrap();
    assert!(app::production::auto_mode(&pool, id).await.unwrap());
    assert!(
        !app::production::auto_mode(&pool, other["person_id"].as_str().unwrap())
            .await
            .unwrap()
    );
    json_call(&app, &url, json!({"enabled":false})).await;
    assert!(!app::production::auto_mode(&pool, id).await.unwrap());
}

#[tokio::test]
#[ignore = "需要相邻 AIE 仓库及 Node.js 20+"]
async fn combined_aie_chat_review_restart() {
    combined_flow(false).await
}

#[tokio::test]
#[ignore = "Requires a trusted local AIP replay workspace with cached narration"]
async fn cached_aie_video_delivery() {
    combined_flow(true).await
}

async fn combined_flow(replay: bool) {
    use aip::{ports::chat_model::*, services::conversation};
    struct Reply(String);
    #[async_trait::async_trait]
    impl ChatModel for Reply {
        async fn complete(
            &self,
            req: &ModelRequest,
            sink: &mut (dyn FnMut(String) + Send),
        ) -> std::result::Result<FinishReason, ModelError> {
            assert!(req
                .messages
                .iter()
                .any(|m| m.content.contains("interactive.preview")));
            sink(self.0.clone());
            Ok(FinishReason::Stop)
        }
        fn capabilities(&self) -> ModelCapabilities {
            ModelCapabilities {
                chat: true,
                streaming: true,
                tool_calls: false,
                context_window: 32768,
                multimodal_input: false,
            }
        }
    }
    let root = tempfile::tempdir().unwrap();
    if replay {
        let source = std::env::var("AIF_REPLAY_SOURCE").unwrap();
        assert!(std::process::Command::new("python3").args(["-c",r#"
import sqlite3,sys,shutil,pathlib
src,dst=map(pathlib.Path,sys.argv[1:])
db=sqlite3.connect(dst/'aip.sqlite')
sqlite3.connect((src/'aip.sqlite').resolve().as_uri()+'?mode=ro&immutable=1',uri=True).backup(db)
db.executescript("""
UPDATE model_profiles SET api_key='offline', credential_ref='';
CREATE TRIGGER offline_only BEFORE INSERT ON external_calls BEGIN SELECT RAISE(ABORT,'offline replay'); END;
""")
db.close()
for folder in ['objects','people','config']:
    shutil.copytree(src/folder,dst/folder)
"#,&source]).arg(root.path()).status().unwrap().success());
        app::open_workspace(root.path())
            .await
            .unwrap()
            .close()
            .await;
    }
    let app = router(root.path().into(), HOST.into()).await.unwrap();
    let pool = app::open_workspace(root.path()).await.unwrap();
    let base = if replay {
        let pid = app::person::resolve(&pool, "growdu")
            .await
            .unwrap()
            .person_id;
        format!("/api/people/{pid}")
    } else {
        person(&app).await
    };
    let pid = base.rsplit('/').next().unwrap();
    if !replay {
        let cap = app::capability::load(&std::fs::canonicalize("../aie").unwrap()).unwrap();
        app::capability::install(&pool, &cap).await.unwrap();
        app::capability::set_enabled(&pool, "aie", true)
            .await
            .unwrap();
        app::capability::set_person(&pool, pid, "aie", true)
            .await
            .unwrap();
    }
    let conv = conversation::create(&pool, pid, "mock", &app::chat::m0_policy_hash())
        .await
        .unwrap();
    let doc = std::fs::read_to_string("../aie/examples/narrated.json").unwrap();
    let reply = json!({"tool":"production.compose","params":{"title":"写时复制","body":"进程可以共享物理页，写入时再复制。","companion":{"capability":"aie","operation":"interactive.preview","text":doc}}});
    let adapter: Arc<dyn ChatModel> = Arc::new(Reply(reply.to_string()));
    let turn = app::chat::turn_with_video(
        root.path(),
        &pool,
        &adapter,
        "mock",
        &conv,
        "写一篇写时复制文章，设计互动实验并制作视频",
        &mut |_| {},
        None,
        None,
        None,
    )
    .await
    .unwrap();
    let path = format!("{base}/conversations/{}/work", conv.conversation_id);
    let trace = json_call(&app, &path, Value::Null).await;
    let plan = &trace["plans"][0];
    assert_eq!(plan["source_recorded"], 1, "{}", turn.reply);
    assert_eq!(plan["proposal_state"], "Planned", "{}", turn.reply);
    let uri = format!("{base}/tasks/{}", plan["proposal_task"].as_str().unwrap());
    let preview = json_call(&app, &format!("{uri}/resume"), json!({})).await;
    assert_eq!(preview["verified"], true, "{preview}");
    let review = &preview["review"];
    assert_eq!(review["body"], doc);
    let mode = json_call(&app, &format!("{base}/production-mode"), Value::Null).await;
    json_call(
        &app,
        &format!("{base}/production-mode"),
        json!({"enabled":true,"interactive":true,"service":mode["service"]}),
    )
    .await;
    let accepted = json_call(
        &app,
        &format!("{uri}/accept"),
        json!({"sha256":review["sha256"],"revision":review["revision"]}),
    )
    .await;
    assert_eq!(accepted["task"]["state"], "Completed");
    if replay {
        let id = accepted["continuation"]["task"]
            .as_str()
            .unwrap_or_else(|| panic!("{}", accepted["continuation"]));
        let child = format!("{base}/tasks/{id}");
        let result = json_call(&app, &child, Value::Null).await;
        assert_eq!(
            result["task"]["state"], "ReviewRequired",
            "{}",
            result["task"]["stop_reason"]
        );
        let accepted_video = json_call(&app, &format!("{child}/accept"), json!({})).await;
        assert_eq!(accepted_video["task"]["state"], "Completed");
        let video = result["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["kind"] == "video")
            .unwrap();
        let mp4 = call(
            &app,
            &format!(
                "{child}/artifacts/{}/{}",
                video["step"].as_str().unwrap(),
                video["index"]
            ),
            None,
            StatusCode::OK,
        )
        .await;
        assert_eq!(&mp4[4..8], b"ftyp");
        let sample = root.path().join("replay.mp4");
        std::fs::write(&sample, &mp4).unwrap();
        let probe = std::process::Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type",
                "-of",
                "csv=p=0",
            ])
            .arg(&sample)
            .output()
            .unwrap();
        assert!(probe.status.success());
        let tracks = String::from_utf8(probe.stdout).unwrap();
        assert!(
            tracks.lines().any(|line| line == "video")
                && tracks.lines().any(|line| line == "audio")
        );
        if let Some(out) = std::env::var_os("AIF_REPLAY_EXPORT") {
            std::fs::create_dir(&out).unwrap();
            std::fs::copy(sample, std::path::Path::new(&out).join("sample.mp4")).unwrap();
        }
    } else {
        assert_eq!(accepted["continuation"]["paused"], true);
        assert!(accepted["continuation"]["reason"]
            .as_str()
            .unwrap()
            .contains("渲染能力"));
    }
    let file = accepted["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["kind"] == "interactive_html")
        .unwrap();
    let download = format!(
        "{uri}/artifacts/{}/{}",
        file["step"].as_str().unwrap(),
        file["index"]
    );
    drop(app);
    pool.close().await;
    let restarted = router(root.path().into(), HOST.into()).await.unwrap();
    let trace = json_call(&restarted, &path, Value::Null).await;
    assert_eq!(trace["plans"][0]["proposal_review"], "accepted");
    assert_eq!(
        trace["plans"][0]["video_delivery_recorded"],
        i32::from(replay)
    );
    let html = call(&restarted, &download, None, StatusCode::OK).await;
    if replay {
        if let Some(out) = std::env::var_os("AIF_REPLAY_EXPORT") {
            std::fs::write(std::path::Path::new(&out).join("interactive.html"), &html).unwrap();
        }
    }
    assert!(String::from_utf8(html).unwrap().contains("<html"));
    assert_eq!(
        trace["tasks"].as_array().unwrap().len(),
        if replay { 2 } else { 1 }
    );
}
