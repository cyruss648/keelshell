# 2026-12-26 全量评审改造进度记录

## 2026-12-27 文件写入结果和片段预览

[第 23 轮](2026-12-27-mcp-write-outcomes-and-fragment-preview.md)从 `5ced9967` 接续。P1-04aa 复现了零修改请求误入待核对状态，
在写入通道协商处增加明确的拒绝原因。P1-04ab 解释授权前的转义并核对已分享的原文。
工作区通过 3,825 项，另验 24 项 OpenSSH 和 24 项实装回环。[验收回执](2026-12-27-mcp-write-outcomes-and-fragment-preview-evidence.json)保留各层范围。
下一步按[第 11.10 节](../../REMEDIATION_PLAN.md#1110-p1-04-审核和授权反馈)验证临时反馈与真实伴随进程的重授边界。

## 2026-12-27 审核原文和授权反馈

[第 22 轮](2026-12-27-mcp-review-and-grants.md)接续 `a6a23df8`。P1-04x 至 P1-04z 修复预览歧义、授权状态和无效配置提示。
12 项新增用例全部通过。保留命令按钮遮挡、过高面板让滚动测试失去前提和中断未获证的记录。
工作区 3,822 项通过。macOS 和 Linux 合计 24 个实装回环均通过。macOS 授权窗口 4 轮通过，
另两次拖动定位未完成，均确认撤权与退出。Linux 外部客户端主动关闭仍未证实。
见[分层回执](2026-12-27-mcp-review-and-grants-evidence.json)。后续按[第 11.10 节](../../REMEDIATION_PLAN.md#1110-p1-04-审核和授权反馈)
分别处理写入前能力拒绝和草案片段的转义说明。

## 2026-12-27 实装拒绝与 Unix 信号

[第 21 轮](2026-12-27-cli-auth-and-ipc-signals.md)接续 `2c3560c8`。本机 3,810 项通过、91 项忽略。
macOS 和 Linux 各运行 8 项常规实装、2 项响应头前取消、2 项认证拒绝。两个 Unix 平台各通过
19 个独立 IPC 测试，含复跑每端共 31 次。单独保留[验收摘要](2026-12-27-cli-auth-and-ipc-signals-evidence.json)。
上一轮 Windows 进程回收见[提交后记录](2026-12-27-cli-review-and-abort-cleanup.md#提交后的跨平台验收)。
本轮 Windows 401 须按新提交核对。接续按[授权反馈](../../REMEDIATION_PLAN.md#1110-p1-04-审核和授权反馈)推进。

## 2026-12-27 CLI 审核与强制中止

[第 20 轮](2026-12-27-cli-review-and-abort-cleanup.md)从 `4baded5c` 继续。
[第 19 轮的 Windows x64 作业失败](2026-12-27-ai-window-and-request-retirement.md#提交后的跨平台验收)。
在原有审核范围、可读性与开关回读五项之外，增加 P1-04t 进程强制中止。
两架构实装步骤、受控进程夹具、API 负向矩阵和原生窗口分别计数。保留首轮网关的部分失败。
本机 3,807 项通过、89 项忽略，41 项窗口专项逐项核对。20 次实装回环、32 项第二轮网关观察、
6 组 macOS 开发包操作与 24 轮受控审批均独立记录。4 次窗口尝试未通过。
单列 9 次读取中断，另用只观察接收端的夹具核对 3 次直连中断与 3 次正常终答，均无认证 EOF。
下一轮按[进程回收与重连](../../REMEDIATION_PLAN.md#119-p1-04-外部客户端进程边界)
接续，先核对新提交的两架构 Windows 作业。详见[分层回执](2026-12-27-cli-review-and-abort-cleanup-evidence.json)。

## 2026-12-27 窗口审核失效和实装报文

接续 [af5ba844 的原生门禁](2026-12-27-mcp-and-cli-cancellation.md#提交后的原生门禁)，
第 19 轮 P1-04k 至 04n 见[分层记录](2026-12-27-ai-window-and-request-retirement.md)。
首个候选通过旧的安装回环后，实际窗口的 Codex 请求暴露了未检查的嵌套工具声明。
第二个候选将工程输入固定到 765 项，冷构建 707 项，AI 输入 49 项。
macOS 和 Linux 合计 20 份推理回执均通过审核正文校验，另有 2 项认证拒绝测试。
真实网关 24 项 API 和 8 项 CLI 观察通过。Linux 的 Claude Code 多输出文字，格式偏差单列。
本机工作区 3,791 项通过、89 项忽略，新增窗口测试 29 项、加强 1 项。OpenSSH 24 项、
打包 57 项及开发包更新助手 12 项通过。macOS 原生窗口通过 6 组，另列 7 次 Agent 失败。
外部 Codex 的发现仍受阻。首个候选的 24 轮授权及 9 轮中断单列，详见
[分层回执](2026-12-27-ai-window-and-request-retirement-evidence.json)。
后续从 P1-04o 至 04s 接续，分别处理审核范围、滚动、单位、空白捕获和开关歧义。
三个客户端协议、桌面观察、外部授权及发行各按自身入口核对，不能复用旧候选的结果。

## 2026-12-27 授权回读和提前取消

接续 `cce5914c`，第 18 轮 P1-04h 至 04j 完成[专项复验](2026-12-27-mcp-and-cli-cancellation.md)。
验证同文重新捕获、不同连接隔离、真实伴随进程挂起期间的监听失效和两款实装 CLI 在响应头前取消。
本机 Rust 3,756 项通过、89 项忽略。两平台合计 16 项实装回环、2 项认证拒绝和 4 项提前取消通过。
另有 24 项 OpenSSH、57 项打包和 12 项开发包更新助手通过。外部服务、图形桌面和发行验收单列。
独立复核新增 P1-04k 至 04m，分别跟踪停止后的请求状态、旧取消按钮和跨窗口配置失效。

## 2026-12-27 监听异常与重开审核

接续 [11f9a2ce 的原生门禁](2026-12-27-mcp-retirement-and-agent-review.md#提交后的原生门禁)。
P1-04f 至 04h 补齐监听停止、授权回执和窗口重开时序。先复现旧按钮被接受、勾选状态过期和
双语提示不完整，再核对提交前后、重开前后和两条不同连接的状态。完整输入与分层结果见
[第 17 轮记录](2026-12-27-mcp-listener-and-grant-review.md)与[设计决定](../../adr/0179-mcp-listener-and-grant-review.md)。
本机 3,756 项通过、89 项忽略。两平台安装回环 16 项和认证拒绝 2 项通过。
受控审批 24 轮、中断 9 轮。macOS 原生窗口 2 组授权及撤销通过，另留一次英文界面尝试失败。
真实网关结果归入第 16 轮。重开审核中的非空目录和捕获片段回读见第 18 轮。

## 2026-12-27 撤权与 Agent 分步确认

父版本 `d2fe8c55`。P1-04a 至 04e 补入跨窗审核失效、监听器与后台任务释放、
原文过期和旧按钮回调。新增 10 项 Agent 结果测试，专项共 27 项通过。AI 输入变更后
分别实测 16 项安装回环、2 项认证拒绝和 32 项真实网关观察。第 16 轮全仓 3,748 项通过、
89 项忽略，另有 24 项 OpenSSH 和 57 项打包检查。macOS 双语 8 组问答与 2 组撤权通过。
两款 CLI 的受控审批独立复验 24/24。Claude Code 一次性观察端 3/3 捕获取消通知，未观察到主动 EOF。
见[失败、复验与剩余工作](2026-12-27-mcp-retirement-and-agent-review.md)。

## 2026-12-27 安装审核与跨窗口清理

基线 `b853ade5`。三条初始回归与两条回执次序回归先失败，修复后更新和窗口专项 146 项通过。
macOS 助手副本曾在启动后提前以信号 9 退出，加入双向就绪和授权交接后重验。
详见[安装与移交记录](2026-12-27-installation-review-and-handoff.md)。外部客户端撤权时的任务回收、
状态翻译和跨窗定位见[下一切片](../../REMEDIATION_PLAN.md#116-p1-04-外部客户端停用和窗口退出)。

## 2026-12-27 退出与初始化

父版本 `9a219dc2` 的 Ubuntu x64 初始化退出断言失败。修复后第 14 轮全仓 3,658 项通过、
89 项忽略，macOS 八组问答与两组 MCP 控件完成。Linux arm64 同组 1,080 次进程实验全部通过。
外部客户端新构建完成 24 次受控决策与 6 次中断。详情见[退出与初始化](2026-12-27-quit-and-mcp-startup.md)
和[独立脱敏回执](2026-12-27-quit-and-mcp-evidence.json)。安装失败与审核绑定按 P1-05a 至 P1-05c 跟踪。

## 2026-12-27 接续

P1-04 已进入分平台验收。Codex 0.180.0 和 Claude Code 2.1.358 在 macOS 与 Linux arm64
通过安装回环、隔离和真实网关成功及首段取消。三种 API 协议按同一版 AI 输入复测 24 项。
全仓门禁第 6 轮通过。额外启用的 24 项 OpenSSH 通过，外部 Claude Code 与 Codex
在对应平台分别确认未授权拒绝。参见[安装验收记录](2026-12-27-local-agent-acceptance.md)、
[协议与 CLI 回执](2026-12-27-local-agent-evidence.json)和[本机门禁回执](2026-12-27-local-agent-gates.json)。
后续 [98b5584b 原生 CI](https://github.com/cyruss648/keelshell/actions/runs/52011247451)
已验证 Windows x64 和 ARM64 的实际 CLI、登录隔离和进程回收。
[外部客户端与桌面授权](2026-12-27-mcp-client-acceptance.md)记录直接伴随进程、外部调用、SFTP 实际回收和严格失败。
命令与文件的受控拒绝和模拟批准合计 24/24。Codex 中断通知 3/3，Claude Code 直连进程清理 3/3，
常驻中继严格实验 0/10。第 8 轮失败的 7 项已在第 10、11 轮及 3 组并发复测中通过。
[第 10、11 轮及客户端回执](2026-12-27-mcp-client-evidence.json)记录 3,638 项 Rust 通过、89 忽略、
脚本 569 项中 3 项跳过、独立 OpenSSH 24 项和打包回归 57 项。
下列历史计数和临时路径仅对应各自批次。

## 2026-12-26 批次

- 评审/改造基线：`f249aafb5fcb7f7591478c46edc27c8ebb1c351a`
- 首批改造提交：`1d21f8ccb72418566e6c6f9ce75bf568ab3e8217`，已推送 `origin/main`
- 第二批紧凑布局提交：`876a427db9145e2e0a2461e254858a6919ccd1ac`。文档回写提交：`fdd70ac765da3d54d596adc2b40a49b4bbdf6883`，后续证据修订提交 `eb4f60b17f9e97adac13eae045dda0afadad1fbd`，均已推送 `origin/main`
- 分支：`main`
- 工作树：启动时干净
- 目标：按全量评审结论维护可持续改造计划，并关闭当前环境可修复问题
- 主计划：[REMEDIATION_PLAN.md](../../REMEDIATION_PLAN.md)

第二批布局切片提交为 `876a427db9145e2e0a2461e254858a6919ccd1ac`，完整门禁已在该源码上通过。

## 评审结论摘要

当前未发现已确认的 P0/P1 源码缺陷。SSH/SFTP、终端、文件、监控、隧道、AI 和 MCP 工程实现较完整，安全审核和 fail-closed 边界明确。

仍开放的产品目标包括三平台原生主路径、AI 流式体验、真实供应商和外部 MCP、Zmodem strict `OO`、拖放、辅助技术、隧道长流程、发行签名公证和安装升级回滚。窄窗口的文件区、连接列表和会话标签已达到 S1 工程证据，不能代替原生桌面验收。

## 当前验证证据

| 命令/证据 | 结果 | 范围 |
| --- | --- | --- |
| `python3 -B scripts/check.py` | 本批当前源码完整阶段完成，`CHECK_EXIT=0`，`/tmp/keelshell-p1-03-gate-r3.log`，所有阶段到达终点且无失败结果 | Python、Rust、Clippy、controller 和 workspace 测试 |
| Python discovery | 546 passed，3 skipped | 本地工具和夹具 |
| workspace Rust 主测试 | `cargo test --workspace --locked -- --test-threads=4` 聚合 3544 passed，0 failed，82 ignored；应用测试套件 1443 passed，0 failed，2 ignored | 当前源码，非完整原生验收 |
| core/session 定向测试 | 改造前 684 passed，0 failed，4 ignored。改造后聚焦测试 687 passed，4 ignored | SSH/SFTP/forwarding 核心库和 host 校验 |
| AI/MCP 定向重跑 | P1-03 focused suites pass。`provider_matrix` 2/2、`provider_stream` 10/10、`provider_http` 17/17、`local_agent_process` controlled integration complete、app `local_progress` 6/6、`command_review_target` 9/9 | Loopback/owned fixtures 不能代替真实负向供应商或真实 CLI |
| P1-03 真实网关回执 | 正向六项与负向六项均实际 `1 passed`，三协议逐项运行，日志分别为 `/tmp/keelshell-p1-03-real-gateway-20261226.log` 和 `/tmp/keelshell-p1-03-real-negative-20261226.log` | endpoint 为显式配置的内网端点（基础路径 `/v1`）。负向结果为 401 拒绝、429 限流、404 非法模型路由、200 空响应、客户端 Timeout、收到流式首段后的本地 Cancelled。密钥未写入日志。供应商是否在 timeout/cancel 后停止处理仍未知 |
| Git 状态 | `HEAD` 为 `a57e210dda7456f43ccd2a51175870f214b66ac9`，改造工作树未提交，未推送 | 当前源码来源与可回滚边界 |

## 已发现并处理的稳定性问题

### AI Unix socket

- 测试：`crates/keelshell-ai/src/local_agent/process/unix_cleanup_tests/socket_tests.rs`
- 现象：一次运行在 non-blocking `read_to_end` 处收到 `WouldBlock`
- 重跑：通过
- 分类：P2 测试稳定性
- 处理：响应端在观察 nonblocking gap 后切回 blocking 模式，再有界读取完整 EOF。AI 聚焦测试重复 20/20 通过。

### MCP EOF 捕获

- 测试：`crates/keelshell-mcp/tests/ipc_transport.rs:735-750`
- 现象：一次运行在 100ms deadline 内未观察 stdout EOF，进程已退出并回收
- 重跑：通过
- 分类：P2 测试稳定性
- 处理：输出观察期限从 2 秒调整为仍有界的 5 秒，清理预算保持独立的 1 秒。MCP 聚焦测试重复 20/20 通过。

## 本批进度

| ID | 状态 | 记录 |
| --- | --- | --- |
| P3-01 | CLOSED | 主计划、PROJECT_STATUS 和 ROADMAP 已链接本记录，并已绑定改造提交 `1d21f8ccb72418566e6c6f9ce75bf568ab3e8217` |
| P2-07 | PASSED_S1 | 两项时序修复已完成，AI/MCP 聚焦测试各重复 20/20 通过。应用整包并行运行达到 1436 passed / 2 failed / 2 ignored，两个失败用例逐项复跑通过，归类为共享 fixture/GPUI 时序抖动 |
| P1-02 | PASSED_S1 | 新增 `ProviderStreamDecoder`、三协议 fixtures、`with_streaming` 预览绑定、bounded Tokio runtime bridge、delta revision/target/取消/脱敏门禁和审核态锁定。AI crate 212 passed / 10 ignored，provider_stream 8 passed，app command_review_target 8 passed、local 119 passed / 2 ignored、api 11 passed，`scripts/check.py` 完整阶段完成，Clippy、workspace 3533/0/73 和 focused exact `stream=true` 断言通过 |
| P2-02 | PASSED_S1 | 工具栏、连接列表、会话标签和文件区具备有界横向滚动或窄宽度约束，新增 480×580 文件区与标签测试，workbench 专项 13 passed |
| P3-02 | PASSED_S1 | core 导出共享 host 校验，session 直接复用并增加边界测试。core/session 改造后聚焦测试 687 passed，4 ignored |
| P3-04 | CLOSED | [ADR0171](../../adr/0171-ai-knowledge-sync-boundary.md) 固化本地优先、显式导入、冲突处理、权限不继承和不恢复旧 SSH 授权的设计边界 |
| P1-01 | BLOCKED_EXTERNAL | 需要 Windows/Linux 实体桌面和完整 macOS 矩阵 |
| P1-03 | PASSED_S3 | 当前网关三协议正向与客户端可见负向矩阵已取得 S3 回执。Timeout/Cancelled 仅代表客户端边界，供应商停止处理仍未知 |
| P1-04 | IN_PROGRESS | 两平台真实 CLI 已覆盖。Windows 原生、外部 MCP 客户端与完整桌面分别记录 |
| P1-05 | BLOCKED_EXTERNAL | 需要签名、公证、六目标安装和升级环境 |
| P2-01 | HOLD | strict `OO`、空文件和三平台原生仍未关闭 |

## 第二批本地布局切片

- 改动文件：`crates/keelshell-app/src/files/view.rs`、`crates/keelshell-app/src/files/workspace_layout_tests.rs`、`crates/keelshell-app/src/workspace/library_view.rs`、`crates/keelshell-app/src/workspace/tests/session_tabs.rs`、`crates/keelshell-app/src/workspace/view.rs`。
- 生产改动：文件浏览主体增加 `min_w_0()`，连接列表和会话标签横向滚动面增加轴向限制。
- 新增验证：480×580 文件区几何和远端表格滚动 1 项通过，480×580 会话标签和活动关闭控件可达性 1 项通过，workbench 专项 13 项通过，app 严格 Clippy 无警告。
- AI 流式切片：已完成三套供应商事件解码、Responses reasoning summary/Anthropic thinking 丢弃、非 SSE JSON 受控回退、runtime bridge 增量事件、背压、取消、凭据脱敏和审核态 UI。流失败或取消会清理半截正文，迟到 delta 不能修改新请求。当前网关三协议成功路径与客户端可见负向矩阵已取得 S3 回执，真实 Local Agent CLI 和原生桌面仍未验证。
- 当前状态：P2-02 继续为 `PASSED_S1`，P1-02 为 `PASSED_S1`，P1-03 为 `PASSED_S3`。本批完整 `scripts/check.py` 已返回 0，后续负向矩阵回归日志为 `/tmp/keelshell-p1-03-real-negative-20261226.log`。

### 2026-12-26 / P1-02 AI 流式 S1 完整门禁（前一轮）

- Source SHA：`a57e210dda7456f43ccd2a51175870f214b66ac9`，改造仍保留在未提交工作树，未声称已提交或推送。
- Changed files：`keelshell-ai` 的流式协议、请求预览和 Provider runtime，`keelshell-app` 的 runtime bridge、AssistantPanel 增量状态与审核态 UI，以及对应测试和状态文档。
- Commands and counts：`python3 -B scripts/check.py` 完整阶段完成，Python `546 passed / 3 skipped`，workspace `cargo test` 聚合 `3533 passed / 0 failed / 73 ignored`，应用套件 `1439 passed / 0 failed / 2 ignored`；readiness、observer、small-stack controller 全部完成并输出全场景通过。随后 `git diff --check` 与 `cargo fmt --all -- --check` 通过。
- Highest evidence layer：S1 工程证据。loopback fixtures、受控 JSON fallback、bounded bridge 和 headless 审核态不能代替真实供应商、Local Agent 实际增量事件或三平台原生桌面。
- Passed：P1-02 `PASSED_S1`，协议 fixtures、decoder、streaming request binding、runtime backpressure、取消、脱敏、迟到事件隔离和审核锁定均已绑定当前工作树。
- Failed/skipped/ignored：workspace 聚合有 73 个 ignored，应用 2 个 ignored，真实供应商、真实 CLI 和原生桌面场景仍按外部边界保留。
- Remaining boundary：真实 Chat Completions、Responses、Anthropic Messages 供应商矩阵，Local Agent 增量事件，Windows/Linux/macOS 原生桌面和发行环境仍未关闭。
- Commit/push：未提交，未推送。用户要求的是持续改造与验证，本次保留可复核工作树。
- Rollback/evidence paths：`/tmp/keelshell-p1-02-gate-r3.log`，当前工作树改动与测试 fixtures 保留。

## 下一轮执行顺序

1. 保持当前源码和证据提交在 `main` 与 `origin/main` 同步。
2. 保持 P1-03 当前网关负向矩阵的 S3 回执与客户端边界记录，同时推进三平台、外部客户端和发行环境的 `BLOCKED_EXTERNAL` 或 `HOLD` 项。
3. 按[安装验收记录](2026-12-27-local-agent-acceptance.md)继续平台和外部客户端验证。

### 2026-12-26 / P1-03 真实负向矩阵

- Source SHA: `a57e210dda7456f43ccd2a51175870f214b66ac9`，测试与文档改动仍保留在未提交工作树，未推送。
- Changed files: `crates/keelshell-ai/tests/real_provider_http.rs` 增加每个场景独立 endpoint/model/key 的 ignored 真实验收。拒绝、限流、超时、取消、空响应和非法模型路由均逐协议运行，凭据只从本次 shell 环境变量读取。
- Commands and counts: `real_gateway_negative_rejection`、`real_gateway_negative_rate_limited`、`real_gateway_negative_timeout`、`real_gateway_negative_cancelled`、`real_gateway_negative_empty_response`、`real_gateway_negative_model_error` 各 `1 passed`。每个测试内部覆盖 Chat Completions、Responses、Anthropic Messages 三个协议，共 18 个协议场景。脱敏日志为 `/tmp/keelshell-p1-03-real-negative-20261226.log`。
- Real gateway matrix: 错误 key 得到三协议 `HTTP 401` / `Authentication`。限流模型 `openai/gpt-6.3-astra` 得到三协议 `HTTP 429` / `RateLimited`。非法模型 `__keelshell_invalid_model__` 得到三协议 `HTTP 404` / `UnsupportedEndpoint`，这里表示 invalid-model route rejection，不把 404 称为解析层 `InvalidResponse`。空响应三协议 HTTP 200 后均由客户端解析为 `EmptyReply`。超大输出预算在 900ms 客户端 deadline 下三协议均为 `Timeout`。取消场景在三协议均收到真实流式增量后再取消，均为客户端 `Cancelled`。
- Full gate: 当前源码 `python3 scripts/check.py` 返回 `CHECK_EXIT=0`。Python `546 passed / 3 skipped`，workspace `3544 passed / 0 failed / 82 ignored`，app `1443 passed / 0 failed / 2 ignored`。完整日志为 `/tmp/keelshell-p1-03-gate-r3.log`，其中保留一条非致命 linker warning `__eh_frame section too large`。
- Highest evidence layer: 真实网关请求、HTTP 状态、协议解析和客户端错误分类达到 S3。`Timeout` 与 `Cancelled` 的实现语义是本地 deadline 和本地 HTTP future 取消，不能证明供应商已经停止推理或释放服务端任务。
- Passed: 请求的三协议拒绝、限流、空响应、超时、取消和非法模型路由负向矩阵。
- Failed/skipped/ignored: 真实测试仍按安全策略 `ignored`，只有显式设置六组 scenario 环境变量才执行。完整应用门禁不会自动访问该网关。供应商侧取消确认、服务端超时终止回执和 400 malformed-body 专用路由未声称通过。
- Remaining boundary: 真实 Codex/Claude 安装、外部 MCP、三平台桌面、发行安装，以及供应商处理是否在客户端中断后停止，继续开放。
- Commit/push: 未提交，未推送。
- Rollback/evidence paths: `/tmp/keelshell-p1-03-real-negative-20261226.log`，正向六项日志为 `/tmp/keelshell-p1-03-real-gateway-20261226.log`。

### 2026-12-26 / 本地可修复问题首批
- Source SHA: 改造前 `f249aafb5fcb7f7591478c46edc27c8ebb1c351a`，改造后提交 SHA `1d21f8ccb72418566e6c6f9ce75bf568ab3e8217`
- Changed files: AI socket 测试、MCP IPC 测试、`keelshell-core` host 校验、`keelshell-session/src/ssh.rs`、PROJECT_STATUS、ROADMAP、REMEDIATION_PLAN 和本记录
- Commands and counts: Python 546 passed / 3 skipped，app 主测试 1434 passed / 0 failed / 2 ignored，core/session 聚焦 687 passed / 4 ignored，workbench 13 passed，AI/MCP 聚焦重复 20/20，格式、严格 Clippy 和完整 scripts/check.py 阶段通过
- Highest evidence layer: S1，host 校验和测试稳定性。尚未提高到原生桌面或真实供应商层次
- Passed: P2-02、P2-07、P3-02 达到 `PASSED_S1`
- Failed/skipped/ignored: core/session 4 ignored，真实供应商和真实 CLI 仍 opt-in/ignored
- Remaining boundary: P1-01、P1-04、P1-05 为 BLOCKED_EXTERNAL，P1-03 已达到 PASSED_S3，P2-01 仍 HOLD。480×580 仅达到 S1，三平台原生紧凑窗口仍未验收
- Commit/push: 已提交并推送 `1d21f8ccb72418566e6c6f9ce75bf568ab3e8217`
- Rollback/evidence paths: 当前改动保留在共享工作树，冻结前不清理原件

## 每次更新模板

```text
### YYYY-MM-DD / <slice>
- Source SHA:
- Changed files:
- Commands and counts:
- Highest evidence layer:
- Passed:
- Failed/skipped/ignored:
- Remaining boundary:
- Commit/push:
- Rollback/evidence paths:
```

### 2026-12-26 / P1-03 真实供应商与 Local Agent 增量事件

- Source SHA: `a57e210dda7456f43ccd2a51175870f214b66ac9`，改造保留在未提交工作树，未推送。
- Changed files: `keelshell-ai` 的 `ProviderStreamDecoder` Responses reasoning summary/Anthropic thinking 事件兼容、三协议 provider matrix、真实供应商 streaming opt-in 测试、Local Agent protocol/progress/process typed delta；`keelshell-app` 的 runtime bridge、AssistantPanel LocalAskTextEvent 消费、目标绑定和新增 reducer 测试；本记录与状态文档。
- Real gateway evidence: 显式配置的内网端点（基础路径 `/v1`），model `group/mix-balanced`。`/v1/models` 返回 21 个模型。非流式 Chat Completions、Responses、Anthropic Messages 和流式三协议各自单独运行，六项均为 `1 passed`。结果只打印协议、模式、终态和回复字节数，密钥没有写入源码、文档、日志或 profile 元数据。账户身份未从网关接口暴露，未作推断。
- Rate-limit observation: 同一网关的 `openai/gpt-6.3-astra` 在三协议负向测试中稳定返回 `HTTP 429`，与错误 key 的 `401`、非法模型的 `404`、空响应、客户端 `Timeout` 和首段后的本地 `Cancelled` 一并写入负向矩阵。成功六项继续使用 `group/mix-balanced`。
- Deterministic matrix: `cargo test -p keelshell-ai --test provider_matrix --locked -- --nocapture` 为 `2 passed`，三协议组合覆盖 success、503 provider error、429 rate limit、empty、invalid model、timeout、cancel，并标注 `evidence=LOOPBACK`。
- Streaming fixtures: `cargo test -p keelshell-ai --test provider_stream --locked -- --nocapture` 为 `10 passed`。覆盖任意 HTTP 分块、UTF-8、三协议终态、Responses reasoning summary 丢弃、Anthropic thinking delta 丢弃、secret split、malformed/incomplete、8 MiB bound、SSE 和受控 JSON fallback。
- Local Agent/app focused evidence: `cargo test -p keelshell-ai --test local_agent_process --locked -- --test-threads=1` 的 controlled integration 输出 `local agent process integration: all assertions/scenario groups passed; no supplier CLI or model calls`。`cargo test -p keelshell-app local_progress --locked` 为 `6 passed`，新增测试验证首个 LocalAskTextEvent 增量绑定当前 target，取消后的迟到增量不改变回复。`command_review_target` 为 `9 passed`。
- Clippy/format/full gate: `cargo clippy -p keelshell-ai --all-targets --locked -- -D warnings` 和 `cargo clippy -p keelshell-app --bin keelshell-app --all-targets --locked -- -D warnings` 通过，`cargo fmt --all -- --check` 与 `git diff --check` 通过。随后 `python3 scripts/check.py` 返回 `CHECK_EXIT=0`，Python `546 passed / 3 skipped`，workspace Rust 聚合 `3544 passed / 0 failed / 82 ignored`，app `1443 passed / 0 failed / 2 ignored`。完整日志为 `/tmp/keelshell-p1-03-gate-r3.log`。
- Highest evidence layer: 当前网关成功路径与客户端可见负向矩阵达到 S3。loopback matrix、Local Agent owned process 和 app headless/reducer 证据保持 S1/S2。Timeout/Cancelled 不证明供应商停止处理，真实 CLI 与原生桌面仍未验收。
- Passed: 三协议真实非流式/流式成功、401 拒绝、429 限流、404 非法模型路由、EmptyReply、客户端 Timeout 和首段后的本地 Cancelled，协议解析和 Local Agent 增量事件工程链路。
- Remaining boundary: 供应商是否在客户端 timeout/cancel 后停止处理没有服务端回执。真实 Codex/Claude 安装版本、登录隔离、增量事件和跨平台清理仍未验证。三平台桌面与发行链仍开放。
- Commit/push: 未提交，未推送。
- Rollback/evidence paths: `/tmp/keelshell-p1-03-real-gateway-20261226.log` 保存脱敏真实六项输出，`/tmp/keelshell-p1-03-focused-20261226.log` 保存 focused suite 汇总。原始源码改动保留在共享工作树。

## 证据边界

本记录不把历史 `docs/PROJECT_STATUS.md` 中的 `49f46b7` 基线作为当前源码状态，不把历史 CI 结果扩大到当前提交，不把 loopback、headless GPUI 或单一 macOS 观察扩大到三平台原生验收。所有后续关闭项必须追加当前源码 SHA 和对应的原始输出或原件路径。
