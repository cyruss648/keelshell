# KeelShell 当前交接 — 2026-12-27

完整产品、FILE-05/M4、三平台原生桌面与发行仍进行中。
本页维护当前入口；先读[路线](ROADMAP.md)，再查对应精确记录。
需要查看所有功能完成项与待完成项时，使用[功能状态与推进计划](PROJECT_STATUS.md)。
在新主机或新 AI 会话中只需说“继续推进目标”。接续 agent 应先读取本页、
[功能状态与推进计划](PROJECT_STATUS.md)、[路线图](ROADMAP.md)和当前 Git 状态，
从第一个未完成阶段继续，先处理现有复核或阻塞，再选择互不冲突的功能切片。
每个切片都要同步更新产品文档、ADR 或测试记录，完成专项测试、独立非作者复核、
完整门禁、提交和远端推送。不得把旧源码的测试结果迁移到新源码，不得自动重试
未知写入，不得删除未核对的 worktree、容器、网络、临时私钥或测试原件。
本次改写前的 2026-11-17 入口仍保存在
[交接历史](HANDOFF_HISTORY_2026-11-17.md)及[路线历史](ROADMAP_HISTORY_2026-11-17.md)。
本次改写前的字节副本保存在
[本次交接历史](HANDOFF_HISTORY_2026-12-02.md)及[本次路线历史](ROADMAP_HISTORY_2026-12-02.md)，
SHA-256 分别为 `a8287b43bd112ffa569bae6fe0dc1021e0341819e15b45425d5061048bbabe3c`、
`43c37301daf54260c50baead08b71ff49140bd4c96a0d45b3f82aa7b453d82d8`。
更早历史从对应归档及 Git 查阅，不再整段追加历史成绩。

## 2026-12-27 当前接续

第 23 轮从 `5ced9967` 接续。先读[写入结果与片段预览](testing/records/2026-12-27-mcp-write-outcomes-and-fragment-preview.md)
及[分层回执](testing/records/2026-12-27-mcp-write-outcomes-and-fragment-preview-evidence.json)。输入 768 份，冷构建快照 710 份，AI 输入 50 份。
写入通道缺少所需能力且确认没有修改请求时，桌面显示本次失败。发生暂存后仍保留未知结果，
不得重试。草案中的转义说明不改变分享内容或生效授权。

本机通过 3,825 项，另验 OpenSSH 24 项与两平台实装回环 24 项。本轮原生开发包通过受控伴随检查。
上一轮的桌面观察单列。不要查询已退出的应用，以免触发系统重新启动它。

