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
