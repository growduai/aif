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
- 模型回复支持 Markdown（标题、列表、表格、代码块）。脚本、内嵌框架、内联样式和外链图片会被移除，外链图片显示为文字说明，链接在新窗口打开。数学公式不渲染。
- 每位数字人的「能力」页决定它加载哪些能力：对话和人格是基本能力，文档、记忆、示范学习、素材工作室、口播、制作流程、素材包导出可以按需卸下；工作区安装的外部能力（aid、aik、aiv、aiu）也在这里加载给这位数字人，未加载的能力不会出现在任务和制作入口里。
- 顶部「能力管理」查看已安装能力（例如 aik、aiv）的版本、来源、入口和权限，可逐项授权或撤销、启停、卸载。安装能力可以在「能力管理」上传能力目录打成的 ZIP，或在终端执行 `aip capability install <目录>`。标准包的 extensions 目录下每个子目录可直接压缩上传。授权即允许能力进程读写工作区，请只安装可信能力。
- 「素材」支持登记图片、音频、视频，不等于绑定、训练或生成媒体。「制作」页是素材工作室：按声音、形象、品牌名、标识、片头、片尾的顺序预览并确认候选，可导入本地文件、选回历史候选，六项都有效后保存人物提交。替换上游素材后，引用它的环节需要重新确认。远程生成、片头片尾合成仍在 CLI 中执行。安装并启用 aiv 后，可在「制作记录」中选一篇 .md 或 .txt 新建制作：aiv 据此生成口播稿并进入审核，接受后点「继续」依次推进到配音、分镜和渲染，每一步仍由人工确认；配音候选的生成仍在 CLI 中执行。安装 aid 后可在「制作」页直接新建图文任务：选一篇文档和图片，生成图文包与预览并进入审核。审核通过后可对产物做分发前检查，得到一份只读的检查报告，不会上传或发布。页面下方的任务列表可点开详情，查看步骤与校验结果，审阅口播稿并退回、修订或接受，也可暂停或取消任务。「版本」可保存当前分支快照、查看最近 50 条首父记录并导出最新已保存的 `.aip`。交换包不是完整工作区备份。请只导入可信包；同 ID 导入创建新副本。上传限制为单文件 32 MiB，导入包声明的解压总量最多 128 MiB。

## 源码构建

将 `aif` 和 `aip` 两仓置于同一父目录。使用 Rust 1.89+、系统 C 编译工具链、Node.js 22 LTS 和 npm。以下命令在 `aif` 根目录执行：

```sh
npm --prefix web ci
npm --prefix web run build
cargo build --release --locked
./target/release/aif --workspace ./target/demo
```

Windows 使用 `target\release\aif.exe`。修改 Web 代码后需重新执行前端构建和 Cargo 构建。分发只需复制 `target/release/aif` 或 `aif.exe`。Linux x86_64 与 Windows x86_64 已通过下述自动检查和浏览器验收；macOS 需分别原生构建并执行下述验证，不提供已验证安装包。

Windows 需要 Rust MSVC 工具链加 Visual Studio Build Tools（含 `link.exe`），或 `x86_64-pc-windows-gnu` 工具链加 MinGW-w64 GCC（例如 w64devkit）。没有 `link.exe` 时可用 `rustup default stable-x86_64-pc-windows-gnu` 并把 GCC 的 `bin` 目录放到 PATH 前面。工作区写锁在 Windows 使用 `LockFileEx`，进程退出自动释放。

```sh
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
```

详细边界、接口及浏览器验收步骤见 [设计文档](docs/design.md)。