先核对本轮提交的跨平台作业，再按[第 11.10 节](REMEDIATION_PLAN.md#1110-p1-04-审核和授权反馈)
复验重开与切换客户端时的提示、重授校验失败前后的旧连接。后者要重新编译，并显式运行
`scripts/check_mcp_companion.py`，核对进入真实 SFTP 校验及撤权后的进程清理。
客户端主动结束、真实人工审批、用户登录环境和其余桌面路径仍开放。

### 第 22 轮 审核原文和授权反馈

第 22 轮从 `a6a23df8` 接续。先读[审核原文与授权反馈](testing/records/2026-12-27-mcp-review-and-grants.md)
和[分层回执](testing/records/2026-12-27-mcp-review-and-grants-evidence.json)。上轮四个 Quality 作业与两项 Windows
监控流程均已按提交复核。Windows 两个架构各通过两次实装认证拒绝，ARM64 仅运行选定分区。

本轮 768 份输入，冷构建快照 710 份，AI 输入 50 份。桌面新增 12 项测试。工作区通过 3,822 项，
另验 OpenSSH 24 项和两端 CLI 实装回环 24 项。中英文各完成大、小窗口授权检查。两次未完成的
英文窄窗尝试均已撤权并退出。只核对已退出应用的现有进程与回执，不用可能重新启动应用的查询。
Linux 外部 Codex 正常终答，服务端只观察到输入截断，主动关闭未证实。macOS 受限目录检查仍受阻。

先验本轮提交的三平台质量检查与 Windows ARM64 选定用例。下一轮按[第 11.10 节](REMEDIATION_PLAN.md#1110-p1-04-审核和授权反馈)
区分写入前的重命名能力拒绝与写入后的未知结果，补齐片段预览转义说明。之后验证临时反馈是否会遮挡
授权风险和剪贴板提醒，并以同一真实伴随连接核对重授失败前后的访问。不得自动重试未知写入。

### 第 21 轮实装拒绝与连接清理

第 21 轮从 `2c3560c8` 接续。先核对[第 21 轮实装拒绝和信号检查](testing/records/2026-12-27-cli-auth-and-ipc-signals.md)
及[回执](testing/records/2026-12-27-cli-auth-and-ipc-signals-evidence.json)。生产代码未变，新增 2 条显式启用的实装测试和 3 条 Unix 信号测试。
本机通过 3,810 项，忽略 91 项。清单 767 项，冷构建快照 709 项，AI 输入 50 项。
macOS 和 Linux arm64 共 24 次实装回环，含 4 次 HTTP 401。两端各完成 19 项 IPC 检查，含复跑共各执行 31 次。
严格目录预检仍受阻。外部客户端主动关闭、macOS 外部 Codex 握手和真实人工决定仍开放。

提交后的结果见[跨平台验收](testing/records/2026-12-27-cli-auth-and-ipc-signals.md#提交后的跨平台验收)。

### 第 20 轮 CLI 输入审核与进程回收

第 20 轮基线 `4baded5c` 的 [Windows x64 强制中止失败](testing/records/2026-12-27-ai-window-and-request-retirement.md#提交后的跨平台验收)
已在[本轮](testing/records/2026-12-27-cli-review-and-abort-cleanup.md)单独跟踪。工作区与实装只接受本轮
766 项清单、708 项快照和 49 项 AI 输入。本机工作区 3,807 项通过、89 项忽略。真实网关首轮缺两项证明，
第二轮独立通过 32 项。另有 4 项实装受控 401 通过，macOS 额外沙箱中 3 组各 2 项受阻。
macOS 开发包中完成 4 组问答和 2 组 Agent 操作，另记 4 次未通过的尝试。
受控审批 24 轮、中断 9 轮。另做 3 轮直连中断和 3 轮正常终答，均观察到截断，未得到认证 EOF。
macOS 外部 Codex 仍在握手前退出。见[分层回执](testing/records/2026-12-27-cli-review-and-abort-cleanup-evidence.json)。
[第 20 轮 CI](testing/records/2026-12-27-cli-review-and-abort-cleanup.md#提交后的跨平台验收)已复核两种架构、两种栈和实装回环。接续
[进程边界](REMEDIATION_PLAN.md#119-p1-04-外部客户端进程边界)。不要用同一进程的信号退出代替协议收尾。
应用退出后只读进程清单，避免通过辅助功能重新启动已退出的开发包。
不得把旧候选的成绩带入新提交。按[第 11.8 节](REMEDIATION_PLAN.md#118-p1-04-审核范围和可读性)核对状态。

### 第 19 轮窗口与实装报文

第 19 轮接续 `af5ba844`。见[窗口审核与实装问答](testing/records/2026-12-27-ai-window-and-request-retirement.md)
及[分层回执](testing/records/2026-12-27-ai-window-and-request-retirement-evidence.json)。
本机 107 个 Rust 分区共 3,791 项通过、89 项忽略。新增 29 个窗口测试并加强 1 项。
Codex 在实际请求的输入数组中另带工具声明。采用受限文本模型清单后，macOS 和 Linux arm64
的 20 个实装推理请求均通过输入检查。另有 2 项认证拒绝、24 项真实 API 观察和 8 项真实 CLI 观察。
Linux Claude Code 的多余文字单列为格式偏差。macOS 开发包完成六组窗口操作，另记七次失败。
外部 Codex 在 macOS 的发现受阻。用户审批、客户端主动结束输入和业务读回仍待验收。

当时计划先核对该提交
的各平台作业，再接续 P1-04o 至 04s。保留 API 正文审核，明确 CLI 输入、指令与网络报文的区别。
用两种语言检查空白上下文、长预览的滚动位置及辅助功能文字。分别验证实装回环和配置开关。
退出后的检查只查询进程清单，避免用辅助功能重新打开已退出的开发包。
恢复会话时先查各轮输入清单，严禁混用工作区检查器和历史提交的安装回执。

### 第 18 轮授权与提前取消

[第 18 轮](testing/records/2026-12-27-mcp-and-cli-cancellation.md)从 `cce5914c` 接续。
授权草稿核对非空目录、片段原文和编号。真实伴随程序在 SFTP 读取期间丢失监听时，
窗口自行撤权并等待本地任务退出。两平台各对两款客户端验证了响应头前取消。

### 监听与重授基线

第 17 轮从 [11f9a2ce](testing/records/2026-12-27-mcp-retirement-and-agent-review.md#提交后的原生门禁)
接续，入口为[监听失效和重开审核](testing/records/2026-12-27-mcp-listener-and-grant-review.md)。
对应 P1-04f 至 04h。授权修订号管理后台校验，界面标识管理本次交互。监听停止时先撤权，
再等现有工作结束。旧回调不能批准重新打开的文件差异、提交已修改的草稿或确认未知结果。
重授期间重开同一连接应保留已提交的草稿，后台校验失败时明确提示原有授权是否有效。
见 [ADR 0179](adr/0179-mcp-listener-and-grant-review.md)。

第 17 轮[脱敏回执](testing/records/2026-12-27-mcp-listener-evidence.json)绑定 763 项公开输入。
工作区 3,756 项通过、89 项忽略。macOS 和 Linux arm64 合计 16 项实装回环、2 项认证拒绝，
另有 24 轮受控审批和 9 轮中断。macOS 中英文窗口各验证一次枚举授权、重开、两种撤销和退出。
保留一次界面工具中断导致的失败尝试。47 项 AI 输入未变化，真实网关沿用第 16 轮记录。
非空目录和捕获片段、在途读取时失去监听、客户端响应头前取消，均在第 18 轮单独验证。

### 早期验收与边界

[撤权与分步审核](testing/records/2026-12-27-mcp-retirement-and-agent-review.md)和
[安装审核与移交](testing/records/2026-12-27-installation-review-and-handoff.md)仍需保留。
安装确认绑定原下载与窗口，后台复查后才开始按窗清理。助手须收到明确许可并等待父进程关闭管道。
保留窗口和 Esc 均不清掉未知结果。安装失败不复活已停止的会话。
设计、恢复条件和限制见 [ADR 0177](adr/0177-reviewed-update-handoff.md)。
真实签名、安装和升级仍须在分平台隔离环境中单独验证。

第 16 轮落实 MCP 停用收尾、最后一次撤权提示和跨窗口定位。AI 设置、问答及 Agent 操作共用
窗口跟踪，原文读取与写入分别确认。见 [ADR 0178](adr/0178-window-tasks-and-agent-approval.md)。
当时重新固定 47 个 AI 输入。macOS 和 Linux arm64 共 16 项实装回环、2 项认证拒绝、
macOS 24 项真实 API 及两端共 4 项真实 CLI 问答和 4 项取消通过。主动撤权时分别检查本地任务、监听器、伴随进程和对端通道。
第 16 轮[脱敏回执](testing/records/2026-12-27-mcp-retirement-evidence.json)绑定 763 项输入。
本机工作区 3,748 项通过、89 项忽略，macOS 双语 8 组问答和 2 组撤权通过。
Linux arm64 两款客户端及 macOS Claude Code 已验证未授权查询被拒。
外部 Codex 在 macOS 的历史受管偏好同步问题待独立环境复验，设备设置未变更。
两批受控审批各 24 轮，第二批 24 对包装器和监督程序退出码均为 0。中断通知与客户端 EOF 分开记录。
跨平台原生窗口、人工审批、业务读回与发行继续单列。每次新程序都要重新验证。

## 2026-12-27 本地智能体验收

P1-04 接续 `a57e210d` 上的流式改造。[本轮安装验收记录](testing/records/2026-12-27-local-agent-acceptance.md)
列出固定输入、失败复现、回归与重新验证步骤。Codex 0.180.0 和 Claude Code 2.1.358 在
macOS 与 Linux arm64 已通过默认隔离目录和合成项目目录回环、合成登录隔离、真实网关问答及首段取消。
三种 API 协议的普通、严格 SSE 和六类负向结果也已按本轮 AI 输入核对。
macOS 局部窗口和本机工程门禁已通过，[本机回执](testing/records/2026-12-27-local-agent-gates.json)
包括 Rust 3,624 项、Python 562 项和另外启用的 24 项 OpenSSH 验收。
后续以 [98b5584b 的原生门禁](https://github.com/cyruss648/keelshell/actions/runs/52011247451)
和[外部客户端与桌面授权记录](testing/records/2026-12-27-mcp-client-acceptance.md)接续。
Windows x64、ARM64 各通过两款实装 CLI 的 8 项受控回环和 1 项认证拒绝。
macOS 上的 Claude Code 与 Linux 上的 Codex 已完成 24 轮受控拒绝与模拟批准，
客户端下一次请求含待审结果后，测试桌面才点击。核对拒绝、成功或文件读回后，再撤权或替换认证连接。
Codex 3 轮确认匹配取消通知。Claude 直连 3 轮确认信号退出及桌面回收，常驻中继严格实验 0/10。
[本轮回执](testing/records/2026-12-27-mcp-client-evidence.json)含 3,638 项 Rust 通过、
89 项忽略、569 项脚本测试中 3 项跳过，另有 24 项 OpenSSH 和 57 项打包回归通过。
人工审批、完整跨平台桌面、签名和发行仍开放。

[ADR 0172](adr/0172-local-ask-preview-and-owned-cleanup.md)说明预览、审核与清理回执的关系。
[ADR 0173](adr/0173-async-windows-and-transport-fixtures.md)记录异步开窗、精确输入与 SSH/SFTP 回归约束。
[ADR 0174](adr/0174-mcp-companion-and-transfer-test-lifetimes.md)区分进程退出、桌面撤权和传输释放。

## 2026-12-11 接续入口

用户反馈部分主题中的选中项不够明显。已全量排查三套主题的六个变体与 Kit/自定义视图的
选中态映射，发现旧 `selected`/`surface_active` 与相邻表面只有约 `1.0–1.6:1`。
现在六个变体的 `selected` 都至少与相邻表面达到 `1.5:1`，正文在其上至少 `4.5:1`；
Kit 的 ghost 按钮、列表和表格共用该 token。设计专项 `4 passed`，记录和决定见
[选中态可见性记录](testing/records/2026-12-11-selection-visibility.md)与[ADR 0170](adr/0170-visible-selection-surfaces.md)。

用户要求所有可接入 CLI 均不按具体版本限制，并给出本机 magpie 网关用于真实 AI 验收。
前一批已提交并推送 `c6b5f4023b0c268b0091813813c712243aba2896
Allow compatible local CLI releases`，本机与远端 `main` 当时一致。
当前工作树继续放宽推理地址策略：API 和本地 CLI 都接受用户显式配置的绝对 HTTP 或 HTTPS
地址，不再限定 HTTPS 或本机回环；URL 凭据、query、fragment、控制字符、非法 scheme 和
端口 0 仍被拒绝，重定向、自动重试与环境代理仍关闭。中英文界面错误文案同步更新。
密钥只通过仓库外文件和进程环境传入，未写入源码、文档或日志。

已确认本机网关地址，`workbuddy/hy4flash-free` 在 25 个模型目录中存在。
三种 API 协议 ChatCompletions、Responses、Anthropic Messages 已用用户给出的直连地址通过
真实连接测试与固定回答问答；审核预览确认不含密钥且包含所选上下文。Claude Code 2.1.341
的真实网关问答也已通过直连地址；其 bare 模式新增 `ui_invalidate`、三个内置插件和顶层
`result` 字段，协议校验已按实际帧扩展，同时继续拒绝未知插件、工具和非法流。
Codex 可连通该网关，但 `gpt-6.2-sol` 路由返回组织级 BYOK 限制，
`workbuddy/hy4flash-free` 路由不遵守固定回答；`codex/gpt-6.2-sol` 作为完整模型参数
已通过 opt-in 原生 Codex 网关问答。此前 loopback SSE 的 Codex 隔离集成仍有效，
本机 Codex 登录态未被复用。
新增 opt-in 测试与精确证据见
[magpie 网关验收记录](testing/records/2026-12-11-magpie-gateway-acceptance.md)。

Unix 本地 CLI 子进程在清空环境后新增 `KEELSHELL_LOCAL_AGENT_PATH` 显式开关：设置时其值
置于固定系统 PATH 前，供 Homebrew CLI 查找配套辅助可执行文件；未设置时行为不变。
该决定见[ADR0169](adr/0169-explicit-inference-endpoints.md)。
当前源码完整门禁 `python3 -B scripts/check.py` 为 `exit=0`，Python `546 passed /
3 skipped`，workspace Rust 测试与全部 clippy/格式/依赖策略阶段通过。当前源码重新构建的
macOS 开发包已完成 AI 配置界面的 AX 输入、绝对 HTTP 地址保存、临时密钥不外泄和连接
测试触发观察；系统 AX 不发布状态行文字，真实网关问答由 opt-in 测试签收。
提交 `aa6e88c039af628fd4d164006312ac74530f9981` 已推送；对应的
[Quality](https://github.com/cyruss648/keelshell/actions/runs/48600272289) 三个平台 job
全部成功，[Windows monitor integration](https://github.com/cyruss648/keelshell/actions/runs/48600272457)
和 [Windows OpenSSH monitor integration](https://github.com/cyruss648/keelshell/actions/runs/48600272523)
也全部成功。精确证据见
[magpie 网关验收记录](testing/records/2026-12-11-magpie-gateway-acceptance.md)。

首个 `v0.1.0` Release run `48685905367` 在 x86_64 macOS Quality gate 两次因测试时序失败，
collect/publish 被跳过。现已把远程补全等待改为同文件既有的 6 秒窗口，并把本地 CLI
预算测试的请求期限改为 12 秒，输出预算与协议断言不变；本机完整门禁为 `EXIT=0`。
证据见[Release CI 稳定性修复记录](testing/records/2026-12-11-release-ci-stability.md)。
第二次 Release run 发现 x86_64 macOS runner 的 active stable 为 `1.98.0`，
低于 workspace MSRV；`setup-build` 现在仅在此情况下刷新 stable，不固定精确工具链。
第三次 Release run 的归档校验 Python 用例在慢速 runner 上超过 1 秒命令期限，
现已仅放宽该测试到 9 秒，清理和输出断言不变；单独套件与完整门禁均通过。
第四次 Release run 的进度事件断言存在非阻塞观察竞态，测试改为有界等待
`Finalizing`，产品通道语义与请求结果断言不变；完整门禁通过。
第五次 run 的 Unix 清理夹具就绪窗口提高到 8 秒；traceroute 离线用例的版本探测
仅在测试中放宽到 5 秒。`/tmp/keelshell-release-fix-gate-r5.log` 为 `EXIT=0`，
Rust `3515 passed / 0 failed / 73 ignored`。

最终 [Release run 48728843126](https://github.com/cyruss648/keelshell/actions/runs/48728843126)
为 `completed/success`，六个平台构建和 collect 成功；publish 首次因 orphan draft
失败，重跑失败 job 后成功。正式
[v0.1.0 Release](https://github.com/cyruss648/keelshell/releases/tag/v0.1.0)
为 `draft=false`、`prerelease=false`，发布时间 `2026-12-11T08:19:49Z`。
远端 annotated tag `015bc9efbb1cdd58f0db99a00d9ae0005beb3cd2` 指向
`5b4b88a1baf682bcb18de8ce6ca7852a50f75693`，本地 `HEAD` 与 `origin/main` 一致。

本机已从 Release 下载并安装
`KeelShell-0.1.0-aarch64-apple-darwin.zip`（资产 SHA-256
`168e9ed3df08d4e1de60009817043401c940ade6c793e1ced62091ddd25b5052`）：
`/Applications/KeelShell.app` 版本 `0.1.0`，两个可执行文件均为 arm64，
SHA-256 与包内清单一致。`open -n` 启动后 AX 检查为 `axTrusted=true`、
68 个节点、前台 `KeelShell` 窗口 `1440×933`。安装包是 ad-hoc/linker-signed，
没有 Developer ID 签名或公证。完整资产摘要、安装读回与边界见
[Release CI 稳定性修复记录](testing/records/2026-12-11-release-ci-stability.md)。

## 2026-12-10 接续入口

本机 macOS 开发包的基础界面、连接库入口、900×580 AX 尺寸、中英文、主题和双窗口
已按隔离证据完成观察。AI 验收发现本机 Codex `0.175.0` 被精确版本白名单拒绝，
而已核对的 `0.160.x` 真实启动帧含受限警告，被严格协议解析器拒绝；本批已按
[Codex 启动兼容记录](testing/records/2026-12-10-macos-codex-0175.md)和
[ADR0168](adr/0168-codex-startup-wire-compatibility.md)修复，并用真实本机 CLI
加自有 loopback SSE 通过 opt-in 问答测试。云端账号、供应商模型、其它平台和发行
仍未验收；证据目录 `work/macos-acceptance-hum0UQ/` 属于修复前源码。
所有可接入 CLI 已取消按具体版本号限制，只保留严格三段版本格式、能力探测、
隔离策略与协议校验。新源码已重新构建隔离 macOS 开发包：
`work/macos-acceptance-no-version-pin/pkg/KeelShell.app`，`keelshell-app`
SHA-256 `2526ee4e2a9d2ec73cea6c705293c3ff5cf7f37ce736c13d61426c7c1b1015de`，
`keelshell-mcp` SHA-256 `23bb21e592417670ce590f4036889ccf792c052b01e4cdb7946a85784852a9e5`。
真实 AX 已观察到启动进入连接库、AI 助手、配置入口、Codex CLI 表单和 CLI
可执行文件路径输入；新提示文案已编入二进制，但当前 AX helper 不读取静态
label 文本。本机 opt-in CLI 测试仍只使用自有回环 SSE，不复用登录或云端账号。
新的完整门禁为 `exit=0`。提交 `b0e253c01421972b24fbfd5fd11d816598140538`
对应的 [Quality](https://github.com/cyruss648/keelshell/actions/runs/48568274818)
在 macOS、Ubuntu 与 Windows 三个 job 全部成功；
[Windows monitor integration](https://github.com/cyruss648/keelshell/actions/runs/48568274584)
和 [Windows OpenSSH monitor integration](https://github.com/cyruss648/keelshell/actions/runs/48568274571)
也成功，其中 OpenSSH prerequisites 仍按既有 HOLD 跳过。Windows/Linux 实体桌面、
供应商账号、云端模型和发行验收仍保持开放。

`main` `4bef3522d5224a497cbd30dd018de22d1a2c055f` 的 `Quality` run
`48447290548` 已在 Windows、Ubuntu 和 macOS 三个 job 全部成功，之前的失败证据
与修复边界见[全量评审记录](testing/records/2026-12-09-full-code-design-review.md)。
当前工作树在 `4bef3522` 基础上把空工作区改为连接库优先，快速连接移到连接库
工具栏和命令面板；自有 JSON 导入导出使用离线转换的本机连接配置作为测试素材，
生产端到端测试通过真实本机 loopback SSH 完成认证。精确命令与边界见
[2026-12-10 记录](testing/records/2026-12-10-landing-and-connection-json.md)。
本批没有新增外部客户端格式导入功能，也不含其密码字段。提交 `c0eb5645` 后，
两条 Windows 专项 run 成功；`Quality` run `48460830801` 的 macOS job 在 AI
隔离子进程夹具遇到 pipe EOF 与 `try_wait` 的时序竞争，已由 `dd51d813` 修正夹具
分类；修复提交的三平台 `Quality` 与两条 Windows 专项全部成功。精确门禁和 CI
回执见同一记录。物理桌面、完整主题语言矩阵和发行验收继续开放。

提交 `a86833958b7003903e47db1031889cd6939cfe3e` 把连接库六个按钮分成
“连接动作”和“连接库数据”两组，仅调整工具栏信息层级与无障碍分组，按钮 ID、
标签、tooltip、禁用条件、点击动作和持久化状态机保持不变。紧凑窗口测试用 GPUI
元素路径确认六个按钮和两组归属。该提交的完整门禁与三平台 CI 均成功；精确回执
在同一个 2026-12-10 记录中收口。

继续切片把“新建工作区窗口”加入快速操作中心，复用原有生产动作，并按共享
窗口额度与配置有效性过滤；双语检索、Enter 执行、独立空窗口和失效状态隐藏
已由专项覆盖。提交 `cac58c7635548c6d60838a345632528998a33c5d` 的完整门禁、
三平台 `Quality` 和两条 Windows 专项均成功，精确回执见
[新窗口动作记录](testing/records/2026-12-10-command-palette-new-workspace.md)。

## 2026-12-09 全量评审与修复入口

当前工作树在 `c6f2eb80c6c4e178feef6bde66c4186d8a7fb8c8` 基础上继续全量评审。
四项只读评审确认 P0 为零，并定位两项实现问题：多窗口更新审核在其它窗口完成清理前启动
安装助手；SOCKS5 取消沿用握手截止时间，误判已确认通道时可能断开共享 SSH。
代码已改为审核后等待聚合清理、helper 等待旧进程退出，并给 SOCKS5 取消增加独立宽限期。
本轮完整门禁计数、剩余开放项和验收边界写入
[全量评审记录](testing/records/2026-12-09-full-code-design-review.md)。
继续推进时先读取该记录与当前 Git 状态，再从其中 OPEN 项推进；旧记录不能代签当前源码。

## 2026-12-09 接续入口

`main` `2383ff889c49f41775a148790ae9ec2285bcbb92` 的隔离 macOS arm64 包已完成三项新增原生
SSH/SFTP 编辑器验收：三方合并采用与完整审核保存、审核确认后迟到草稿保留及下一次保存基线
重建、连续无末尾 LF 保存。每次保存都由独立 SSH 读回目标与备份，字节数、SHA-256 和正文与
AX 审核文本一致。精确包摘要、夹具、连接身份、原始读回和边界见
[2026-12-09 原生验收记录](testing/records/2026-12-09-native-ssh-editor-merge-save.md)。

这些结果只关闭当前包在本机 macOS arm64 和本机 OpenSSH/SFTP 夹具上的对应流程。
物理 `900×580`、Windows/Linux 桌面、IME、VoiceOver/NVDA、签名、公证、安装、升级回滚、
FILE-05/M4 和完整产品验收仍开放。文档本批没有新增源码改动，不需要把历史完整门禁
结果重新当作新源码门禁。

## 2026-12-03 最新接续

当前 `main` 的历史功能提交基线为 `f0e43e2`。`46103c5` 已将已验证候选整合到
`main`，`98b4aea` 修复整合后发现的磁盘监控选择器布局回归，`e62aea9` 修正
Windows CDB 网络符号参数边界，`f0e43e2` 增加固定词汇诊断解析回执。当前工作区
在文档更新前无未提交源码改动。
本次接续在当前 `main` `49f46b7e` 上重新编译并验证了编辑器动作可达性与 macOS
多窗口。`review_viewport` 为 `12/12`，`conflict_merge` 为 `35/35`，
`editor_format` 为 `20/20`，严格 Clippy 和应用构建通过。隔离 macOS arm64 包
实际观察到 Graphite/Lavender、中文/英文、两窗创建、退出审核摘要和自然退出。
物理 `900×580` 缩放没有通过当前控制器完成，真实 SSH/SFTP 编辑合并闭环、
Windows/Linux 桌面、IME、辅助技术和发行安装仍开放。精确摘要见
[编辑器动作可达性与 macOS 多窗口原生补验](testing/records/2026-12-03-editor-accessibility-and-macos-window.md)。
`8013011` 是本批状态文档的前一个基线。Rust/Cargo 实测为 `1.100.1`，workspace
现在集中声明最低 Rust 版本 `1.100`，六个成员 crate 通过 workspace 继承。项目没有
`rust-toolchain.toml` 或其它精确 toolchain pin，因此 Cargo 继续使用当前开发环境或
CI 提供的工具链。直接 registry 依赖继续只使用 `x.y`，Cargo.lock 保留解析出的 patch
版本。精确配置与读回见[ADR0166](adr/0166-workspace-rust-msrv.md)及[测试记录](testing/records/2026-12-03-rust-1-100-msrv.md)。

AI 助手的 shell 建议和诊断计划步骤现在统一通过 `AssistantEvent::SaveSuggestion` 进入
片段保存流程。事件携带审核后的命令正文、target、session identity、review ID 和
`reviewed_at`。Workspace 在打开草稿和最终保存前重新检查 response revision、活动会话、会话状态、target、
审核有效期和配置写入状态。已审核命令正文在编辑器中锁定，第一次保存点击只进入二次
确认，配置冲突或失败会保留完整草稿。保存结果只写普通本地片段，不写入 session、
target、凭据、AI 上下文或 review 状态。审核事件现在绑定 response revision，并在消费
前核对命令、target、session、review ID、reviewed_at 和 revision，消费后立即删除绑定。
保存回调绑定 editor identity、modal generation 和 configuration epoch，迟到结果不能关闭
替换后的编辑器。当前续接专项为命令审核目标 1 项、片段编辑器 11 项、AI 片段保存 10 项、
审核绑定 3 项、session tabs 9 项和 tooltip i18n 5 项通过。传输关闭门禁、生命周期、
ZModem 和 SSH bridge 专项、修复后的完整门禁与最终独立复核均已完成，P0–P3 发现为 0。

workspace 依赖策略已经集中到根 `Cargo.toml` 的 `[workspace.dependencies]`。成员 crate
中的直接依赖均通过 `workspace = true` 继承，`scripts/check.py --policy-only`、
`scripts/test_check.py` 和 `cargo metadata --locked` 已通过。

窗口关闭审核信息层级增量已完成源码实现和受影响包验证。关闭窗口、退出应用和安装更新
分别显示精确意图与范围；每个参与窗口显示稳定序号、主机上下文、已拥有 SSH 会话数和
文件草稿数。未知清理继续保留 owner，显示原始意图并要求人工核对后重新生成审核票据，
不会自动重试。`workspace::tests::windows::` 为 `19 passed / 0 failed`，受影响包严格
Clippy 通过，详见[ADR0164](adr/0164-window-close-review-surface.md)和
[测试记录](testing/records/2026-12-02-window-close-review.md)。
本批独立非作者复核、真实 SSH/Podman 长流程、macOS 多窗口、Windows/Linux 桌面、
IME、VoiceOver、签名、公证和安装验收仍开放。

本次续接已按 `docs/testing/SHARED_TARGET.md` 清理当前应用包的共享 target 产物，
以 Rust/Cargo 1.100.1 重新进入验证。上一轮完整门禁发现 `remote_only` 架构守护测试
把根 workspace 中供其他 crate 使用的 `nix` 误判成 session 的本地终端后端依赖；
修正为检查 session 实际依赖和根表中的禁用 `portable-pty` 后，第二轮
`python3 -B scripts/check.py` 已 exit 0。随后独立复核检查了 closed lifecycle producer
在前台 poll 前的普通 terminal 输入路径，确认既有 `end_reason()` 已经让 `is_open()`
和 `try_write()` fail closed。此前添加的等价 `lifecycle_end_published()` 判断已移除，
并保留对应回归测试。复核同时保留 `try_write()` 检查到发送之间的并发时间窗作为未关闭
边界。该 529/3 和 1422/0/2 结果属于 TransportGate 修复前源码，不能代签当前工作树。
当前修复后的 lifecycle 回归 4 项、审核绑定回归 1 项、SSH bridge 15 项、ZModem
关闭控制 1 项和 worker 启动错误显示 1 项均已通过，详见
[传输关闭门禁记录](testing/records/2026-12-03-transport-close-gate-and-review-binding.md)。
修复后的完整门禁已完成所有阶段，workspace 测试解析为 `3505 passed / 0 failed / 68 ignored`，
其中 `keelshell-app` 为 `1428 passed / 0 failed / 2 ignored`，Python 工具测试为
`542 tests / 3 skipped`。Windows CDB 脚本专项为 `85 tests / 83 passed / 2 skipped`。
随后用独立日志回执重新运行完整门禁，`scripts/check.py` 返回 `0`。这些结果只证明
离线脚本和受控 POSIX 进程边界，真实 Windows/CDB 调试器、原应用异常诊断和三平台
桌面仍保持未验证。独立复核没有发现源码 P0、P1 或运行时 P2，发现的一个历史测试记录
证据绑定 P2 已在当前交接文档更新中修复。`main` 已完成本地整合、推送和资源清理。
最终清理记录见[最终交接清理记录](testing/records/2026-12-03-final-handoff-cleanup.md)。
当前基础仓库已切换到 `main`，本地与远端各只保留 main 分支。
完整门禁结果见[main 整合门禁记录](testing/records/2026-12-03-main-integration-gate.md)。

2026-12-03 的交接结束时，项目主目录是唯一的 Git 工作树。
清理开始前的源码基线、local branch、tracking branch 和 `origin/main` 已读回一致。
所有其它本地与远端分支已删除，分支尖端通过远端 `archive/2026-12-03/` tag 保留。
KeelShell 专属 Cargo `target`、忽略的历史 `work`、临时 worktree 目录和 `/tmp` 临时项
已按来源核对并回收。新主机接续时直接从 `main` 读取本页、`PROJECT_STATUS.md`、
`PROJECT_STATUS.json` 和 `ROADMAP.md`，用户只需说“继续推进目标”。

MCP 完整文件审核固定目标栏增量已经完成源码实现、专项回归和工程门禁复核。
固定栏显示审阅标题、完整安全化连接名称、审核状态和规范远端路径；
路径支持独立横向滚动，审核正文保持独立纵向滚动，底部暂不处理、拒绝和确认操作固定在模态底部。
业务状态仍由提案、租约、generation、撤权、过期和未知结果保护，主题只通过
registry、Palette、chrome 和 typography token 进入组件。
当前变更集中在 `view.rs`、`mcp_first_proposal.rs`、ADR、产品记录、Hallmark 记录和测试记录，
没有把本批写成完整 KeelShell 产品完成。

固定目标栏专项命令
`cargo test -p keelshell-app --locked workspace::tests::mcp::first_proposal -- --test-threads=1`
已 `exit0/reaped`，5 项通过、0 失败、0 忽略，覆盖三主题、明暗模式、中英文、
900×580 与 1440×900、长路径横向滚动、长 diff 往返、可见滚动条和固定操作区。
第一次完整门禁的工作区阶段为 1405 通过、4 失败、2 忽略，失败集中在既有 scheduled
测试的真实时间／输出竞态；该失败原件保留。随后最终统一门禁
`python3 -B scripts/check.py` 已 `exit0/reaped`，耗时 918.482926 秒。
工作区阶段为 1409 通过、0 失败、2 忽略，Python 脚本为 526 run、3 skipped，
格式化、严格 Clippy、依赖版本政策、readiness、observer 和 small-stack controller
均通过。独立 small-stack receipt 也为 `exit0/reaped`，11.704588 秒。
完整命令与输出见[本批测试记录](testing/records/2026-11-17-mcp-pinned-file-target.md)。

当前原生固定目标栏没有形成新鲜、完整的待审提案闭环证据。已有原生资源已按
`mcp-pinned-target-native-20261117` owner 精确清理，容器、网络、镜像和临时私钥目录均已回收；
旧原生包和失败／未知结果继续保留在对应封存目录。新包的固定目标栏原生观察、Windows/Linux GUI、
物理输入、辅助技术、供应商客户端、完整发行和最终产品验收仍开放。

## 前一批基线与历史上下文

基线e394f6d新正常包的真实Podman SSH／SFTP原生联调发现MCP文件审核滚动裁切：
提案仅入待审、原文件SHA不变，但完整审核按钮在固定footer下方且滚轮未移出。
已实际撤权、客户端断开且应用正常exit0/reaped；
自有容器／网络／派生镜像／私钥已核对回收。两种客户端模板原生复制及结构解析通过，
三主题长连接宽窗原图保留；900×580仍未证实，不能关闭完整native。
已分离滚动视口与自然高度正文，增加两个独立主题化显式滚动条并补生产GPUI回归，见
[ADR0162](adr/0162-mcp-review-scroll-content.md)及
[实际记录](testing/records/2026-11-17-mcp-review-scroll.md)。
新正常r1包实际拖动后完整文件审核可达，完整101行diff首尾可见，
原生批准后独立SFTP读回6628字节全等，另项命令原生拒绝／客户端查询rejected。
九次工具调用均非错误，客户端／原应用自然exit0/reaped，
全部授权撤销，自有Podman容器／网络／派生镜像及私钥目录已按身份回收。
15组未编辑JPEG／完整AX保留，三主题双语宽窗限定通过；
该轮原生滚轮未位移的历史结果保留。随后同一未修改正常包的
[方向对照](testing/records/2026-11-17-mcp-native-wheel.md)实际观察主正文及完整diff往返：
工具up向后部、down返回前部，没有拖动滑块或改生产代码。
新非作者实际查看十张原图，最终r3离线907项通过／0失败、准确777Git及六包文件相符；
限定批准，开放P0–P3全0并已关闭，原宽泛滚轮不可用P2在此包范围关闭。
方向映射原因UNKNOWN，物理输入、紧凑原生和完整矩阵继续开放。
首客户端marker期限失败后，第二客户端只读三调用确认准确提案rejected、
原文80字节及SHA不变，无重放；撤权／原应用自然exit0及自有联调资源身份回收通过。
从[80件补充封存](testing/records/2026-11-17-mcp-review-scroll-evidence/wheel-diagnosis/README.md)
接续，首轮和补充的工作树假设断言失败保留，不把新固定目标栏改动签入旧包。
首轮完整门禁在两个网络测试夹具失败，原件及ResourceWarning保留；
仅确定测试前置条件并加强真实子进程回收断言，生产网络supervisor未改。
长diff回归补强后专项4通过，最终777输入r2 aggregate
`5b5c1d2887d21ecf7e721d212e81f9f64acfe574b6ba32689dd9c6ad0cbb1e12`，
最终完整门禁`0/reaped/782.087748s`：普通Rust3469/0/68 ignored、
15rustdoc、Python主526run/3skipped，fmt／严格Clippy／依赖政策及三个controller通过。
96普通二进制逐名库存和前后摘要相等，777输入前后相等。
Sartre源审及新专项独立4项通过，Gauss夹具独立34项通过，P0–P3全0；
Herschel实际查看15新图、限定ship，补审关闭三测试输入归属P2，
原图review当时的原生滚轮P2由上述后续对照限定关闭，三位reviewer及作者均已实际关闭。
正常包绑定r1，最终r2仅三个测试文件不同、774项相等；生产输入相同，
不宣称整个工作树与r1相等，不把旧测试二进制代签新增断言。
555件原件已持久化至[本批封存](testing/records/2026-11-17-mcp-review-scroll-evidence/README.md)，
工程`39d9041f350e30788b39121959d2ae7f7efea043`已普通提交／推送，
local／tracking／remote一致、工作区干净；555成员／777工程Git绑定通过。
按完整来源和摘要回收460文件／406,831,883逻辑字节，10源目录移除；
当前正常包六件、target目录身份和三维护正常包摘要保持，
从[19件交付原件](testing/records/2026-11-17-mcp-review-scroll-evidence/delivery/README.md)接续，
不再使用已回收的原图／review展开路径。
新Quality44053769445／Windows API44053769378／SSH44053769444在UTC09:15:29
均in_progress，后续按准确工程接续，不预填成功。

监控读取的及时取消已实现，见[ADR0161](adr/0161-monitor-read-cancellation.md)及
[本批记录](testing/records/2026-11-17-monitor-read-cancellation.md)。
generation撤权唤醒exec及探针锁等待，旧请求返回Cancelled；
复用既有channel owner有界回收，不宣称远端进程终止、不重放写入。
旧实现红控制6通过／12失败／1忽略，修后同套18通过／0失败／1忽略；
能力缓存10项及真实Darwin SSH15项通过，自有SSH资源已清理。
首轮完整门禁因新增测试三处expect_used停止，第二轮因旧traceroute生命周期测试
未证明最终工具启动即超时而失败；两次原件与旧超时阶段UNKNOWN保留。
只固定该测试的版本／数字解析前置条件，保留真实最终进程、期限和kill/wait；
独立Python14项通过。最终777输入r3 aggregate
`6d495b849c63e00dfc7ba8b867f3fa8b5ba3481de9e4b66669dee77f40fa22d5`。
最终完整门禁`0/reaped/709.145348s`：普通Rust3466/0/68 ignored、
15rustdoc、Python主526 run/3 skipped；fmt、严格Clippy、依赖政策和三个controller通过。
96普通二进制库存逐名及前后摘要相等，777输入前后相等。
Turing the 2nd限定批准r2五文件，独立r1预编译12项通过、r2独立runtime0；
Heisenberg the 2nd限定批准r3唯一Python修订，独立14项通过。
两位P0–P3全0且已关闭，集成未由reviewer独立联网重跑。
本批没有新正常包／原生操作，当前工程CI与原生验收不借用前批成功。
工程`6ae91d2e90668e7d9c04a2a7eea7c5de1bf6d3d4`已普通提交／推送，
local／tracking／remote三方相等、读回干净；777新输入／777旧f910输入及
540归档成员的精确Git绑定通过，`0/reaped/0.325499s`。
按完整文件集／摘要回收6自有目录、549文件／20,925,270逻辑字节，
包含9个仅按已封存来源回执核对的第三方正文／长摘录；target和两正常包保持。
新Quality44040248864、Windows API44040248806及SSH44040248746均已
completed/success；Windows／macOS／Ubuntu普通Rust3453／3466／3459通过、
0失败、各15rustdoc，Python主526run、skip53／3／3。
7原始ZIP／172成员、4官方artifact digest及449原件精确封存，
非作者Parfit独立3318离线检查通过、P0–P3全0且已关闭。
SSH seal HOLD、master cleanup125非自然、非master自然255×5／1×1、
API isolated SSH skipped和native_gui UNRUN保持，
见[精确CI终态](testing/records/2026-11-17-monitor-read-cancellation-evidence/ci-completion/README.md)。
文档`9d57510f24efcb522a0bc6af51c440e817dcd5c5`已普通提交／推送，
local／tracking／remote一致，777旧工程与新文档Git绑定通过。
两处已封存CI展开副本449文件／13,052,356逻辑字节已按精确Git原件回收，
唯一target目录身份与三正常包文件摘要保持；CI只签旧工程，不代签本批MCP源码或原生。
维护从[本批封存](testing/records/2026-11-17-monitor-read-cancellation-evidence/README.md)
及交付回执接续，已回收work副本不再作为入口。
本轮官方直接依赖复查37包／113声明全部通过，前次registry失败保留；
Rust／Cargo仍1.100.0、不设toolchain pin或rust-version。
固定SexyZ发送空文件失败已由上游严格小于条件定位，不修改本方合规ZRPOS0；
只关闭该原因UNKNOWN，兼容OPEN、原8／10及另一实现缺OO保持。

MCP 客户端模板与未知记录增量的实现与限定工程验证完成，基线`f4562ad`，见
[ADR0160](adr/0160-mcp-client-templates-and-unknown-history.md)和
[本批记录](testing/records/2026-11-17-mcp-client-history.md)。
原生入口分别复制Codex／Claude模板与当前敏感启动能力；批量清理不再删除未知结果，
独立核对只解除准确提案的关闭限制，保留Unknown／原内容／quarantine。
修订后MCP37项、renderer13项通过，真实编译renderer的独立Python解析41TOML／40JSON
及1插值路径拒绝通过；原编译和首提案布局失败保留。
777非docs输入冻结前后相等。新非作者Cicero限定源码/功能批准、P0–P3全0，
独立预编译62项通过且已关闭；32项饱和和确认后quarantine仅源码复核。
最终完整门禁`0/reaped/815.372858s`：Rust3455/0/68 ignored、15rustdoc、
Python主526 run/3 skipped，fmt/严格Clippy/依赖政策/三个controller通过。
96普通套件逐名库存及二进制摘要相等；首轮库存工装不识别两条内嵌Python前缀，
已修解析而未重跑产品测试，原失败保留。
工程`f910e0013832643f09b112b08443675a956d5551`已普通提交/推送，
local/tracking/remote一致、读回干净；777新输入/769旧CI输入和574成员Git绑定通过。
两处本批原件副本按字节回收，260文件/3,457,053逻辑字节，target与旧包不变。
首轮锁屏操作/截图0保留；随后桌面可用，新建f910正常arm64/minos15.0包，
实际单窗空库取得11组JPEG/AX，三推荐主题各中文/英文MCP空授权面板可见，
复制/临时配置/授权/清理始终disabled，没有原生复制或未知动作业务。
原进程`0/reaped/340.564409s`；Boole实际查看全部11图，限定ship、
P0–P3全0，独立347原件检查/13报告读回通过并关闭，完整原生矩阵仍开放。
交付及原图见[90成员原件](testing/records/2026-11-17-mcp-client-history-evidence/delivery/README.md)。
当前正常新包`work/mcp-client-native-20261117/package-r1/KeelShell.app`，
app SHA`70045d6ff4f278a8a9df8bea075dcaa6bb65b3304895924101af588c90c2f110`，
没有安装；首轮旧包仍单独保留，不再当作本批入口。
新Quality44026933453及Windows API44026933510／SSH44026933475均已completed/success；
Windows／macOS／Ubuntu普通Rust3442／3455／3448通过、0失败，各15rustdoc；
Python主526 run、skip53／3／3，macOS／Ubuntu OpenSSH各18及forwarding各6通过。
7原始ZIP／172成员、4个artifact digest及131原件已封存；
新非作者Anscombe离线2301检查通过、限定批准、P0–P3全0且已关闭，
见[精确CI终态](testing/records/2026-11-17-mcp-client-history-evidence/ci-completion/README.md)。
seal HOLD、master cleanup125、非master自然255／1及native_gui=UNRUN保持，
不代签当前取消增量、原生矩阵或发行。

本地转发的原 SSH 生命周期增量已完成实现／本机验证，基线 `660645f`，见
[ADR0159](adr/0159-local-forward-transport-lifetime.md)和
[本批记录](testing/records/2026-11-17-tunnel-transport-lifetime.md)。
已补齐 Closing／Closed 准入、bind 前后核对、原连接 watch 与 50ms 本地状态兜底；
监听任务自行释放端口并回收所属流，不依赖面板轮询，不迁移到新连接。
库级16项及真实Darwin OpenSSH三方向6项通过；工装33项通过。
首位非作者发现两用例未证明既有sibling流存活，已修为停止前后同一流交换；
原P2和原件保留，新非作者Curie对r2限定批准、P0–P3全0，
独立45Python及父级预编译16项通过、旧P2关闭并已实际关闭；
冻结后的完整门禁r2通过：普通Rust3435/0/68 ignored、14rustdoc，
Python主526 run／3 skipped；fmt、严格Clippy、依赖政策及三个controller gate通过。
95普通套件逐名库存和二进制前后摘要相等，769输入前后不变；
首轮测试helper Clippy失败原件保留。工程
`cdf1e171f2f9b179f09db230f4739696d02fe80d`已普通提交／推送，
local／tracking／remote三方一致；769输入和478归档成员精确Git绑定通过。
271成员[本批原件](testing/records/2026-11-17-tunnel-transport-lifetime-evidence/README.md)
及207成员旧CI原件均已持久化；5位自有agent已关闭。
按完整文件集核对后回收6目录／478文件／11,059,237逻辑字节，
另2份reviewer二进制副本核对原target后已回收，target及正常旧包前后相同。
旧work目录已不存在，从[交付记录](testing/records/2026-11-17-tunnel-transport-lifetime-evidence/delivery/README.md)接续。
新Windows API44020265273及SSH44020265248、Quality44020265369均已completed/success；
Windows／Ubuntu／macOS普通Rust3422／3428／3435通过、0失败，各14rustdoc。
Python主526 run、skip53／3／3；7个原始ZIP、172成员、4个artifact digest相等，
77项父级离线检查通过、0差异；新非作者Heisenberg独立13,543项通过、限定批准并关闭。
P0/P1/P2为0、历史checksum P3一项已由外层完整manifest与说明纠正关闭，
未关闭P0–P3全0，原工装失败和9成员复核原件保留。isolated-SSH skipped、
native_gui=UNRUN和历史HOLD／cleanup非全exit0保留，不扩大为原生或发行。
769工程输入r2 aggregate
`83e2e1b00ba4d373a407030c79538f8a5039347931236344315ad8b70844a5b7`；
唯一target连续归属本checkout，不clean、不并行Cargo。
uuid锁已从1.29.2更新1.29.3，声明仍1.29；新完整官方快照37包／113声明全部通过，
取代前批的最新性UNKNOWN，不改写其registry失败。该生命周期批当时桌面锁定，
GUI操作／截图0；后续新MCP包的解锁原生观察见本页顶部，不改写当时事实。

独立Zmodem peer交叉联调当前候选已完成实现与源码复核，基线`ac7ec43`，见
[ADR0158](adr/0158-independent-zmodem-peer-matrix.md)与
[进行中记录](testing/records/2026-11-17-independent-zmodem-peers.md)。
当前冻结r7，765输入aggregate
`7ae00377c1eb95929710c7d8170d444ea293f8c27a3c8690cb83aa79bde3ede6`。
core七字段兼容106项通过；Rust夹具18库存／8默认通过，Python30通过。
Fermat限定批准r7原三文件，41项独立及当前控制全通过、P0–P3全0，
历史三P2已关闭并保留原件，已实际关闭。core由Peirce另限定批准并预编译复跑106项；
原件4,138项及r7补充1,714项离线复核限定批准，已实际关闭。
最终完整门禁`0/reaped/796.379603s`：普通Rust3419/0/62 ignored、14 rustdoc，
Python主523 run/3 skipped；94普通套件逐名库存相等、765输入前后不变。
持久原件见[623成员封存](testing/records/2026-11-17-independent-zmodem-peers-evidence/README.md)。
最终真实r7：lrzsz9／10、SexyZ8／10；batch三文件分别审核／保存、取消、
CRC16／CRC32首个完整ZDATA及同shell继续输入有通过，空文件／缺OO失败保持OPEN。
更早lrzszr6一次10／10不证明可重复稳定；旧全流marker不证明CRC帧格式，已改为
审核后有界首帧完整CRC向量匹配。完整产品、FILE-05、三平台原生和发行不关闭。
本轮官方依赖复查42／113声明通过、71项registry相关失败，后次有界复查超时，
完整最新仍UNKNOWN。唯一target连续归属本checkout，不clean；没有新增用户chat／worktree。
工程`de9768c183c22f1051baabd529600667697247a1`已普通提交／推送，三方SHA一致、
读回干净；765输入／623成员精确Git绑定通过。按原件核对回收六目录、
3,087文件／232,321,717逻辑字节，target及正常包摘要保持。
所有五位作者／reviewer已关闭，旧work副本不能继续使用；
后续从[交付原件](testing/records/2026-11-17-independent-zmodem-peers-evidence/delivery/README.md)接续。
同源码Windows OpenSSH44013808220及API44013808184已success，
Quality44013808155现已三平台completed/success；Windows／macOS／Ubuntu普通Rust
3406／3419／3412通过、0失败，各14rustdoc，Python523 run、skip50／3／3；
macOS／Linux真实OpenSSH各18通过。原始ZIP／artifact已取得，
新非作者Feynman离线5,091＋16检查通过、限定批准、P0–P3全0并已关闭。
207成员终态封存见[精确CI](testing/records/2026-11-17-independent-zmodem-peers-evidence/ci-completion/README.md)，
765旧工程Git输入相符；不扩大到当前隧道增量、原生或发行。

Windows真实OpenSSH修复工程`660e90d6f7c7111853db7b73f4ca2344f633700d`
已普通提交／推送，local／tracking／remote三方一致且读回干净。
765工程输入与50成员修复原件的精确Git绑定`0/reaped/2.714595s`。
仅4个Python文件修复有界settle及argv0双空格兼容，765输入aggregate
`fb78496b8d0b22bd6fc38da46df994d16c144d1f040f83ff468a98c49ff633af`。
专项96 run／0失败／1 native跳过，Windows相关整合279 run／0失败／3跳过；
新非作者Copernicus限定批准、P0–P3全0，独立49项通过且已实际关闭。
修复后最终完整门禁r2已`0/reaped/731.529731s`：Rust3407/0/60 ignored、
14 rustdoc、Python501 run／3 skipped；765输入前后无漂移。
真实Windows OpenSSH `43997403565`和同源码独立复跑`43998970900`
均completed/success，直接API`43997403484`也success；
Quality`43997403533`三平台已completed/success：Windows／macOS／Ubuntu普通Rust
3394／3407／3400通过、0失败，ignored58／60／61；各14 rustdoc，
Python主501 run、skipped38／3／3。macOS／Linux实际OpenSSH interop各18项通过。
新非作者Darwin复核两次SSH与API原件，4018离线检查通过、P0–P3全0，
限定批准且已实际关闭；此复核不覆盖Quality。
首个SSH成功原件已核对21原对象、20非master自然终态、4个PowerShell自然exit0，
完整census、仅master存活的seal及最终Job空／handle0／临时私钥目录删除。
从[本批记录](testing/records/2026-11-17-windows-openssh-monitor.md)及
[修复证据](testing/records/2026-11-17-windows-openssh-monitor-evidence/repair/README.md)接续。
原始ZIP、digest、三平台逐名计数及关闭的reviewer见
[精确CI终态](testing/records/2026-11-17-windows-openssh-monitor-evidence/ci-completion/README.md)；
510成员封存与765工程输入离线绑定通过，不重放产品测试。
原`43990824640`整体FAIL保持，首次坏census的精确子条件UNKNOWN；
不从事后21等于21或新成功推定旧失败已查明。
首版Quality`43990824137`已三平台success；新非作者Faraday复核原件、限定批准，
已实际关闭。首轮168成员及修复50成员archive均保持原字节。

桌面当前已可用。同一正常5d2df2f包的单窗／空连接库已取得10组原生AX／JPEG，
三推荐主题英文工具栏设置及语言入口完整可见，新非作者Hume限定ship、已关闭，
见[原生子集](testing/records/2026-11-17-native-toolbar-evidence/README.md)。
原隔离进程正常exit0/reaped；退出后AX读取额外启动的同包进程按身份清理，
其树排除。紧凑尺寸未证实改变，旧P2余集、IME／辅助技术和完整矩阵继续OPEN。
已再回收修复review／stage及原生runtime共3目录、68文件／3,223,084字节；
正常包6文件和唯一target目录身份保持。其他新原件待Git绑定后回收。

Windows 远端只读监控已整合：独立平台身份、固定 PowerShell 5.1 JSON、严格解析、
按项缓存、CPU gauge／未知指标、工作集、端口、三主题双语与带年龄的 AI 缓存。
基线 `4209e272260aff6374e6216423ce8e0157bea2f4`；工程
`5d2df2fc5ac8566fe11182b7f4337076296dfa54` 已普通提交／推送，
本地／tracking／远端三方一致、读回干净。540 成员／758 输入的精确 Git 绑定通过，
`0/reaped/2.856026s`，不是仅以 HEAD 或编译缓存代签。
设计见 [ADR0156](adr/0156-windows-read-only-monitor.md)，使用见
[Windows 监控](product/WINDOWS_MONITORING.md)，实际结果见
[本批记录](testing/records/2026-11-17-windows-read-only-monitor.md)。

两处独立发现已修正：SSH channel-open 后发送前再次核对 generation；
Windows 资源对照独立枚举接口／固定卷并拒绝稳定资源漏报，变化不确定则 HOLD。
源审 r3 限定 APPROVE、P0–P3 全 0；功能／工装非作者最终也限定 APPROVE、P0–P3 全 0。
真实 Darwin SSH 15 项、Linux 恢复 2 项已通过并清理自有运行资源。
首次完整门禁 r1/r2 在新版 Clippy 的测试 helper 告警停止，原失败保留；
三处 helper 等价改用 as_chunks 后，最终 r3 冻结 758 输入，aggregate
`6759f672ae1efb83f6a400145109ee9bdc75ed192e2b7647813a252a1eded210`，
最终完整门禁 `0/reaped/813.820404s`：普通 Rust 3407/0/59 ignored、14 rustdoc，
app1398/0/2、session404/0/4、Windows routing9/0/1；Python405 run/2 skipped，
包装与内嵌 helper 单列。93 普通套件及 rustdoc 声明／逐名／摘要相等，
app1400、session408、routing10 的精确二进制独立库存也逐名相等，758 输入前后不变。
正常 release build 和 arm64／minos15.0 包结构已通过；当时未启动／安装，
后续限定原生运行见本页顶部的新记录，仍未安装。

精确 Windows workflow `43972365007` 已 completed/success：
Server2025 AMD64／PowerShell5.1.26100.33648 的生产命令、独立 Win32 对照及认证路由 replay
步骤通过。原 artifact 14279316541 的 46,825 字节 ZIP 与 GitHub digest 相等；
34 原件复核五个 cmd→PowerShell 的原对象自然终态／exit0、fixture 终态、
4 自有双栈端点／2 排除连接、3 稳定接口和2固定卷，全部命令与当前源码逐字节相等。
Quality `43972364934` 三平台已全部 completed/success：
Windows／macOS／Ubuntu 普通 Rust 分别3394／3407／3400 passed，failed均0，
ignored为57／59／60；各14 rustdoc，Python主405 run，skipped分别37／2／2。
91成员精确CI封存与758 Git输入绑定通过，`0/reaped/2.423535s`；
逐项结果和边界见[精确CI终态](testing/records/2026-11-17-windows-read-only-monitor-evidence/ci-completion/README.md)。
Windows lab实际111 run＝108通过＋3跳过。新增非作者Hypatia仅复核API原件／replay，
102项离线复算通过，限定APPROVE、P0–P3全0；独立Windows执行／测试重跑均0，已实际关闭。
真实 Windows OpenSSH、原生桌面和发行继续单独验收；isolated-ssh 此次 skipped，
仅手动前置检查，明确 HOLD。该API批结束时原生检查为Mac锁屏且自动解锁失败，
GUI操作／截图0；后续同包10组原生子集见本页顶部，不改写当时失败。
API／replay和包结构不扩大成原生验收。

## 精确已交付基线

监控栈修复工程 `bbd4eaccfa8bba2feb487ff43e0423567428bc82` 已推送；
Quality `43955379234` 三平台 completed/success，37 成员终态封存与 731 Git 输入绑定通过。
Windows／macOS／Ubuntu 普通 Rust 分别为 3312／3325／3318 passed，failed 均 0，
ignored 为 56／58／59；app 为 1364／1375／1376 passed、各 2 ignored；各 14 rustdoc。
Python 主 discovery 各 293 run，skipped 为 34／2／2；包装与 helper 独立计数。
[精确 CI](testing/records/2026-11-17-monitor-render-stack-evidence/ci-completion/README.md)
只签该工程；原 UDP `43945988599` 栈溢出失败及更早各批边界保持。
已完成编辑器、UDP、隧道、文件发布等阶段从[本日历史](HANDOFF_HISTORY_2026-11-17.md)
和各自测试记录读取，不重放未变宿主测试或旧 CI。

## 不变合同与交付方式

- 真实原生 GPUI Kit，只管理远端 SSH；app／core／session／ai 分层，阻塞 I/O 离开 UI 线程。
- Frost「霜白」、Graphite「曜石」、Lavender「雾紫」和 System／Light／Dark 全保留；
  新主题扩展 registry、Palette、形状和 chrome token，业务代码不按主题 ID 分支。
  设计遵循[原生合同](design/HALLMARK_NATIVE.md)。
- AI 上下文发送与命令／文件动作分别显式审核，不能自主执行；host key 变化 fail closed。
  凭据默认短暂驻留，显式保存只用 OS store 或认证加密 vault，不写明文或主密码。
- 保留 UNKNOWN、quarantine、pending mutation 与 close hold，不自动重放未知写入。
- 直接 registry 依赖只用 x.y，Cargo.lock 保留 patch；workspace 集中声明最低 Rust
  `1.100`，不 pin 精确 toolchain。本机已观察 Rust/Cargo1.100.1；zip锁9.6.1、
  声明9.6，uuid锁1.29.3、声明1.29。
  2026-11-17本批最新完整官方metadata快照37包／113声明全部通过；
  前批部分失败保留，不扩大到间接依赖、Actions或未来版本。
- 用户已授权及时普通提交／推送和 tag Releases、本地 Podman 联调；不含覆盖安装或遥测。
  当前整合分支已收口为 `main`；不强推，读回三方 SHA。
  `origin/main` 独立状态文档不直接覆盖。
- 按批次并行实现、专项、新非作者复核，关闭发现后冻结，一次最终完整门禁；
  源码、CI、真实联调、原生、发行分开。及时关闭自有 agent、核对原件后回收自有副本。

## 当前资源与下一步

1. Windows 本批已推送，本机完整门禁、两位非作者源码／功能复核、精确库存和Git绑定通过；
   API workflow与Quality43972364934三平台成功、原job／API原件封存通过，
   新非作者API回执复算批准且已关闭。维护从精确记录接续，不重复未变工程全门禁。
   本批真实OpenSSH修复已推送，两次精确SSH及API工作流成功；
   Quality43997403533三平台、两次真实SSH及新API已成功，原件复核批准并封存；
   首轮FAIL和首次坏census子条件UNKNOWN保持，不重复未变工程门禁。
2. 按[路线](ROADMAP.md)继续更多 Windows SSH 错误／取消矩阵、独立 Zmodem peer、外部 AI／MCP、
   隧道与同步、原生矩阵及六目标发行；完整产品目标不标 complete。
3. 英文工具栏已有单窗空连接库三推荐主题的限定原生批准；
   继续旧P2连接上下文余集、真实紧凑尺寸、双语／焦点／IME／辅助技术。

本批验证生成的 Cargo target、日志和临时回执在资源清理阶段按来源核对后回收，
新主机接续时从 `main` 重新构建，不能把本机缓存当作当前源码验收。
归属为当前 checkout，连续使用不 clean；切换源码归属先依
[共享 target 合同](testing/SHARED_TARGET.md)失效本项目产物并核对编译库存。
当前本批正常包为 `work/mcp-scrollbar-native-20261117/package-r1/KeelShell.app`，
绑定上述r1冻结777输入，app SHA
`cb963bbce61dd5af79770064a98c61ba524bc8fcaeed8e32a82e6392041c456b`，
真实SSH／SFTP文件审核与读回、命令拒绝后已正常退出，未安装。
主封存内`scrollbar-native/normal-build-final-test-differences.json`记录最终r2三测试差异；
展开副本只保留包，原图和回执从Git archive读取，不将原未提交manifest改写成新commit。
前批包 `work/mcp-client-native-20261117/package-r1/KeelShell.app`，
精确f910e001，11组空授权原图限定保留，未安装。
前批包 `work/windows-monitor-delivery-20261117/package-r2/KeelShell.app` 仅保留为旧验证原件，
manifest 绑定精确工程5d2df2f，五个应用文件与提交前包逐字节相等，
arm64／minos15.0 结构检查通过，本次已在独立目录运行并正常退出，未安装。
本批CI／API原件从上述[精确CI封存](testing/records/2026-11-17-windows-read-only-monitor-evidence/ci-completion/README.md)读取，
推送、正常包、回收与非作者API报告从[交付封存](testing/records/2026-11-17-windows-read-only-monitor-evidence/delivery/README.md)读取。
`work/windows-monitor-finalize-20261117/`保留文档推送读回与最终自有副本清理回执。
CI／reviewer和交付父目录中的工作副本仅供Git绑定后回收，不作为维护入口；
该交付目录仅需保留上述当前正常包，唯一target继续保留。
六份专用副本已按原 SHA 回收，886,506,992 字节；再以精确 Git 原件核对回收
1,968 文件／106,004,384 字节及7自有目录，包括原集成／review／oracle／stage 和旧 CI 副本，
这些旧路径不可继续使用；9个辅助原件已纳入69成员交付封存。
本轮所有作者／reviewer 均已实际关闭，正常包六文件摘要及 target 目录身份前后不变。
target 和其他任务资源保留。
旧包与旧路径只描述历史，不把已回收路径当当前入口。
本批MCP源码/原图的展开维护入口已转至Git归档；最终docs-only推送及其核对/回收
由`work/mcp-client-finalize-20261117/`保留小型实际回执，正常f910包和唯一target保留。

本次真实Windows SSH／工具栏文档`c088062baacc0c44ccfbc98de2a817fbc2a62869`
已普通推送并三方SHA读回一致、工作区干净。
[本次交付封存](testing/records/2026-11-17-windows-openssh-monitor-evidence/delivery/README.md)
保存65成员／146,313字节，包含最后42个辅助原件、工装失败及推送／清理回执；
离线复核`0/reaped/0.192644s`。先以精确Git原件回收5目录、
827文件／17,535,741字节；剩余展开副本的唯一维护入口现均在Git archive，
再按精确字节核对回收，不从旧work路径续接。
`work/windows-ssh-finalize-20261117/`保留最终文档推送与余下清理回执，
正常包和唯一target继续保留，8位本批自有agent均已实际关闭。
## 2026-12-27 当前接续补充

P1-04ac 与 P1-04ad 的实现和英文原生回环已记录在本轮记录。中文原生流程在启动观察阶段停止，不能计为双语通过。本轮 `scripts/check.py` 已退出码 0 完成。Quality 第二次运行已完成，四个平台作业均成功，但回执绑定到基线提交，不能替代当前改动提交后的 CI。P1-04ae、P1-04af、P1-04ag 的 R25 私有候选仅完成静态复核，不能直接写入主源码。R25 候选要求 old/new 串行冷构建、精确测试清单和 301 秒隔离等待，任何未核定来源或权限状态都保持 UNKNOWN。
