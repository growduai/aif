//! 能力管理：只暴露 aip 已有的安装、启停、授权、撤销和卸载用例。
//! 安装需要本机目录，只能在 CLI 执行；页面展示清单、来源、权限差异和缺失项。
use super::*;
use axum::{body::Bytes, extract::Multipart};

fn cap_error(e: AipError) -> Error {
    match e {
        AipError::ConfigMissing(s) => Error(StatusCode::NOT_FOUND, s),
        AipError::Conflict(s) => Error(StatusCode::CONFLICT, s),
        AipError::PolicyDenied(s) | AipError::Usage(s) => Error(StatusCode::BAD_REQUEST, s),
        other => other.into(),
    }
}
fn target(id: &str) -> Result<&str> {
    if !safe_id(id) {
        return Err(missing());
    }
    Ok(id)
}
fn permission(s: &str) -> Result<&str> {
    if s.is_empty()
        || s.len() > 64
        || !s
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_'))
    {
        return Err(invalid("权限名无效。"));
    }
    Ok(s)
}
async fn list(ws: &Workspace) -> Result<Value> {
    Ok(json!(app::capability::report(&ws.pool).await?))
}

pub(super) async fn get(State(ws): State<Shared>) -> Data {
    Ok(Json(list(&ws).await?))
}

#[derive(Deserialize)]
pub(super) struct Enabled {
    enabled: bool,
}
pub(super) async fn set_enabled(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Enabled>,
) -> Data {
    let _guard = ws.lock()?;
    app::capability::set_enabled(&ws.pool, target(&id)?, input.enabled)
        .await
        .map_err(cap_error)?;
    Ok(Json(list(&ws).await?))
}

#[derive(Deserialize)]
pub(super) struct Grant {
    permission: String,
}
pub(super) async fn grant(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Grant>,
) -> Data {
    let _guard = ws.lock()?;
    app::capability::grant_installed(
        &ws.pool,
        target(&id)?,
        permission(&input.permission)?,
        "user",
    )
    .await
    .map_err(cap_error)?;
    Ok(Json(list(&ws).await?))
}
pub(super) async fn revoke(
    State(ws): State<Shared>,
    Path(id): Path<String>,
    Json(input): Json<Grant>,
) -> Data {
    let _guard = ws.lock()?;
    app::capability::revoke(&ws.pool, target(&id)?, permission(&input.permission)?)
        .await
        .map_err(cap_error)?;
    Ok(Json(list(&ws).await?))
}
pub(super) async fn uninstall(State(ws): State<Shared>, Path(id): Path<String>) -> Data {
    let _guard = ws.lock()?;
    app::capability::uninstall(&ws.pool, target(&id)?)
        .await
        .map_err(cap_error)?;
    Ok(Json(list(&ws).await?))
}

const MAX_ZIP: usize = 64 * 1024 * 1024;
const MAX_UNPACKED: usize = 256 * 1024 * 1024;
const MAX_ENTRIES: usize = 5000;

fn io_error(_: std::io::Error) -> Error {
    Error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "文件读写失败，请检查磁盘空间和权限。".into(),
    )
}

