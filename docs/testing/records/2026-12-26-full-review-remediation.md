# 2026-12-26 全量评审改造进度记录

## 当前批次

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
| `python3 -B scripts/check.py` | 改造后当前源码完整阶段完成，无失败输出 | Python、Rust、Clippy、controller 和 workspace 测试 |
| Python discovery | 546 passed，3 skipped | 本地工具和夹具 |
| workspace Rust 主测试 | 改造前 1433 passed，首批改造后 1434 passed，第二批最终 app 主测试 1436 passed，0 failed，2 ignored | 当前源码，非完整原生验收 |
| core/session 定向测试 | 改造前 684 passed，0 failed，4 ignored。改造后聚焦测试 687 passed，4 ignored | SSH/SFTP/forwarding 核心库和 host 校验 |
| AI/MCP 定向重跑 | 重跑通过 | 真实供应商和真实 CLI 仍为 opt-in/ignored |
| Git 状态 | `main` 与 `origin/main` 一致 | 当前源码来源 |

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
| P2-07 | PASSED_S1 | 两项时序修复已完成，AI/MCP 聚焦测试各重复 20/20 通过，最终完整当前源码门禁已通过，app 主测试 1436 passed / 0 failed / 2 ignored |
| P2-02 | PASSED_S1 | 工具栏、连接列表、会话标签和文件区具备有界横向滚动或窄宽度约束，新增 480×580 文件区与标签测试，workbench 专项 13 passed |
| P3-02 | PASSED_S1 | core 导出共享 host 校验，session 直接复用并增加边界测试。core/session 改造后聚焦测试 687 passed，4 ignored |
| P3-04 | CLOSED | [ADR0171](../../adr/0171-ai-knowledge-sync-boundary.md) 固化本地优先、显式导入、冲突处理、权限不继承和不恢复旧 SSH 授权的设计边界 |
| P1-01 | BLOCKED_EXTERNAL | 需要 Windows/Linux 实体桌面和完整 macOS 矩阵 |
| P1-03 | BLOCKED_EXTERNAL | 需要真实供应商账户和网络 |
| P1-04 | BLOCKED_EXTERNAL | 需要真实 Codex/Claude 和外部 MCP 客户端 |
| P1-05 | BLOCKED_EXTERNAL | 需要签名、公证、六目标安装和升级环境 |
| P2-01 | HOLD | strict `OO`、空文件和三平台原生仍未关闭 |

## 第二批本地布局切片

- 改动文件：`crates/keelshell-app/src/files/view.rs`、`crates/keelshell-app/src/files/workspace_layout_tests.rs`、`crates/keelshell-app/src/workspace/library_view.rs`、`crates/keelshell-app/src/workspace/tests/session_tabs.rs`、`crates/keelshell-app/src/workspace/view.rs`。
- 生产改动：文件浏览主体增加 `min_w_0()`，连接列表和会话标签横向滚动面增加轴向限制。
- 新增验证：480×580 文件区几何和远端表格滚动 1 项通过，480×580 会话标签和活动关闭控件可达性 1 项通过，workbench 专项 13 项通过，app 严格 Clippy 无警告。
- AI 流式复核：当前 API 发送路径只等待完整 `send_approved()` 回复，Local Agent 只传递生命周期阶段和最终正文。P3-04 的跨设备知识设计已由 ADR0171 固化，具体同步实现仍需单独路线。流式实现需要协议 fixtures、三套供应商事件解码、runtime bridge、审核态 UI、取消和背压验证，本批没有引入未接线 parser。
- 当前状态：P2-02 继续为 `PASSED_S1`，P1-02 继续为 `OPEN`。第二批完整 `scripts/check.py` 已在提交 `876a427db9145e2e0a2461e254858a6919ccd1ac` 的源码上通过，日志为 `/tmp/keelshell-remediation-gate-r3.log`。

## 下一轮执行顺序

1. 保持当前源码和证据提交在 `main` 与 `origin/main` 同步。
2. 进入真实三平台、供应商、外部客户端和发行环境验收，继续保持每项的 `BLOCKED_EXTERNAL` 或 `HOLD` 状态，直到取得真实证据。
3. 以本计划的 AI 流式设计边界为前置条件，另开跨层实现切片，不引入未接线的半成品 parser。

### 2026-12-26 / 本地可修复问题首批
- Source SHA: 改造前 `f249aafb5fcb7f7591478c46edc27c8ebb1c351a`，改造后提交 SHA `1d21f8ccb72418566e6c6f9ce75bf568ab3e8217`
- Changed files: AI socket 测试、MCP IPC 测试、`keelshell-core` host 校验、`keelshell-session/src/ssh.rs`、PROJECT_STATUS、ROADMAP、REMEDIATION_PLAN 和本记录
- Commands and counts: Python 546 passed / 3 skipped，app 主测试 1434 passed / 0 failed / 2 ignored，core/session 聚焦 687 passed / 4 ignored，workbench 13 passed，AI/MCP 聚焦重复 20/20，格式、严格 Clippy 和完整 scripts/check.py 阶段通过
- Highest evidence layer: S1，host 校验和测试稳定性。尚未提高到原生桌面或真实供应商层次
- Passed: P2-02、P2-07、P3-02 达到 `PASSED_S1`
- Failed/skipped/ignored: core/session 4 ignored，真实供应商和真实 CLI 仍 opt-in/ignored
- Remaining boundary: P1-01、P1-03、P1-04、P1-05 为 BLOCKED_EXTERNAL，P2-01 仍 HOLD。480×580 仅达到 S1，三平台原生紧凑窗口仍未验收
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

## 证据边界

本记录不把历史 `docs/PROJECT_STATUS.md` 中的 `49f46b7` 基线作为当前源码状态，不把历史 CI 结果扩大到当前提交，不把 loopback、headless GPUI 或单一 macOS 观察扩大到三平台原生验收。所有后续关闭项必须追加当前源码 SHA 和对应的原始输出或原件路径。
