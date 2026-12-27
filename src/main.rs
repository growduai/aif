use clap::Parser;
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
};

mod api;

#[derive(Parser)]
#[command(version, about = "AIF · 本机数字人工作台")]
struct Options {
    /// AIP 工作区。默认打开当前目录的既有工作区，否则使用用户数据目录。
    #[arg(long, env = "AIP_WORKSPACE")]
    workspace: Option<PathBuf>,
    /// 0 表示自动分配本机端口
    #[arg(long, default_value_t = 0)]
    port: u16,
    /// 绑定地址。0.0.0.0 允许局域网访问；服务没有登录鉴权，只应在可信网络开放。
    #[arg(long, default_value = "127.0.0.1")]
    host: IpAddr,
    /// 仅打印地址，不自动打开浏览器
    #[arg(long)]
    no_open: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let options = Options::parse();
    let root = match options.workspace.filter(|p| !p.as_os_str().is_empty()) {
        Some(p) => p,
        None => {
            let cwd = std::env::current_dir()?;
            if aip::core::workspace::db_path(&cwd).is_file() {
                cwd
            } else {
                dirs::data_local_dir()
                    .ok_or("请使用 --workspace 指定工作区")?
                    .join("aif/workspace")
            }
        }
    };
    let listener = tokio::net::TcpListener::bind((options.host, options.port)).await?;
    let bound = listener.local_addr()?;
    let app = api::router(root.clone(), bound).await?;
    // 绑定 0.0.0.0 时本机仍用 127.0.0.1 打开；部分浏览器拒绝访问 0.0.0.0。
    let local = if bound.ip().is_unspecified() {
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), bound.port())
    } else {
        bound
    };
    let url = format!("http://{local}/");
    // Windows canonicalize 返回 \\?\ 前缀的 verbatim 路径，终端显示时去掉。
    let shown = root.canonicalize()?.display().to_string();
    let shown = shown
        .strip_prefix(r"\\?\UNC\")
        .map(|p| format!(r"\\{p}"))
        .unwrap_or_else(|| shown.strip_prefix(r"\\?\").unwrap_or(&shown).to_string());
    println!("AIF · {shown}\n{url}");
    if bound.ip().is_unspecified() {
        println!(
            "局域网：http://<本机 IP>:{}/（无登录鉴权，仅在可信网络开放）",
            bound.port()
        );
    }
    println!("按 Ctrl+C 退出");
    if !options.no_open && webbrowser::open(&url).is_err() {
        eprintln!("请手动打开上方地址。");
    }
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
