fn main() {
    println!("cargo:rerun-if-changed=web/dist");
    if !std::path::Path::new("web/dist/index.html").is_file() {
        panic!("请先执行 npm --prefix web ci && npm --prefix web run build");
    }
}
