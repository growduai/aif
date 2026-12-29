# AIF 单机 Web 设计 · 0.1

## 目标与界面

一个工作区、一个本地用户。对话是入口，设定与素材不作为必填流程。首页顶部标明本机工作区和模型设置；空状态提供插画、创建和示例，已有数据时提供搜索、人物卡片、会话数与最近时间。名字不是主键，同名人物显示 ID 尾号。插画由名字确定，只作界面占位，不代表已绑定的人物形象。

「能力市场」页分三个标签。**市场**：AIP 系列能力与自制 / 第三方能力的卡片，可展开看说明、操作与已登记入口；未安装可「从本机目录安装」或用顶部「从 ZIP 安装」，已安装可「管理」或「试运行」（需已启用且全部授权）。**已安装**：，每项可点开：外部能力显示清单自述、逐项操作与权限说明（授权时弹窗附该权限的说明）、已加载的数字人、来源目录、入口、README；内置能力显示做什么、输入输出、在哪里用和相关能力。折叠状态只显示名称、版本、启停和一句话简介；逐项授权或撤销、启用或禁用、卸载都在展开区完成。**自己制作**：协议说明、七步指南与脚手架表单（ID、名称、语言、操作、权限、说明）→ 下载 ZIP，自测后回到市场安装。

试运行面板按所选操作预填请求 JSON，显示响应与产物下载；发布类操作需勾选确认并填写意图 ID 与幂等键。安装可以上传能力目录的 ZIP（解到工作区 extensions），也可以在 CLI 指定目录。安装在工作区，加载在人物：新人物默认加载全部内置能力、不加载外部能力；升级前已安装的能力对已有人物视为已加载。「制作」页的图文任务、制作表单只在该人物加载了对应能力时出现。目录被移动、清单被修改或平台不匹配时，页面显示缺失项并禁用操作，只保留卸载。

「制作」页下方的任务列表可点开详情，查看步骤、校验结果和口播稿，并按服务端给出的动作退回、修订、接受、暂停、继续或取消；任务停在待人工处理时，可在待执行步骤上「补填证据」（必须提供 JSON 证据）或「允许重试」（需确认未产生副作用），再继续执行；图文任务和 AIV 制作可在页面创建，其他任务的创建仍在 CLI。{nl}{nl}人物页首项是「构成」：五张卡片对应人格、声音、图像、视频、能力，按已发布人格、工作室各步 valid 和已加载能力计算完成度，并给出下一步。创建对话框第一步是人格，写了即发布。其后是对话、人格、素材、制作、能力、版本。宽屏对话使用左侧历史、右侧消息；窄屏改用会话选择器。发送键为 Enter，Shift+Enter 换行，中文输入法组词期间不发送。模型回复按 Markdown 渲染：`web/src/render.ts` 用 marked 转换后经 DOMPurify 清理，禁止脚本、样式、表单、内嵌框架和 svg，链接只放行 http(s) 与相对地址并统一 `rel="noopener noreferrer nofollow"`，图片只放行相对地址与 `data:image/`，外链图片替换为文字说明。页面 CSP 仍作为第二道防线。流式输出时每次增量都重新渲染整段。数学公式不渲染，保持原文。人格编辑不自动发布，离开人物页会丢弃未发布文本；发布不等于创建人物快照。

## 代码边界

```text
Vue 3 / TypeScript ──同源 HTTP + POST SSE── Axum (127.0.0.1)
                                              │ Rust 函数调用
                                       aip (../aip Library)
                                              │
                                    工作区 / 对象 / 模型服务
```