/// 把 ZIP 解到目标目录：拒绝绝对路径、`..`、符号链接和超限内容。
/// 压缩包若只有一个顶层目录，解包时去掉这一层，使目标目录直接包含 capability.toml。
fn unpack(bytes: &[u8], target: &std::path::Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| invalid("不是有效的 ZIP 文件。"))?;
    if archive.len() > MAX_ENTRIES {
        return Err(invalid("压缩包内文件过多。"));
    }
    // 第一遍只做校验与统计：路径、链接、体积、顶层目录形态。
    let mut total = 0usize;
    let mut top: Option<String> = None;
    let mut multi_top = false;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|_| invalid("压缩包损坏。"))?;
        let name = entry.name().replace('\\', "/");
        if name.starts_with('/') || name.contains(':') || name.split('/').any(|p| p == "..") {
            return Err(invalid("压缩包含有越界路径。"));
        }
        if entry.is_dir() {
            continue;
        }
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err(invalid("压缩包不能包含符号链接。"));
        }
        let root_name = name.split('/').next().unwrap_or("").to_string();
        match &top {
            Some(t) if *t == root_name => {}
            Some(_) => multi_top = true,
            None => top = Some(root_name),
        }
        total += entry.size() as usize;
        if total > MAX_UNPACKED {
            return Err(invalid("解压后超过 256 MiB。"));
        }
    }
    let strip = (!multi_top)
        .then(|| top.clone().unwrap_or_default())
        .filter(|t| !t.is_empty());
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| invalid("压缩包损坏。"))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let rel = match (&strip, name.split_once('/')) {
            (Some(_), Some((_, rest))) => rest.to_string(),
            (Some(_), None) => continue,
            (None, _) => name.clone(),
        };
        let path = target.join(rel.trim_end_matches('/'));
        if !path.starts_with(target) {
            return Err(invalid("压缩包含有越界路径。"));
        }
        std::fs::create_dir_all(path.parent().unwrap()).map_err(io_error)?;
        let mut file = std::fs::File::create(&path).map_err(io_error)?;
        std::io::copy(&mut entry, &mut file).map_err(io_error)?;
        #[cfg(unix)]
        if entry.unix_mode().is_some_and(|mode| mode & 0o100 != 0) {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o700))
                .map_err(io_error)?;
        }
    }
    Ok(())
}

/// multipart：`package`（能力目录打成的 ZIP）。解到工作区 extensions/<id> 后按清单登记，默认禁用。
pub(super) async fn install(State(ws): State<Shared>, mut multipart: Multipart) -> Data {
    let mut package: Option<Bytes> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| invalid("上传内容不完整。"))?
    {
        if field.name() == Some("package") {
            package = Some(
                field
                    .bytes()
                    .await
                    .map_err(|_| invalid("上传内容不完整。"))?,
            );
        }
    }
    let bytes = package
        .filter(|b| !b.is_empty() && b.len() <= MAX_ZIP)
        .ok_or_else(|| invalid("请选择不超过 64 MiB 的 ZIP 包。"))?;
    let staging = tempfile::tempdir().map_err(|_| {
        Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "临时目录创建失败。".into(),
        )
    })?;
    let unpacked = staging.path().join("cap");
    std::fs::create_dir_all(&unpacked).map_err(io_error)?;
    unpack(&bytes, &unpacked)?;
    // 清单要么在压缩包根，要么在唯一的一级子目录里。
    let mut candidate = app::capability::load(&unpacked);
    if candidate.is_err() {
        let mut found = Err(AipError::Usage("压缩包里没有找到 capability.toml".into()));
        for entry in std::fs::read_dir(&unpacked).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            if entry.path().is_dir() {
                found = app::capability::load(&entry.path());
                if found.is_ok() {
                    break;
                }
            }
        }
        candidate = found;
    }
    let candidate = candidate.map_err(cap_error)?;
    let id = candidate.manifest.id.clone();
    if !safe_id(&id) {
        return Err(invalid("能力 ID 无效。"));
    }
    let _guard = ws.lock()?;
    let target = ws.root.join("extensions").join(&id);
    if target.exists() {
        return Err(Error(
            StatusCode::CONFLICT,
            format!("extensions/{id} 已存在，请先卸载再安装。"),
        ));
    }
    std::fs::create_dir_all(ws.root.join("extensions")).map_err(io_error)?;
    // 从暂存目录搬到工作区：跨卷时 rename 失败就复制，之后再按清单复核一次。
    if std::fs::rename(&unpacked, &target).is_err() {
        copy_dir(&unpacked, &target)?;
    }
    let installed = app::capability::load(&target).map_err(cap_error)?;
    app::capability::install(&ws.pool, &installed)
        .await
        .map_err(cap_error)?;
    Ok(Json(json!(app::capability::report(&ws.pool).await?)))
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> std::result::Result<(), Error> {
    std::fs::create_dir_all(to).map_err(io_error)?;
    for entry in std::fs::read_dir(from).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target).map_err(io_error)?;
        }
    }
    Ok(())
}

/// 内置能力目录：与外部能力一样可在管理页展开查看详细说明。
async fn builtins() -> Result<Value> {
    Ok(json!(app::catalog::BUILTINS))
}
pub(super) async fn builtins_get() -> Data {
    Ok(Json(builtins().await?))
}
