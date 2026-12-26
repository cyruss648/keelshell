# KeelShell 评审改造方案与持续验收计划

## 1. 文档目的

本文是 2026-12-26 全量代码评审后的持续改造入口。它用于在上下文压缩、会话切换和分阶段开发后恢复完整背景，记录每个目标的当前状态、负责人、依赖、证据层次和关闭条件。

本文不把历史测试、headless GPUI、loopback SSH、单平台观察、编译成功或包结构检查扩大为完整产品验收。所有结论必须绑定当前源码提交和对应证据。

## 2. 当前基线

- 评审源码基线：`f249aafb5fcb7f7591478c46edc27c8ebb1c351a`
- 首批改造提交：`1d21f8ccb72418566e6c6f9ce75bf568ab3e8217`，已推送 `origin/main`
- 第二批紧凑布局提交：`876a427db9145e2e0a2461e254858a6919ccd1ac`，文档回写提交和后续证据修订均已绑定完整门禁并推送 `origin/main`
- 分支：`main`
- 远端关系：本地 `HEAD` 与 `origin/main` 一致
- 工作树：评审开始时干净
- 发布基线：`v0.1.0` 指向 `5b4b88a1`
- 产品定位：开发预览中的远程 SSH/SFTP 工作区与审阅式 AI 助手
- 安装环境切片从 `a57e210dda7456f43ccd2a51175870f214b66ac9` 继续。该轮以[安装记录](testing/records/2026-12-27-local-agent-acceptance.md)和[脱敏回执](testing/records/2026-12-27-local-agent-evidence.json)为准。早期记录仅适用于各自源码。