- `web/src/App.vue` 管理入口、人物列表和设置，`Studio.vue` 管理当前人物，`api.ts` 处理类型、文件与流。Vite 构建到 `web/dist`；`build.rs` 跟踪构建输出，`include_dir!` 内嵌静态文件。无 CDN 和前端运行时服务。
- `src/main.rs` 选择工作区、绑定本机随机端口、尝试唤起浏览器。`src/api.rs` 通过 `app::workspace::init`、`app::open_workspace` 获取库提供的连接池。SQLx 只用于传递库要求的池类型，AIF 不写 SQL、不创建迁移，不使用命令行桥接。
- `src/api/chat.rs` 调用 AIP 的模型适配器、会话服务和 `app::chat::chat_turn`。新会话默认选择人物绑定的配置或 mock，用户可显式选择。续聊固定会话所属人物和模型；不按显示名解析。单次模型调用最长 180 秒，超时交给 AIP 处理，不自动重试。
- `src/api/studio.rs` 是 CLI `aip presentation studio` 和向导的 Web 入口，每个写操作都直接调用 `app::studio::run` 的同一个 `Action`，不在 Web 层复制确认、引用校验或保存逻辑。候选内容只按对象哈希读取。制作记录和任务列表只读。不接受服务器文件路径。文件经进程私有临时目录交给库。素材原名仅作为备注；持久数据由 AIP 对象库保存。人物包检查体积、目录结构和 ID 后由 `app::exchange` 校验、导入或导出。导出的是分支头，不包含未提交内容、对话、密钥或独立登记素材。导入不等同于完整历史还原。

- `src/api/tasks.rs` 的图文任务直接调用 `app::adapt::create_article_task`：库负责声明输入摘要、暂存文件、调用 aid 和审核门，AIF 只收集用户选择的文件。产物只按任务步骤登记的路径读取并复核摘要。
- `src/api/production.rs` 直接调用 `app::production` 的 create 与 resume，与 CLI `aip production create/resume` 同一套步骤、审核门和回执：页面只收集来源文件（.md/.txt，8 MiB 内，保留原文件名）并传入标题和字数上限；阶段顺序、阶段标题与「还缺什么」由能力清单的 `pipelines` 声明给出，页面照着显示，不在自己的代码里写死阶段名。resume 返回制作记录、`pending`（现在等人做的事：缺材料或停在审核门）与最需要人工处理的任务。是否可新建以能力报告为准（声明了流水线的能力已安装、启用、无缺失项并授予全部声明权限），不在 Web 层重复判断。配音候选生成和成片导出仍在 CLI。
- `src/api/tasks.rs` 调用 `app::task` 的 show、pause、cancel、accept_checked 和 `app::script_review::review`。页面只渲染 `actions` 里列出的按钮，动作后返回同一份详情，状态变化以服务端为准。{nl}- `src/api/capabilities.rs` 直接调用 `app::capability` 的启停、授权、撤销、卸载和只读报告 `report`。报告由库逐项容错生成，AIF 不写 SQL。
- `src/api/files.rs` 只接收用户选择的字节，不接受服务器文件路径。文件经进程私有临时目录交给库。素材原名仅作为备注；持久数据由 AIP 对象库保存。人物包检查体积、目录结构和 ID 后由 `app::exchange` 校验、导入或导出。导出的是分支头，不包含未提交内容、对话、密钥或独立登记素材。导入不等同于完整历史还原。

## 本机 API

所有 API 都要求 `X-AIF: 1`、精确 Host，写操作还要求同源 Origin；不开放 CORS。前端和 API 均禁止缓存。模型配置列表只返回配置名、供应商和模型名；不向浏览器返回密钥、服务地址、供应商原始错误或内部工具消息。这些检查不防御本机其他进程，本服务不是多用户安全边界。

