# AIF · 数字人工作台

AIP 的单机 Web 界面。一个原生程序启动本地服务并打开浏览器，Vue 资源随程序分发。运行时不需要 Python、Node.js、AIP CLI 或独立数据库服务。

## 使用

在终端运行 `aif`（Windows 为 `aif.exe`）。也可以指定工作区和端口：

```sh
aif --workspace ./my-people --port 39001 --no-open
```

打开终端输出的 `http://127.0.0.1:端口/`，Ctrl+C 退出。不指定端口时由系统分配；`--no-open` 禁用自动打开浏览器。只供可信单用户本机使用，勿暴露到网络。

- 工作区按 `--workspace` → `AIP_WORKSPACE` → 当前目录中既有的 AIP 工作区 → 系统本地数据目录下的 `aif/workspace` 选择。Linux 默认通常为 `~/.local/share/aif/workspace`。不存在或为空则自动初始化；不会接管非空的普通目录。打开既有工作区时 AIP 会应用迁移，请先备份重要数据。
- 在「我的数字人」新建人物，或选择示例预填名字与简介。示例不会自动创建数据。简介仅供辨认；在「人格」页发布内容后才进入对话上下文。
- 未配置模型时可用**离线回声**验证操作，它只重复输入。要获得智能回复，在「模型设置」中添加已运行的 Ollama 服务或 OpenAI 兼容端点，再新建对话并选择配置。配置只新增、不覆盖。模型服务及模型权重不随程序分发。
- AIP 可能在工作区中明文存储模型密钥，请保护该目录及备份。远程模型会收到对话和相关上下文；本机 Web 服务不等于离线推理。切换对话前确认所选模型。
- 「素材」支持登记图片、音频、视频，不等于绑定、训练或生成媒体。「版本」可保存当前分支快照、查看最近 50 条首父记录并导出最新已保存的 `.aip`。交换包不是完整工作区备份。请只导入可信包；同 ID 导入创建新副本。上传限制为单文件 32 MiB，导入包声明的解压总量最多 128 MiB。

## 源码构建

将 `aif` 和 `aip` 两仓置于同一父目录。使用当前 Rust stable（Windows 文件锁需 Rust 1.89+）、系统 C 编译工具链、Node.js 22 LTS 和 npm。以下命令在 `aif` 根目录执行：

```sh
npm --prefix web ci
npm --prefix web run build
cargo build --release --locked
./target/release/aif --workspace ./target/demo
```

Windows 使用 `target\release\aif.exe`。修改 Web 代码后需重新执行前端构建和 Cargo 构建。分发只需复制 `target/release/aif` 或 `aif.exe`。目前仅在 Linux x86_64 做过运行验证；macOS 和 Windows 需分别原生构建并执行下述验证，不提供已验证安装包。

```sh
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
```

详细边界、接口及浏览器验收步骤见 [设计文档](docs/design.md)。
