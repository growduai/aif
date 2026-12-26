use super::*;
use axum::{body::Bytes, extract::Query};
use std::io::{Cursor, Read};

fn io_error(_: std::io::Error) -> Error {
    Error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "临时文件操作失败，请检查磁盘空间。".into(),
    )
}

#[derive(Deserialize)]
pub(super) struct Upload {
    name: String,
}

pub(super) async fn asset(
    State(ws): State<Shared>,
    Path((id, ext)): Path<(String, String)>,
    Query(upload): Query<Upload>,
    body: Bytes,
) -> Data {
    if body.is_empty()
        || !matches!(
            ext.as_str(),
            "png"
                | "jpg"
                | "jpeg"
                | "webp"
                | "gif"
                | "wav"
                | "mp3"
                | "flac"
                | "m4a"
                | "ogg"
                | "mp4"
                | "mov"
                | "webm"
                | "mkv"
        )
    {
        return Err(invalid("请选择非空的图片、音频或视频文件。"));
    }
    let name = text(&upload.name, 255)?;
    let dir = tempfile::tempdir().map_err(io_error)?;
    let file = dir.path().join(format!("upload.{ext}"));
    tokio::fs::write(&file, body).await.map_err(io_error)?;
    let _guard = ws.lock()?;
    ws.person(&id).await?;
    let added = app::asset::add(&ws.pool, &ws.root, &id, &file, None, None, Some(name)).await?;
    Ok(Json(json!({"registered":added.registered})))
}

pub(super) async fn export(State(ws): State<Shared>, Path(id): Path<String>) -> Result<Response> {
    let _guard = ws.lock()?;
    let p = ws.person(&id).await?;
    if timeline::head(&ws.pool, &id, &p.current_branch)
        .await?
        .is_none()
    {
        return Err(invalid("请先保存一个版本。"));
    }
    let dir = tempfile::tempdir().map_err(io_error)?;
    let file = dir.path().join("person.aip");
    app::exchange::export(&ws.pool, &ws.root, &id, &file).await?;
    let bytes = tokio::fs::read(file).await.map_err(io_error)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=person.aip",
            ),
        ],
        bytes,
    )
        .into_response())
}

// AIF accepts only portable IDs and bounded single-person exchange packages.
// AIP itself owns the format/version, object hashes, restore and conflict rules.
fn check_package(bytes: &[u8]) -> Result<()> {
    const MAX: u64 = 128 * 1024 * 1024;
    let bad = || invalid("不是支持的 AIP 人物包，或解压大小超过 128 MiB。");
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| bad())?;
    if zip.len() > 10000 {
        return Err(bad());
    }
    let mut remaining = MAX;
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i).map_err(|_| bad())?;
        remaining = remaining.checked_sub(file.size()).ok_or_else(bad)?;
    }
    let mut manifest = Vec::new();
    zip.by_name("aip.json")
        .map_err(|_| bad())?
        .take(2 * 1024 * 1024)
        .read_to_end(&mut manifest)
        .map_err(|_| bad())?;
    let m: app::exchange::Manifest = serde_json::from_slice(&manifest).map_err(|_| bad())?;
    if !safe_id(&m.person_id) || m.entries.len() > 10000 {
        return Err(bad());
    }
    let mut names = std::collections::HashSet::new();
    for entry in &m.entries {
        let parts: Vec<_> = entry.path.split('/').collect();
        if parts.len() != 3
            || parts[0] != "person"
            || !safe_id(parts[1])
            || !safe_id(parts[2])
            || !names.insert(&entry.path)
        {
            return Err(bad());
        }
        if zip.by_name(&entry.path).map_err(|_| bad())?.size() != entry.size {
            return Err(bad());
        }
        zip.by_name(&format!("{}.meta.json", entry.path))
            .map_err(|_| bad())?;
    }
    Ok(())
}

pub(super) async fn import(State(ws): State<Shared>, body: Bytes) -> Data {
    check_package(&body)?;
    let dir = tempfile::tempdir().map_err(io_error)?;
    let file = dir.path().join("person.aip");
    tokio::fs::write(&file, body).await.map_err(io_error)?;
    let _guard = ws.lock()?;
    let (id, _) = app::exchange::import(&ws.pool, &ws.root, &file)
        .await
        .map_err(|_| invalid("导入未完成，请检查人物包并刷新核对工作区。"))?;
    Ok(Json(json!({"person_id":id})))
}