| 方法 | `/api/` 下的路径 | 用途 |
|---|---|---|
| GET | `home` | 人物、活动会话、可选模型与工作区名称 |
| POST | `people`、`models`、`import` | 新建人物、新增模型、导入 `.aip` 字节流 |
| GET | `people/{id}` | 当前发布人格、素材、版本和默认模型 |
| GET | `people/{id}/messages/{cid}` | 校验归属后读取对话 |
| POST | `people/{id}/chat` | 发送 `{message,model,conversation}`，新会话传 `null` |
| POST | `people/{id}/persona` | `{content,base}` 发布人格；基线过期返回 409 |
| POST | `people/{id}/assets/{ext}?name=...` | 登记单个媒体文件，重复内容复用已有记录 |
| POST | `people/{id}/commits`、`people/{id}/export` | 保存 `{message}` 快照、下载最新已保存版本 |
| GET | `people/{id}/studio` | 六个环节的当前候选、是否已确认且仍有效、历史候选、可用媒体配置 |
| GET | `people/{id}/studio/{role}/preview?candidate=` | 按要求带 `X-AIF` 头读取候选字节，前端用 blob 展示 |
| POST | `people/{id}/studio/import` | multipart：`recipe` JSON（role/provider/model/prompt/voice_id）+ `file`，单文件最大 64 MiB，不调用供应商 |
| POST | `people/{id}/studio/select`、`people/{id}/studio/confirm` | `{role,candidate}` 选回历史候选或确认当前候选 |
| POST | `people/{id}/studio/save` | `{message}` 六项有效后保存人物提交 |
| GET | `people/{id}/productions`、`people/{id}/tasks` | 制作记录与任务列表 |
| GET | `people/{id}/tasks/{tid}` | 任务步骤、校验结果、口播稿审阅版本和服务端算出的允许动作 `actions`（Paused 给 `resume`；NeedsHuman/ReviewRequired 且有可回填步骤时给 `resolve`） |{nl}| POST | `people/{id}/tasks/{tid}/pause`、`cancel` | 运行中暂停；非终态取消 |
| POST | `people/{id}/tasks/{tid}/resume` | 继续已暂停的任务（与 CLI `aip task resume` 相同用例），返回运行后的任务详情 |
| POST | `people/{id}/tasks/{tid}/resolve` | `{step, confirm: true, output_refs: {…}}` 人工核实后回填证据，或 `{step, reset: true}` 核实无副作用后允许重试；仅 NeedsHuman/ReviewRequired，confirm 与 reset 二选一；回填后任务转 Paused |{nl}| POST | `people/{id}/tasks/{tid}/accept` | 口播任务传 `{sha256}` 且必须等于当前待审稿；无口播稿的审核任务传 `{{}}` |{nl}| POST | `people/{id}/tasks/{tid}/return`、`revise` | `{{note}}` 退回待审稿；`{{body}}` 在退回后保存新一版待审稿 |{nl}| GET | `operations` | 已登记操作（能力、输入形态、平台、外部影响、是否审核）与本工作区是否可用 |
| POST | `people/{id}/tasks/article` | multipart：`platform`、可选 `title`、多个 `file`；一篇 .md/.txt 加最多 20 张图，单文件 32 MiB，合计 128 MiB。保留原文件名 |
| POST | `people/{id}/tasks/production` | multipart：可选 `title`（200 字内）、可选 `max_chars`（1–10000，默认 20）、恰好一个 `file`（.md/.txt，UTF-8，8 MiB 内）。按能力声明的流水线创建制作记录并推进到第一个人工门，返回 `production_id`、`pipeline`、`stage`、`task_id`、`task_state`、`stages`（阶段列表：名称、标题、状态、任务 id、还缺什么）与 `source_name`；工作区没有可用流水线或该能力未启用返回 404，同一来源已有进行中的制作返回 409 |
| POST | `people/{id}/productions/{pid}/resume` | `{subtitle_chars?, max_chars?}`：推进一个阶段（跳过已完成的阶段），返回 `resume`（库的结果）、`production`（制作记录）、`pending`（现在等人做的事：`material` 缺上游材料或 `review` 停在审核门，含阶段名、标题、任务 id、缺项）与 `open_task`（待人工处理的任务 ID，可空） |
| POST | `people/{id}/tasks/check` | `{source,step,index,platform,account,visibility,title?}`：从已完成任务的登记产物创建只读的分发检查任务，产物按摘要复核后暂存 |
| GET | `people/{id}/tasks/{tid}/artifacts/{step}/{index}` | 按能力响应登记的路径与摘要复核后返回产物；预览以严格 CSP 和 sandbox 返回，其他类型作为下载 |
| POST | `capabilities/install` | multipart `package`（能力目录 ZIP，≤64 MiB，解压 ≤256 MiB，≤5000 项）。拒绝绝对路径、`..` 与符号链接；解到工作区 `extensions/<清单 id>`，已存在返回 409；按清单登记，默认禁用 |
| GET | `capabilities` | 已安装能力的版本、来源、入口、操作、权限、已授权项和缺失项；另有清单 `[meta]` 的名称、简介、详细说明、逐项操作 / 权限说明（缺省时用 AIP 对通用操作与权限的说明补齐）、根目录 README 前 32k 字符、已加载该能力的人物 |
| GET | `capabilities/builtins` | 内置能力目录：id、标题、简介、详细说明（Markdown）、是否基本能力 |
| GET | `capabilities/market` | 市场条目：工作区能看到的扩展目录里声明的能力（未安装）与已安装的能力；文案与提供方都取自各能力自己的清单；每项带安装 / 启用 / 可用状态、操作、已登记操作、问题与已加载人物 |
| GET | `capabilities/guide` | `{protocol, steps}`：协议 v1 说明与「自己制作能力」的步骤（Markdown） |
| POST | `capabilities/scaffold` | 脚手架规格 `{id, name, summary, description, language, operations{op:desc}, permissions[]}` → ZIP（`<id>/capability.toml` 在根） |
| POST | `capabilities/install-dir` | `{path}`：从本机目录安装（只登记路径，不复制文件）；已安装则 409 |
| POST | `capabilities/try` | `{capability, request, confirm?}`：试运行。在 `staging/trials/<id>` 建任务目录并准备 `in/sample.md`（请求里用 `sha256: "$sample"` 引用），补齐 protocol / capability / request_id / output_dir，经 `ensure_authorized` 后调用；登记为 publish 的操作需 `confirm`，账号类操作按 `options.platform/account` 注入凭据；`inputs` 只允许 `in/` 下文件 |
| GET | `capabilities/trials/{trial}/files/{name}` | 下载试运行产物（限该 trial 的 `out/` 内） |
| POST | `capabilities/{id}/enabled`、`capabilities/{id}/uninstall` | `{enabled}` 启停；卸载并清除授权记录 |
| GET | `people/{id}/capabilities` | 该数字人的能力清单：九项内置能力（对话、人格为基本能力）与工作区已安装的外部能力，各自是否已加载；每项带 `details`（Markdown 详细说明），页面点名称展开 |
| POST | `people/{id}/capabilities/{cap}` | `{enabled}` 加载或卸下。内置能力卸下后对应入口在库层拒绝（`PolicyDenied`）；外部能力需先在工作区安装并启用 |
| POST | `capabilities/{id}/grant`、`capabilities/{id}/revoke` | `{permission}` 只能授予清单声明的权限 |