- 外部 MCP 和进程回收切片接续 [98b5584b](https://github.com/cyruss648/keelshell/commit/98b5584bb1e602203efa354cf9147dffa61b777e)。[分平台结果与接续步骤](testing/records/2026-12-27-mcp-client-acceptance.md)保留严格失败、受控回环和待验收项。

## 3. 总体判断

当前没有发现已确认的源码 P0 或 P1 缺陷。核心 SSH/SFTP、终端、文件、监控、隧道、AI 和 MCP 的工程实现较完整，安全审核、host key fail-closed、未知结果隔离和凭据保护设计成熟。

当前网关三协议已通过正向与六类负向验证。macOS 和 Linux arm64 上的两款原生 CLI 均已通过受控回环及真实网关验证。Windows x64、ARM64 的两款实装 CLI 通过受控回环。后续重点为外部 MCP 中断与原生桌面、三平台主路径、严格 Zmodem、长流程网络与文件操作、辅助技术、签名及安装升级回滚。

如果外部对标目标包含本地终端、串口或 RDP，需要把它们作为单独的产品范围扩展。当前仓库合同明确聚焦远程 SSH。

## 4. 验收层次

| 层次 | 可证明内容 | 不能证明的内容 |
| --- | --- | --- |
| S0 静态审查 | 分层、错误处理、权限边界、源码引用 | 运行时行为 |
| S1 单元和集成测试 | 当前源码下的确定性协议和状态机 | 真实桌面、真实供应商和真实设备 |
| S2 工程夹具 | 受控 SSH/SFTP、Podman、loopback、owned fixture | 用户机器、完整网络差异和发行安装 |
| S3 真实网络 | 当前源码下的真实 SSH/SFTP、代理或供应商连接 | 其他平台和未覆盖业务流程 |
| S4 原生桌面 | 指定平台、窗口尺寸、输入设备和辅助技术 | 其他平台、其他尺寸和发行安装 |
| S5 发行 | 精确包、签名、公证、隔离安装、升级、回滚和重启 | 业务接受度 |
| S6 业务验收 | 用户目标流程和可交付产品行为 | 未执行的流程 |

关闭一个目标时必须写明它达到的最高层次。较低层次的成功不能自动升级到更高层次。

## 5. 改造目标与优先级

### P1 交付阻断项

| ID | 目标 | 当前状态 | 关闭条件 |
| --- | --- | --- | --- |
| P1-01 | 三平台主路径 | OPEN | macOS、Windows、Linux 真实桌面完成启动、连接、终端输入、SFTP、编辑、关闭和自然退出 |
| P1-02 | AI 流式体验 | PASSED_S1 | API 已完成审核绑定的 `stream=true` 预览、三协议 SSE 解码、有界背压、取消、增量正文和审核态 UI。真实供应商见 P1-03，安装环境见 P1-04，原生桌面单列 |
| P1-03 | 真实供应商验收 | PASSED_S3 | 三协议各覆盖普通、严格 SSE、拒绝、限流、超时、取消、空回复和错误模型。超时和取消只确认客户端结果，详见第 11.3 节 |
| P1-04 | 外部 AI/MCP 闭环 | IN_PROGRESS | 两款 CLI 在 macOS 与 Linux arm64 通过 S2 和 S3，macOS 原生窗口局部 S4。Windows x64 和 ARM64 已通过实装回环。外部客户端按[授权和中断记录](testing/records/2026-12-27-mcp-client-acceptance.md)分项签收 |
| P1-05 | 发行安全链 | OPEN | 六目标包完成架构、签名、公证或平台等价验证、隔离安装、升级、回滚和重启 |

### P2 产品可用性和协议完成项

| ID | 目标 | 当前状态 | 关闭条件 |
| --- | --- | --- | --- |
| P2-01 | Zmodem strict OO | HOLD/PARTIAL | lrzsz 和独立 peer 的直接 PTY 矩阵稳定通过，严格 `OO`、空文件、取消和同 shell 恢复均有证据 |
| P2-02 | 紧凑窗口 | PASSED_S1 | 工具栏、连接列表、会话标签和文件区在 480×580 下具备有界横向滚动或窄宽度约束，关键动作和测试滚动路径可达。连接管理器固定底栏和三平台原生仍需继续验收 |
| P2-03 | 原生拖放 | OPEN | Finder、Explorer 和 Linux 文件管理器拖入、取消、重复和权限失败均有原生证据 |
| P2-04 | Windows/Linux 编辑器 | OPEN | 编辑、合并、审核保存、备份读回、IME 和键盘流程在两平台完成 |
| P2-05 | 监控长流程 | OPEN | 长时间采样、取消、工具缺失恢复、权限失败和未知值语义在实际环境完成 |
| P2-06 | 隧道恢复 | OPEN | 真实远端断线、owner 失效、重连候选、多窗口竞争和重启恢复完成 |
| P2-07 | 测试稳定性 | PASSED_S1 | AI nonblocking socket 与 MCP EOF 时序测试在重复和慢速环境下稳定，首次失败率为零或有明确可证明的有界策略 |

### P3 工程和维护改进

| ID | 目标 | 当前状态 | 关闭条件 |
| --- | --- | --- | --- |
| P3-01 | 文档基线 | CLOSED | PROJECT_STATUS、HANDOFF、ROADMAP 和本计划均指向当前源码并保留历史边界 |
| P3-02 | host 校验一致性 | PASSED_S1 | session API 与 core Connection 使用一致的 host 语法校验和 typed error |
| P3-03 | 目标能力矩阵 | CLOSED | KeelShell 当前实现、验收层次、产品范围和目标能力单页可追踪 |
| P3-04 | AI 知识跨设备设计 | CLOSED | ADR0171 明确本地优先、显式导入、冲突处理、权限不继承和不恢复旧 SSH 授权。具体同步实现仍需单独路线 |

## 6. 目标 SSH 工作区与 AI 能力矩阵

| 能力域 | 当前实现 | 当前证据 | 主要差距 |
| --- | --- | --- | --- |
| SSH、跳板、代理、主机密钥 | 已实现 | S1/S2，部分 S3 | 三平台和多跳长流程 |
| 终端、标签、分屏 | 已实现 | S1/S4 局部 | 三平台输入、紧凑窗口和辅助技术 |
| SFTP、编辑、合并 | 已实现 | S1/S2，macOS 局部 S4 | Windows/Linux、拖放、长流程 |
| 传输、队列、归档 | 已实现 | S1/S2 | 大量文件、断线、跨平台真实桌面 |
| Zmodem | 部分实现 | S1/S2 局部 | strict `OO`、空文件、三平台 |
| 监控和网络诊断 | 已实现 | S1/S2，部分 S3 | 发行版差异、长采样、取消和原生可读性 |
| 隧道 | 已实现 | S1/S2 | 真实远端恢复、owner 失效和多窗口 |
| API AI | 流式预览、审核与取消 | S1/S2，当前网关 S3 | 其他网关、费用与配额、三平台完整交互 |
| Local Agent | 增量、清理与登录隔离 | macOS 和 Linux arm64 S2/S3，Windows 双架构 S2，macOS 局部 S4 | Windows 真实网关、其他版本与跨平台窗口 |
| Agent 审核 | 已实现 | S1/S2 | 真实多轮业务验收 |
| 外部 MCP | 已实现 | S1/S2，实装客户端受控回环 | 人工审核、安装发现、完整重连界面与异常矩阵 |
| 知识库与片段 | 已实现 | S1/S2 | 跨设备同步和更多复用场景 |
| 发行安装 | 部分实现 | S5 局部 macOS | 签名、公证、六目标安装升级回滚 |
| 本地终端、串口、RDP | 当前不在范围 | 产品合同 | 若目标要求完整替代，需要新增路线 |

## 7. 默认推进顺序

1. 先修复确定性本地问题和测试时序问题。
2. 再完成紧凑窗口布局和 host 校验一致性。
3. 冻结源码并重新运行当前源码完整门禁。
4. 进行 macOS、Windows、Linux 主路径原生验收。
5. 依照第 11 节复验真实网关和本地 CLI。上游版本、运行平台和验证层次分别记录。
6. 推进外部 MCP 客户端、Zmodem、拖放和隧道长流程。
7. 最后完成发行签名、公证、安装、升级和回滚。

## 8. 每个改造切片的交付合同

每个切片都必须同时更新：

- 生产源码
- 单元或集成测试
- 相关产品文档
- 需要时的 ADR
- `docs/PROJECT_STATUS.md`
- `docs/ROADMAP.md`
- 本计划中的状态
- 对应的测试记录

每次报告必须写明：

- 当前源码 SHA
- 改动文件
- 通过命令和实际计数
- 失败、跳过和 ignored 项
- 最高验收层次
- 未验证边界
- 是否提交和推送
- 是否有可回滚原件

## 9. 进度状态约定

- `OPEN`：未完成
- `IN_PROGRESS`：正在实现或验证
- `BLOCKED_EXTERNAL`：依赖真实平台、供应商、签名或用户环境
- `VERIFYING`：代码完成，正在绑定当前源码验收
- `PASSED_S1` 至 `PASSED_S6`：达到对应验收层次
- `HOLD`：存在安全、兼容性或证据边界，不得扩大结论
- `CLOSED`：所有关闭条件和证据都已绑定当前源码

## 10. 改造进度索引

| ID | 切片 | 负责人 | 状态 |
| --- | --- | --- | --- |
| P2-07 | AI/MCP 时序测试稳定性 | 主会话 | PASSED_S1 |
| P2-02 | 紧凑窗口工具栏和标签布局 | 主会话 | PASSED_S1 |
| P3-02 | session/core host 校验一致性 | 主会话 | PASSED_S1 |
| P3-01 | 文档基线和进度记录 | 主会话 | CLOSED |
| P1-01 | 三平台真实主路径 | 外部平台 | BLOCKED_EXTERNAL |
| P1-02 | 流式预览与审核 | AI 与应用集成 | PASSED_S1 |
| P1-03 | 真实供应商矩阵 | 网关验收 | PASSED_S3 |
| P1-04 | 本地智能体与外部客户端 | 安装环境与平台验收 | IN_PROGRESS |
| P1-05 | 签名、公证和六目标安装 | 发布环境 | BLOCKED_EXTERNAL |

## 11. 紧凑布局与 AI 验收记录

### 11.1 紧凑窗口布局

本批只做可由 GPUI headless harness 证明的最小布局改造，不把它写成三平台原生验收。

- `crates/keelshell-app/src/files/view.rs` 为文件浏览主体增加 `min_w_0()`，避免窄窗口下 flex 子树把父级撑出可视范围。
- `crates/keelshell-app/src/workspace/library_view.rs` 为连接列表横向滚动面增加轴向限制，防止滚轮事件误传到外层工作区。
- `crates/keelshell-app/src/workspace/view.rs` 为会话标签横向滚动面增加轴向限制。
- `crates/keelshell-app/src/files/workspace_layout_tests.rs` 增加 480×580 文件区几何和远端表格滚动断言。
- `crates/keelshell-app/src/workspace/tests/session_tabs.rs` 增加 480×580 多标签和活动关闭控件可达性断言。

当前状态保持 `PASSED_S1`。真实 Finder、Explorer、Linux 文件管理器拖放、不同平台输入法和辅助技术仍是 `P1-01`、`P2-03`、`P2-04` 的外部验收项。

### 11.2 P1-02 流式预览与审核

`PreparedRequest::with_streaming` 将流式选项绑定到送审请求。
`ProviderStreamDecoder` 逐帧解析 Chat Completions、Responses 与 Anthropic Messages。
运行时桥接有界传递正文，保留跨帧凭据保护和背压处理。
首段预览及最终答复各定位一次。后续片段不反复改变用户选择的滚动位置。
每次更新均核对请求版本与已绑定会话。只允许完整校验成功的答复进入后续审核。
超限、无效目标、取消和失败撤销候选，迟到片段不能恢复审核权。
工程状态为 `PASSED_S1`。实现决定见 [ADR 0172](adr/0172-local-ask-preview-and-owned-cleanup.md)。

### 11.3 P1-03 三协议真实网关

当前 AI 源码的 12 个联网用例覆盖 24 项检查。每个协议都完成普通回复和严格 SSE，
后者必须收到事件流、可见正文和协议完成事件。日常问答的受限 JSON 兼容路径不计入 SSE 验收。
各负向场景使用独立的临时端点、模型与认证输入，不回退到正向设置。

| 场景 | 三协议各一次的观测 | 证据边界 |
| --- | --- | --- |
| 拒绝 | HTTP 401，`Authentication` | 本次认证被拒 |
| 限流 | HTTP 429，`RateLimited` | 不推断限额和计费 |
| 超时 | 900 ms 客户端期限，`Timeout` | 不推断服务端停止 |
| 取消 | 实际收到首段后返回 `Cancelled` | 不推断服务端停止 |
| 空回复 | `EmptyReply`，分类 `InvalidResponse` | 无可审核正文 |
| 不存在的模型 | HTTP 404，`UnsupportedEndpoint` | 保留实际路由分类，服务端内部原因未知 |

`provider_matrix.rs` 另行验证受控回环中的 503 等异常。具体观测见
[脱敏回执](testing/records/2026-12-27-local-agent-evidence.json)。

### 11.4 P1-04 真实本地智能体

| 子项 | 负责人 | 状态 | 证据与剩余条件 |
| --- | --- | --- | --- |
| CLI 协议、增量、取消 | AI 与应用集成 | PASSED_S3 | 两平台两款 CLI 各成功与首段取消一次，成功均核对逐段重建，取消均核对清理 |
| 登录隔离 | 安装环境与本机回环 | PASSED_S2 | 两平台共 16 项，另有 2 项认证负例。覆盖隔离及指定目录、认证头、工具与上下文边界 |
| macOS 窗口 | 桌面验收 | 局部 S4 | 使用真实 CLI 和受控回环检查预览、审核锁、取消、终态与退出。三平台主路径另见 P1-01 |
| Windows 进程 | 平台验收 | PASSED_S2 | x64、ARM64 各 8 项实装 CLI 和 1 项认证拒绝通过。两种栈、就绪与后代进程回收逐项核对，未运行 Windows 真实网关或 GUI |
| 依赖与兼容性 | 工作区、传输、窗口 | 本机通过 | 37 个直接依赖已核对。窗口预留、配置原值及 SSH/SFTP 见 [ADR 0173](adr/0173-async-windows-and-transport-fixtures.md)，[本机全仓与 24 项 OpenSSH](testing/records/2026-12-27-local-agent-gates.json) 已通过 |
| 外部 MCP 默认拒绝 | 独立场景 | 局部 S2 | macOS Claude Code、Linux Codex 发现 8 项工具，空参数会话查询得到拒绝。macOS Codex 外部客户端在设备偏好同步时中止 |
| 外部 MCP 授权后操作 | 独立场景 | 局部 S2 | Codex 与 Claude Code 拒绝与模拟批准 24/24，客户端请求含待审结果后再模拟决定，批准前无提案效果，发布及认证重连后核对文件。人工审批与业务读回仍开放 |
| 外部 MCP 中断 | 客户端和桌面 | PARTIAL | 中继 3/3 收到 Codex 发出的匹配取消通知。Claude Code 直连 3/3 观察到伴随进程信号退出，未观察协议帧。常驻中继严格检查 0/10。[进程与桌面证据](testing/records/2026-12-27-mcp-client-evidence.json)分列 |

跨会话接续先查[外部客户端记录](testing/records/2026-12-27-mcp-client-acceptance.md)和[本轮安装记录](testing/records/2026-12-27-local-agent-acceptance.md)中的输入摘要、
失败与修复、平台边界及复现命令。若输入已变更，按受影响范围重新取证。