写操作持有 AIP 工作区锁；竞争立即返回 409。素材工作室的库内校验提示（例如“请先确认 voice”）以 400 原文返回。能力未安装返回 404，授予未声明的权限返回 400，重复安装不同版本返回 409。对话流依次发送 `conversation`、零或多个 `delta`、最终 `reply` 或 `error`（每个 SSE data 行是 JSON）。慢客户端可能跳过中间预览，最终正文替换预览。断开页面不会自动重发或取消已开始的回合。失败时先刷新核对，尤其是已落库的用户消息。不要在程序使用工作区时替换数据库或恢复备份。

## 验收

1. 运行 README 构建和测试命令。自动检查内嵌资源、来源限制、同名人物隔离、续聊与重启、写锁冲突、人格冲突、同 ID 交换和模型配置字段。
2. 把单文件复制到空目录，用 `--workspace` 指向新的临时目录。检查首次加载与创建；中文输入、离线回声、刷新后续聊；窄屏不出现横向滚动。
3. 发布人格、登记一张自有图片、保存版本、导出 `.aip` 并在原工作区导入。两张卡片 ID 不同，副本可查看已发布人格，不显示原会话。
4. 本地测试服务模拟 Ollama `/api/chat`：检查请求含已发布人格、分块中文及末帧正文完整，检查失败不自动重发。无需真实密钥。让模拟回复包含标题、列表、表格、代码块以及 `<script>`、`javascript:` 链接、带 `onerror` 的外链图片、`<iframe>`、内联 `style`：页面应渲染前四项、移除后五项，不发起任何远端请求。
9. 对已完成的图文任务点「分发前检查」，填账号引用：生成检查任务，`check_report` 顶部给出「暂不能发布：platform_limits」这样的人话摘要，下方是原始报告；任务详情切换时必须重新加载。
10. 安装并启用 aiv 后，在「制作记录」选一篇 .md 新建制作：出现口播任务并进入待审核，详情显示口播稿可退回、修订、接受；接受后点「继续」，记录按能力声明的流水线推进，每步都停在对应任务的人工门；页面显示的阶段名与标题取自清单，不写死「口播/配音/分镜/渲染」。未安装、未授权或工作区没有可用流水线时表单显示原因，不提供提交。
8. 安装并启用 aid 后，在「制作」页选一篇 .md 和一张图新建图文任务：任务进入待审核，产物列出 article_bundle 与 preview，预览可在新窗口打开，下载得到 ZIP。移走图片再试，任务应失败并显示 ASSET_MISSING。
7. 在 CLI 创建并运行一个带审核步骤的任务，在「制作」页点开任务：核对步骤与校验结果，接受后状态变为已完成且不再出现动作。口播任务的退回、修订、接受按同一入口验证。{nl}6. 在 CLI 安装一个能力后打开「能力管理」：核对来源、入口和操作，授予一项权限并启用，再撤销和禁用。移走能力目录后刷新，应显示缺失项且只能卸载。
5. 在「制作」页依次导入 WAV、PNG、单行品牌名、PNG、MP4、MP4 并逐项确认，检查预览与首页计数；跳步导入应被拒绝。选回历史候选后再次确认，最后保存提交并在「版本」中看到记录。

本版不包含桌面壳、远程多用户访问、模型安装、能力安装与调用的界面、远程生成与片头片尾合成的界面、分支合并或回滚界面；这些不是现有按钮背后的隐式行为。

## 公众号账号

任务详情通过 GET /api/accounts 获取工作区账号元信息。POST /api/accounts 接收 id、appid 和 secret，仅新增微信账号。写入前获取工作区写锁，同名引用返回 409。成功返回与 GET 相同的列表，前端选中新账号并清空密钥。保存不发起平台调用，不会自动提交草稿。

## 配音审核

人物任务下的 narration 接口复用 AIP 已审脚本、音色绑定与候选归属检查。GET 列出候选，POST 接受 generate、accept 或 reject。生成显式传入 allow_remote，禁止强制重复生成。试听按候选 ID 读取音频并禁止缓存。采用只更新录音，继续制作由用户单独触发。

## 素材生成

POST /api/people/{id}/studio/generate 接收 role、recipe 与显式布尔值 allow_remote。调用前检查人物的工作室能力，使用当前分支和 AIP 的 Generate 操作。参考素材按角色名从当前人物已确认步骤解析，模型需声明支持。返回工作室概览，候选需单独确认。品牌名通过文件导入。

## 成长页

人物作用域下的 documents 接口保存上传副本并通过 AIP 授予该副本目录只读访问，documents/search 返回当前人物的检索片段。memories 支持提出、接受、退回和停用，手动来源附带人物 ID 和时间。growth 按人物读取技能和最近 50 条学习活动。三个栏目分别检查文档、记忆、示范学习能力。

人物 growth 接口支持 start、practice、evaluate 和 master。评测要求文档及学习能力，首次评测创建固定检查集。确认掌握时服务端核对人物、技能绑定的检查集、最新通过记录及用户确认标记。

## 人物版本

人物 versions 接口用 GET 列出分支，POST 按 action 支持 diff、create、checkout 和 restore。比较和分支创建均校验提交归属。恢复在工作区写锁内核对人工确认、当前分支、最新提交和未保存变化，通过 AIP revert 生成新提交。
