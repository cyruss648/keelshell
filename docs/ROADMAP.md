# 当前开发路线 — 2026-12-27

完整产品继续开发，FILE-05/M4、原生桌面和六目标发行仍开放。
先读[当前交接](HANDOFF.md)，按[能力台账](product/CAPABILITIES.md)和各批精确记录接续。
功能级完成项、待完成项、阶段出口和并行推进范围见[功能状态与推进计划](PROJECT_STATUS.md)。
本次全量评审后的持续改造入口为[评审改造方案](REMEDIATION_PLAN.md)，进度和证据见[2026-12-26 改造进度记录](testing/records/2026-12-26-full-review-remediation.md)。当前评审源码基线为 `f249aafb5fcb7f7591478c46edc27c8ebb1c351a`，首批改造提交为 `1d21f8ccb72418566e6c6f9ce75bf568ab3e8217`。
2026-11-17 版本保存在[前一批路线历史](ROADMAP_HISTORY_2026-11-17.md)。
本次改写前原文逐字节保存在[本次路线历史](ROADMAP_HISTORY_2026-12-02.md)，
SHA-256 为 `43c37301daf54260c50baead08b71ff49140bd4c96a0d45b3f82aa7b453d82d8`；
历史状态不覆盖当前授权或精确源码回执。

## 2026-12-27 退出与安装审核

已复验普通退出、问答收尾和伴随程序初始化。见[当前记录](testing/records/2026-12-27-quit-and-mcp-startup.md)。
P1-05a 至 P1-05d 已补充[安装票据、分窗清理与助手移交](testing/records/2026-12-27-installation-review-and-handoff.md)。
已按[改造方案](REMEDIATION_PLAN.md)的 P1-04a 至 P1-04e 复核撤权和分步确认。
在 SFTP 读取挂起时分别观察本地工作任务、IPC、伴随进程和对端通道。
旧按钮不能把读取原文升级为写入，过期的原文和已执行的动作均不得重新使用。
双语状态、窗口序号和旧回执隔离见[本批证据](testing/records/2026-12-27-mcp-retirement-and-agent-review.md)。
第 16 轮本机 3,748 项通过，macOS 8 组原生问答和 2 组撤权通过。Linux arm64 上两款 CLI
各三轮确认未授权时的拒绝结果。下一步单列具备正常偏好同步条件的 macOS 外部 Codex 环境、
客户端主动收尾、人工审批、真实业务读回和其余平台桌面。签名安装和回滚使用独立结果。

### 第 17 轮监听异常和重复审核

P1-04f 至 04h 按[监听与重授记录](testing/records/2026-12-27-mcp-listener-and-grant-review.md)继续。
覆盖监听在发布前后停止、旧控件回放、同一会话重授和切换目标。Windows ARM64 单独选取
2 项 IPC、7 项桌面事件检查，并加入 AI 设置探测和受控 SSH 伴随程序检查。
本机工作区 3,756 项通过、89 项忽略。两平台合计 24 轮受控审批、9 轮不同方式的中断。
macOS 原生窗口两种语言的授权和撤销通过。真实网关按第 16 轮 AI 输入与执行记录单列。

[第 18 轮](testing/records/2026-12-27-mcp-and-cli-cancellation.md)覆盖 P1-04h 至 04j。
重开时核对非空目录与片段编号，在途读取中停止监听后核对真实伴随程序退出。
macOS 和 Linux arm64 上两款 CLI 各实测一次响应头前取消，另核对原有 16 项实装回环和 2 项认证拒绝。

### 第 23 轮 文件写入结果与片段预览

[本轮](testing/records/2026-12-27-mcp-write-outcomes-and-fragment-preview.md)覆盖能力协商、写入前拒绝、暂存后拒绝、原文读回和旧授权边界。
接下来验证重开面板、切换客户端及停止监听时的提示。敏感配置曾请求写入剪贴板的提醒应跟随对应的监听器。
用已初始化的同一伴随连接验证旧授权在重授校验前、进行中、失败后的行为，再检查撤权和旧凭据重连。
现场人工审核、实际授权后读回和客户端主动收尾仍需各自的证据。

### 第 22 轮 审核与授权反馈

见[审核记录](testing/records/2026-12-27-mcp-review-and-grants.md)和[设计决定](adr/0184-mcp-review-text-and-active-grants.md)。
已经验证命令原文、文件末尾、输出截断与进程内服务的重授失败行为。macOS 中英文授权窗口各通过两种尺寸。
先验证文件写入前的能力拒绝、写入后的未知结果和草案转义说明，再用同一真实伴随进程核对旧片段的读取。
同时处理重新打开面板时的过期提示和剪贴板风险提示。主动关闭仍需要认证结束帧或独立的客户端证据。

### 第 21 轮 实装拒绝与连接清理

[第 21 轮](testing/records/2026-12-27-cli-auth-and-ipc-signals.md)将两种客户端的实装 401 和三种 Unix 信号纳入可复验测试。
两平台 24 个实装场景通过。发送信号的检查只证明受测连接的工作得到释放、同伴与新连接可用。
Windows 两架构分别核对实装回环。下一轮聚焦[审核和授权反馈](REMEDIATION_PLAN.md#1110-p1-04-审核和授权反馈)，
包括旧授权仍有效时的提示、片段身份、复制失败和控制符、末尾换行的辨识。
跨平台桌面和人工业务验收仍单列。

### 第 20 轮 CLI 输入和强制中止

[第 20 轮](testing/records/2026-12-27-cli-review-and-abort-cleanup.md)跟进 Windows x64 目录残留和审核可读性。
分别验收 API 正文、CLI 标准输入、开关消歧、长预览和空白捕获。进程中止需要核对终止次数、
清理期限、窗口任务和关闭结果。真实网关、实装客户端、桌面和发行结果各按来源保存。
本机 3,807 项通过、89 项忽略。macOS 开发包完成 6 组受控操作，4 次未通过的尝试另列。
[第 20 轮跨平台复验](testing/records/2026-12-27-cli-review-and-abort-cleanup.md#提交后的跨平台验收)确认 Windows 两架构的强制中止和进程回收。继续按
[进程边界](REMEDIATION_PLAN.md#119-p1-04-外部客户端进程边界)验证 Unix 信号中止、重连和授权隔离。
macOS 外部 Codex 的握手、客户端主动关闭和人工业务审批继续单独跟踪。

### 第 19 轮问答审核、窗口配置和实装协议

[第 19 轮](testing/records/2026-12-27-ai-window-and-request-retirement.md)覆盖 P1-04k 至 04n。
已复现停止 Agent 和失去目标时的状态残留、重试时的旧按钮回放、跨窗保存后的审核失效与编辑恢复。
窗口实测还发现 Codex 的 `input` 数组有独立工具声明。改用单模型文本清单并核对有效能力，
两平台 20 项实装回环、2 项认证拒绝及 32 项真实网关观察通过，回复格式偏差单列。
本机 3,791 项通过、89 项忽略。macOS 开发包完成 6 组原生窗口观察，7 次 Agent 失败单列。
外部 MCP 客户端的取消通知、输入结束和进程退出各自核验。macOS 外部 Codex 发现仍受阻。
第 20 轮按[审核范围和可读性](REMEDIATION_PLAN.md#118-p1-04-审核范围和可读性)区分 API 请求与 CLI 输入，
实测新审核滚动位置、空白上下文、单位和功能开关。人工审批、业务环境和三平台桌面继续单列。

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

## 2026-12-26 评审改造批次（历史基线）

- 已建立持续改造计划、目标 SSH 工作区与 AI 能力矩阵、S0–S6 证据层次和外部阻塞项记录。
- 已修复 AI Unix socket 测试的 nonblocking `WouldBlock` 竞态，并将 MCP owned output capture 的 EOF 观察期限扩大到仍有界的 5 秒。两项聚焦测试重复验证通过。
- 已统一 `keelshell-core` 与 `keelshell-session` 的 host 校验，新增非法 URI 字符、命令行前缀、空白和非法 IPv6 的边界测试。工具栏、连接列表、会话标签和文件浏览区已加入有界横向滚动或窄宽度 flex 约束，并取得 480×580 工程测试。三平台原生紧凑窗口、拖放和辅助技术仍开放。
- 该批完成协议解析、有界运行时、流式脱敏、取消和审核锁定。知识库同步边界见 [ADR 0171](adr/0171-ai-knowledge-sync-boundary.md)。真实安装环境见上方接续记录。
- 该批已取得三协议正向和六类负向的真实网关观测。客户端超时及取消不能证明服务端停止处理。
- 当时的完整门禁为 Python 546 通过、3 跳过，Rust 3544 通过、82 忽略。后续版本单独核对。

## 2026-12-10 当前批次

- 空工作区入口调整为连接库优先，快速连接从首页内联表单移到连接库工具栏和命令面板。入口层级变化保留一次性连接语义、Escape 关闭、双语标签和无字面颜色约束。
- 连接 JSON 往返加入由本机连接配置离线转换的 KeelShell schema v1 测试夹具；领域往返、生产按钮剪贴板导入导出、重复跳过、无秘密字段和真实本机 loopback SSH 认证专项通过。没有新增外部客户端格式读取或密码解密功能。
- 本批精确计数、CI 基线和边界见[2026-12-10 记录](testing/records/2026-12-10-landing-and-connection-json.md)。提交后 `Quality` 的 macOS AI 隔离子进程夹具出现 pipe EOF 时序竞争；`dd51d813` 修正后完整门禁 `3508 passed / 0 failed / 68 ignored`，Python `546 tests / 3 skipped`，退出码 0，且三平台 `Quality` 与两条 Windows 专项全部成功。
- 连接库工具栏随后按“连接动作”和“连接库数据”分成两个带双语标签的语义组，按钮 ID、启用条件、点击动作和连接持久化状态机保持不变。480×580、中英文的元素路径测试覆盖六个按钮及两组归属；最终提交 `a86833958b7003903e47db1031889cd6939cfe3e` 的完整门禁与三平台 CI 均成功，详见[2026-12-10 记录](testing/records/2026-12-10-landing-and-connection-json.md)。
- 快速操作中心新增“新建工作区窗口”，复用原有新建窗口动作；共享窗口额度或配置有效性不满足时隐藏，双语检索、Enter 执行、独立空窗口和失效状态过滤均有专项。
- 新窗口动作提交 `cac58c7635548c6d60838a345632528998a33c5d` 的完整门禁、`Quality` 三平台 job 与两条 Windows 专项全部成功，见[新窗口动作记录](testing/records/2026-12-10-command-palette-new-workspace.md)。

## 2026-12-03 当前批次

- 当前主线重新编译后的编辑器专项已通过：`review_viewport` `12/12`、`conflict_merge` `35/35`、`editor_format` `20/20`，严格 Clippy 和应用构建通过。隔离 macOS arm64 包完成三主题中的 Graphite/Lavender 观察、中英文切换、两窗创建、退出审核和自然退出；物理 `900×580`、真实 SSH/SFTP 编辑闭环、Windows/Linux 桌面和发行安装仍开放，见[补验记录](testing/records/2026-12-03-editor-accessibility-and-macos-window.md)。
- 隔离环境变量绑定的当前包已完成真实本机 OpenSSH 公钥认证、终端命令、SFTP 读取、编辑器底部动作、完整保存审核、原子发布、目标和原内容备份完整读回。普通 OpenSSH/SFTP/PTY `18/18`、loopback 转发 `6/6`、Darwin 监控 `15/15` 通过；三方合并、迟到新草稿、连续无换行保存、物理 `900×580`、Windows/Linux 桌面和发行安装仍开放。
- MCP 文件审核固定目标栏已实现，覆盖固定目标身份、审核状态、规范远端路径、长路径横向检查、长 diff 纵向检查和固定底部操作区。
- 窗口关闭审核已补齐关闭意图、聚合范围、稳定窗口序号、主机上下文、会话／文件草稿摘要和未知清理提示。19 项窗口专项与受影响包严格 Clippy 已通过，见[ADR0164](adr/0164-window-close-review-surface.md)和[测试记录](testing/records/2026-12-02-window-close-review.md)。
- `workspace::tests::mcp::first_proposal` 专项 5/0/0 通过，测试矩阵覆盖三主题、Light/Dark、中文/英文、900×580 和 1440×900。
- `TransportGate` 已贯通终端命令入队、SSH bridge 关闭检查、生命周期投影和 ZModem 的恢复与控制命令。worker 创建失败会保留原始启动错误并发布 `ConnectionClosed(Unknown)`，已确认 shell 终态后继续排空尾部输出，审核绑定会清理过期记录并限制为 32 项。生命周期回归 4 项、审核绑定回收 1 项、SSH bridge 15 项、ZModem 关闭控制 1 项和 worker 启动错误显示 1 项均已通过，见[ADR0165](adr/0165-transport-close-gate-and-review-binding-bounds.md)和[专项记录](testing/records/2026-12-03-transport-close-gate-and-review-binding.md)。
- AI shell 建议和诊断计划步骤已统一为 `SaveSuggestion` 审核事件。审核绑定按 response revision 一次性消费，Workspace 在打开草稿和最终保存前重新核对 response revision、session、target、审核有效期和配置状态，保存回调继续绑定 editor identity、modal generation 和 configuration epoch，编辑器锁定审核正文并要求二次确认。当前续接专项为命令审核目标 1 项、片段编辑器 11 项、AI 片段保存 10 项、审核绑定 3 项、session tabs 9 项和 tooltip i18n 5 项通过。
- 直接依赖已经集中到根 `Cargo.toml` 的 `[workspace.dependencies]`，成员 crate 统一使用 `workspace = true`。策略测试、元数据检查和 Rust/Cargo 1.100.1 下的 focused gate 已通过。
- 首次完整门禁的 1405/4/2 失败原件继续保留，四个失败属于既有 scheduled 测试的时间／输出竞态。随后最终统一门禁已 `exit0/reaped`，Rust 工作区 1409/0/2、Python 526 run/3 skipped，格式化、严格 Clippy、依赖政策及 readiness、observer、small-stack controller 全部通过，见[本批测试记录](testing/records/2026-11-17-mcp-pinned-file-target.md)。
- 上一轮完整门禁发现 `remote_only` 架构守护测试误读根 workspace 依赖，已修正为区分 package 实际依赖和 workspace 集中声明。修复前源码的第二轮 `scripts/check.py` 为 exit 0，Python 529 通过/3 跳过、应用 1422 通过/0 失败/2 忽略。当前 TransportGate、审核绑定回收和 workspace Rust 最低版本声明源码的完整门禁已返回 0，workspace 为 `3505 passed / 0 failed / 68 ignored`，应用为 `1428 passed / 0 failed / 2 ignored`，三个 controller 阶段均完成。独立复核 P0–P3 均为 0，源码已提交。原生新固定目标栏的完整待审提案证据、AI 真实供应商和三平台原生编辑器流程尚未形成。完整产品、三平台原生桌面、FILE-05/M4、发行和跨平台辅助技术验收继续开放。
- main 整合后的首轮完整门禁发现磁盘监控选择器的两项布局回归，`98b4aea` 恢复固定高度后重新执行完整 `scripts/check.py`，workspace 为 `3505 passed / 0 failed / 68 ignored`，应用为 `1428 passed / 0 failed / 2 ignored`，Python 为 `529 passed / 3 skipped`，格式、严格 Clippy、依赖策略和三个 controller 全部通过。该提交已推送到远端 `main`。原生新固定目标栏的完整待审提案证据、AI 真实供应商和三平台原生编辑器流程尚未形成。完整产品、三平台原生桌面、FILE-05/M4、发行和跨平台辅助技术验收继续开放。
- Windows CDB 诊断候选已整合到当前 `main`。`e62aea9` 固定 `-netsyms:no` 为单一参数，`f0e43e2` 增加固定词汇、有限计数和隐私边界解析回执。当前脚本专项为 `85 tests / 83 passed / 2 skipped`，整仓最终门禁为 `3505 passed / 0 failed / 68 ignored`、Python `542 tests / 3 skipped`。这些结果只覆盖离线脚本和受控 POSIX 进程，真实 Windows/CDB、原应用异常原因、三平台桌面和发行仍开放，详见[Windows CDB 整合记录](testing/records/2026-12-03-windows-cdb-main-integration.md)。
- 最终交接清理已完成。基础仓库为 项目主目录，本地和远端只保留 `main`，唯一 worktree 已切换到该分支。其它分支尖端已通过远端 `archive/2026-12-03/` tag 保留，KeelShell 专属 `target`、忽略 `work`、临时 worktree 和临时日志已回收，详见[最终交接清理记录](testing/records/2026-12-03-final-handoff-cleanup.md)。

## 2026-12-09 全量评审修复

- 四项只读评审完成：core/session 正确性、app/AI/MCP/platform 状态与异步边界、需求覆盖矩阵、测试覆盖缺口。P0 为零；确认并修复两项 P1/P2 实现问题：多窗口更新审核会在其余窗口完成清理前启动安装助手；SOCKS5 取消沿用握手截止时间，可能把已确认通道误判为未确认并断开共享 SSH。
- 更新安装现在先进入 `InstallPending`，所有参与窗口完成清理后才启动 helper；helper 在替换目标文件前等待旧进程退出，启动失败时保留 staged 包并恢复审核状态。新增审核阶段测试与门禁 driver 顺序测试。
- 当前分支的完整门禁、精确测试计数和剩余开放项以 `docs/testing/records/2026-12-09-full-code-design-review.md` 为准。三平台真实桌面、物理 `900×580`、IME/辅助技术、发行安装升级回滚、真实供应商/MCP、独立 peer Zmodem 和 FILE-05/M4 仍开放。

## 2026-12-09 原生编辑器补验

- 当前 `main` `2383ff889c49f41775a148790ae9ec2285bcbb92` 的隔离 macOS arm64 包，在本机真实 OpenSSH/SFTP 夹具上完成三方合并采用、完整审核、原子保存、备份和目标读回。合并结果同时保留本地与独立远端修改，目标 23 字节的 SHA-256 与审核内容一致。
- 同一包完成保存期间迟到草稿场景：成功保存审核版后，后续新草稿仍保留为未保存状态；下一次审核以成功保存的 23 字节读回为新基线，再按新草稿保存为 24 字节，两次目标与备份都由独立 SSH 读回。
- 同一包连续完成 `seed` 加显式 LF、空内容和无末尾 LF 的 `plain` 三次保存，目标分别为 5、0、5 字节，末尾 LF 状态与审核文本一致，普通文本没有被自动补 LF。
- 包内 `keelshell-app` SHA-256 为 `bf6778fabfc42bd61454f6a39197990a0cfe58cddcabd7bdcc215fffccef5dc0`，`keelshell-mcp` SHA-256 为 `ddadff6ff0be14e3e8d78dc7f3aacbe090365c12ca7f2af93fd5d2d803958b7c`。精确 AX、SSH 读回和开放边界见[2026-12-09 原生验收记录](testing/records/2026-12-09-native-ssh-editor-merge-save.md)。
- 上述结果仅覆盖本机 macOS arm64 和当前夹具。物理 `900×580`、Windows/Linux 桌面、IME、VoiceOver/NVDA、签名安装、升级回滚和完整产品验收继续开放。

## 产品与工程约束

- 只管理远程 SSH，使用真实原生 GPUI Kit，覆盖 macOS、Windows、Linux；本地终端、RDP、串口不在范围。
- 保持 app/UI、core/领域存储、session/传输、AI 分层；阻塞文件、SSH/SFTP 和模型 I/O 离开 UI 线程。
- 保留 Frost「霜白」、Graphite「曜石」、Lavender「雾紫」及 System/Light/Dark；
  新主题只扩展 registry、Palette、组件形状与 chrome token，业务视图不按 theme ID 分支。
- AI 上下文发送与每项命令／文件动作分别显式审核，模型不能自主执行；host key 变化 fail closed。
- 凭据默认短暂驻留；显式持久化使用 OS 凭据库或认证加密 vault，普通配置与日志不保存凭据。
- 所有直接 registry 依赖要求仅用 `x.y`，Cargo.lock 保留 patch 解析；workspace 集中声明
  Rust 最低版本 `1.100`，不 pin 精确 Rust 工具链，默认使用当前开发环境／CI 提供的
  受支持工具链。
- 代码门禁、非作者复核、真实联调、原生桌面和发行安装分别验收；编译、模拟、headless 不代签 native。
- 共享 target 同时只允许一个构建任务；切换源码归属遵循[共享 target 合同](testing/SHARED_TARGET.md)。

## 前一批基线与接续顺序

优先关闭真实原生发现的MCP审核滚动裁切：准确e394正常包上的文件提案未写入，
按钮存在AX但裁在固定footer后，实际撤权及正常退出／自有资源回收已完成。
两种模板实际复制解析及三主题长连接宽窗已有原件；紧凑尺寸仍HOLD。
视口／自然高度正文分离、两个主题化显式滑块及GPUI回归已实现，见
[ADR0162](adr/0162-mcp-review-scroll-content.md)和
[记录](testing/records/2026-11-17-mcp-review-scroll.md)。
新正常包原生拖动已完成完整101行diff首尾、批准文件后6628字节独立全等读回、
另一命令原生拒绝；该轮原滚轮未位移的历史结果保留。
同一未修改正常包的[后续方向对照](testing/records/2026-11-17-mcp-native-wheel.md)
已实际观察主正文与完整diff双向位移，工具up向后部、down返回前部，无滑块拖动。
新非作者实际看十张原图，r3离线907项通过／0失败、777Git及六包文件相符，
限定批准并已关闭；原宽泛滚轮不可用P2在此包范围关闭。
方向映射原因UNKNOWN、物理输入和完整原生仍开放，不新增生产方向反转。
拒绝后第二客户端只读三调用确认原文80字节／SHA不变，无提案重放；
首客户端marker失败保留，原应用正常退出、撤权及自有资源身份回收通过。
从[80件补充原件](testing/records/2026-11-17-mcp-review-scroll-evidence/wheel-diagnosis/README.md)接续。
15组原图、三主题双语宽窗及资源回收有原件；紧凑原生另验。
首轮完整门禁两个网络夹具失败保留，确定测试前置条件后冻结777输入r2，
最终完整门禁`0/reaped/782.087748s`，Rust3469/0/68 ignored、15rustdoc、
Python主526run/3skipped，96普通库存逐名／摘要及777输入前后相等。
新非作者源审／专项4项、夹具34项批准，限定原图ship；均已关闭，
当时原图review的滚轮P2由上述后续对照限定关闭。包绑定r1，r2只有三个测试文件不同，
生产输入相等；不把原生子集扩大成当前整个工程／完整产品通过。
工程39d9041已普通推送、三方SHA一致，555成员／777工程Git绑定通过；
460文件／10源目录按原件回收，当前正常包和target目录身份保持。
从[交付原件](testing/records/2026-11-17-mcp-review-scroll-evidence/delivery/README.md)
接续；Quality44053769445／API44053769378／SSH44053769444在UTC09:15:29
均in_progress，不预填当前CI终态。

监控读取取消已实现，受控SSH18通过／1忽略、能力缓存10项、
真实Darwin OpenSSH监控15项通过；旧实现12项取消红控制失败保留。
两轮门禁的expect_used及旧traceroute工装失败保留；后者仅固定前置条件，
保留真实最终工具、期限与kill/wait，历史超时阶段UNKNOWN不改写。
777输入r3冻结前后相等；最终完整门禁`0/reaped/709.145348s`，
普通Rust3466/0/68 ignored、15rustdoc、Python主526 run/3 skipped通过，
96普通二进制逐名库存及前后摘要相等。新非作者Turing the 2nd批准原五文件、
Heisenberg the 2nd批准r3唯一Python修订，P0–P3全0且均已关闭；
独立执行分别为r1预编译12项和独立Python14项，未独立联网重跑集成。
见[ADR0161](adr/0161-monitor-read-cancellation.md)
及[记录](testing/records/2026-11-17-monitor-read-cancellation.md)。
本批不扩大成实际Windows取消、原生或完整产品验收。
工程`6ae91d2`已普通推送、三方SHA相等、读回干净；
777新／777旧f910输入与540成员Git绑定通过。
六个自有目录／549文件已按原件摘要回收，唯一target及两正常包保持。
新Quality44040248864／Windows API44040248806／SSH44040248746均已success，
Windows／macOS／Ubuntu普通Rust3453／3466／3459通过、0失败，各15rustdoc；
7ZIP／172成员与449原件精确封存、新非作者Parfit离线复核批准并已关闭。
文档9d57510已普通推送、三方SHA一致；777旧工程／文档Git绑定通过，
两处449文件展开副本按原件回收，target目录身份与三正常包摘要保持。
历史seal HOLD／master125／自然255与1／API isolatedSSH skipped／native UNRUN保持；
从[精确CI](testing/records/2026-11-17-monitor-read-cancellation-evidence/ci-completion/README.md)
接续，不重复未变工程的完整门禁，不代签当前MCP。

MCP接入与提案记录增量的实现与限定工程验证完成：纯Codex／Claude模板和原生显式复制、
保留Unknown的批量清理、独立准确提案核对已实现；核对不执行／重试或改写状态。
专项MCP37／renderer13通过；实际renderer经独立Python解析41TOML／40JSON和1拒绝通过。
777输入冻结前后相等；新非作者Cicero源码/功能限定批准、P0–P3全0，
独立预编译62项通过并关闭。最终完整门禁通过Rust3455/0/68 ignored、
15rustdoc及Python主526 run/3 skipped，96普通库存逐名和二进制摘要相等。
原编译／首提案布局／库存工装解析失败保留；
首轮原生锁屏保留；随后f910新正常包在隔离空目录取得11组原JPEG/AX，
三推荐主题各双语的MCP空授权面板与客户端选中样式可见，原进程exit0/reaped；
复制模板始终disabled，没有新原生复制/未知动作闭环。
完整供应商客户端／三平台原生仍开放。
从[本批记录](testing/records/2026-11-17-mcp-client-history.md)接续精确交付，
不重复未变工程的完整门禁。工程f910e001已普通推送、三方一致，
777新输入/769旧输入/574成员Git绑定通过；原图非作者Boole实际查看11张，
限定ship、P0–P3全0，独立347检查/13报告读回通过并关闭；
90成员交付原件已封存。本批Quality44026933453及两个Windows工作流均已success；
Windows／macOS／Ubuntu普通Rust3442／3455／3448通过、0失败，各15rustdoc，
Python主526 run、skip53／3／3。7原始ZIP／172成员和4个artifact digest相等，
131原件封存；新非作者Anscombe离线2301检查通过、限定批准并已关闭，
见[精确CI](testing/records/2026-11-17-mcp-client-history-evidence/ci-completion/README.md)。
原seal HOLD、cleanup125／自然255和1、API isolatedSSH skipped及native_gui UNRUN保留；
不代签当前取消工程或完整native／发行。

本地转发的原SSH生命周期增量已整合，见[ADR0159](adr/0159-local-forward-transport-lifetime.md)及
[本批记录](testing/records/2026-11-17-tunnel-transport-lifetime.md)。
Closing／Closed准入、bind竞态、原连接断线后的listener／streams回收及新旧owner隔离
已补齐；库级16项、真实Darwin OpenSSH三方向6项和工装33项通过。
首轮独立P2的既有sibling流断言已增强；新非作者Curie对r2限定批准、P0–P3全0，
独立45Python／父级预编译16项通过，P2关闭且agent已关闭；
769输入冻结后的完整门禁r2通过：普通Rust3435/0/68 ignored、14rustdoc，
Python主526 run／3 skipped，95普通套件逐名库存／二进制摘要及输入前后相等。
首轮Clippy失败保留。工程`cdf1e171`已普通推送、三方SHA一致，
769输入／478归档成员精确Git绑定通过；5位自有agent关闭，
6目录／478文件按原件核对回收，target与正常旧包保持。
Windows API44020265273／SSH44020265248及Quality44020265369均已completed/success，
Windows／Ubuntu／macOS普通Rust3422／3428／3435通过、0失败，各14rustdoc；
Python主526 run、skip53／3／3，7原始ZIP／172成员和4个digest已取得核对，
见[精确CI](testing/records/2026-11-17-tunnel-transport-lifetime-evidence/ci-completion/README.md)。
API isolated-SSH skipped、native_gui=UNRUN与历史HOLD／清理exit125保留；
新非作者Heisenberg离线13,543项通过、限定批准且关闭，
checksum历史P3已由外层完整原件说明纠正，未关闭P0–P3全0；
不代签本批新MCP源码、原生或发行。
uuid锁更新1.29.3后，完整官方直接依赖新快照37包／113声明全部通过。
原生再次锁屏、GUI操作／截图0；三平台原生及完整隧道阶段继续开放。

独立Zmodem peer交叉联调进行中，见[ADR0158](adr/0158-independent-zmodem-peer-matrix.md)与
[本批记录](testing/records/2026-11-17-independent-zmodem-peers.md)。
已修复捕获报文暴露的七字段metadata拒绝，core106项通过；
未修改SexyZ真实PTY由3／10提升到8／10通过，两个空文件下载失败继续OPEN。
有界peer argv／来源摘要、三文件逐项审核和中途取消已整合，
新非作者Fermat源审已批准且关闭三P2，Peirce的core／原件复核限定批准，两位均已关闭。
最终r7下lrzsz9／10、SexyZ8／10，单文件空传／缺OO边界保持；
冻结后完整门禁已通过：Rust3419/0/62 ignored、14 rustdoc、Python主523 run/3 skipped；
94普通套件逐名库存、765输入前后核对通过，不关闭FILE-05／旧lrzsz边界。
工程`de9768c`已普通推送、三方SHA一致；623成员原件与765输入Git绑定通过，
六个自有临时目录已回收，五位agent已关闭。
Windows SSH44013808220／API44013808184为success，Quality44013808155现已三平台success：
Windows／macOS／Ubuntu普通Rust3406／3419／3412通过、0失败，各14rustdoc；
Python523 run、skip50／3／3，macOS／Linux真实OpenSSH各18通过。
原件已取得，非作者Feynman离线5,091＋16检查通过、限定批准、已关闭；
207成员[精确CI封存](testing/records/2026-11-17-independent-zmodem-peers-evidence/ci-completion/README.md)
绑定765旧工程输入；旧快照仍保留于
[交付快照](testing/records/2026-11-17-independent-zmodem-peers-evidence/delivery/README.md)。

Windows 真实 OpenSSH 监控联调本机工程已完成，基线 `bfbea7b`：
隔离服务器、原进程调试接纳与公开 Rust 路由用例已整合，
父级整合Python271 run／0失败／3跳过，两位新非作者限定批准、P0–P3全0并实际关闭。
765输入冻结后的完整门禁r1通过：Rust3407/0/60 ignored、14 rustdoc、
Python493 run／3 skipped，库存逐名相等。工程`41671be`已普通推送、三方SHA一致，
765输入／168原件精确Git绑定通过；OpenSSH43990824640已FAIL，
API43990824533已success，Quality43990824137三平台已success。
真实认证、三类采集和4个PowerShell自然exit0不补签原Job census／清理失败；
当前仅4个Python文件的有界settle／argv0兼容修复已获新非作者限定批准，
独立49项通过、P0–P3全0并已关闭；最终完整门禁r2已
`0/reaped/731.529731s`，Rust3407/0/60 ignored、14 rustdoc、
Python501 run／3 skipped，765输入前后无漂移。修复工程`660e90d6`已普通推送，
三方SHA一致，765输入／50原件精确Git绑定通过；真实SSH43997403565及同源码
复跑43998970900均success，API43997403484也success。
新Quality43997403533三平台已success，Windows／macOS／Ubuntu普通Rust
3394／3407／3400通过、0失败，各14 rustdoc；Python主501 run，
skipped38／3／3，macOS／Linux真实OpenSSH interop各18项通过。
新非作者Darwin限定批准两次SSH与API原件，4018离线检查通过、P0–P3全0，
已实际关闭；510成员精确CI封存与765工程输入绑定通过，见
[CI终态](testing/records/2026-11-17-windows-openssh-monitor-evidence/ci-completion/README.md)；
以[ADR0157](adr/0157-windows-openssh-monitor-acceptance.md)及
[本批记录](testing/records/2026-11-17-windows-openssh-monitor.md)接续。

1. Windows 远端只读监控：固定 PowerShell 采集、独立身份、资源／进程／端口、按项缓存、
   三主题双语与未知值语义已整合。真实 Darwin SSH 15 项、Linux 恢复 2 项及专项通过；
   独立审查发现的 admission 后撤权与对照漏报均已修复。
   最终 758 输入 r3 的完整门禁已通过，普通 Rust3407/0/59 ignored、app1398/0/2；以[本批记录](testing/records/2026-11-17-windows-read-only-monitor.md)为准，
   两位独立非作者均限定批准，精确库存与冻结通过。工程 `5d2df2f` 已普通推送、三方一致，
   540成员／758输入 Git 绑定及精确来源正常包通过；API workflow43972365007成功，
   Server2025 AMD64实际cmd／PowerShell终态、独立对照与capture replay通过，真实SSH／原生仍另验。
   Quality43972364934三平台已成功，Windows／macOS／Ubuntu普通Rust3394／3407／3400通过、0失败；
   91成员终态与758精确Git输入绑定通过。Windows lab111 run＝108通过＋3跳过，
   新非作者API原件102项复算限定批准、已关闭，见[精确CI](testing/records/2026-11-17-windows-read-only-monitor-evidence/ci-completion/README.md)。
2. 监控栈修复 `bbd4eaccfa8bba2feb487ff43e0423567428bc82` 的 Quality `43955379234`
   已三平台成功，37 成员封存和 731 输入 Git 绑定通过；原 UDP 栈溢出失败保持。
   [栈修复记录](testing/records/2026-11-17-monitor-render-stack.md)与
   [精确 CI](testing/records/2026-11-17-monitor-render-stack-evidence/ci-completion/README.md)
   不代签当前 Windows 差分。
3. 桌面已可用。正常5d2df2f包单窗／空连接库的三推荐主题英文工具栏已有10组AX／JPEG，
   新非作者Hume限定ship、P0–P3全0并已关闭；原进程正常exit0。
   紧凑窗口尺寸未证实改变，旧P2连接上下文余集、完整主题／双语／键盘矩阵仍开放，
   见[限定原生证据](testing/records/2026-11-17-native-toolbar-evidence/README.md)。
4. 已完成批次及时普通提交／推送并读回 local／tracking／remote SHA；
   新功能按[阶段集中验证](testing/STRATEGY.md#阶段集中验证)集成、专项、新非作者复核和最终完整门禁。
   保留 UNKNOWN／quarantine 和原失败，不重放不确定动作；回收仅限本任务自有且已封存资源。

## FILE-05 / M4：高级传输仍开放

- 已实现[客户端 ZIP/tar.gz 归档](product/ARCHIVE_TRANSFERS.md)、有界 PAX、
  [两次审核的服务端打包](product/SERVER_ARCHIVES.md)、[PATH／版本与流式自测](product/ARCHIVE_TOOL_INSPECTION.md)，
  以及现有 SSH PTY 上的[审核式 Zmodem](product/ZMODEM.md)；源码实现与限定门禁不等于整阶段验收。
- 独立 peer 的直接 PTY strict `OO` 兼容保持 `HOLD/PARTIAL`：严格 `Finished` 必须实际收到 `OO`。
  缺握手警告、逐文件已验证保存、peer 退出 0、pipe relay 对照分别记录，均不能补签严格完成；
  继续独立 peer、真实 SSH PTY、取消／尾部恢复及同一 shell 新输入的可重复矩阵，见[收尾记录](testing/records/2026-11-15-bounded-zmodem-farewell.md)。
  [11月17日交叉矩阵](testing/records/2026-11-17-independent-zmodem-peers.md)已取得SexyZ的
  CRC16／CRC32实际格式和严格OO、同shell继续输入、首文件保存后取消；空文件发送两失败保持。
- Windows 来源／私有 staging／安全发布后端与 UI 已接入，前批后端预检和完整 app 通过；
  新 ZIP codec 41 项及 session 两项祖先替换断言已通过；原 958 完整 gate 的 Python 工装失败保持。
  发布标记修订已复核、封存、推送，当前 ee3 三平台完整 gate 已通过，原生桌面仍待验。
  以[根目录发布记录](testing/records/2026-11-16-windows-archive-root-publication.md)接续，不回退成“Windows 从未执行”。
- 既有 Linux arm64 本地后端／codec 专项只覆盖原冻结；不代签 Linux x64、GUI、独立 peer 或当前输入，
  见[本地后端记录](testing/records/2026-11-15-windows-local-backend.md)。更广远端 Linux 权限与旧 Python runtime 仍需覆盖。
- 用户自有 SSH 中继和审核式路径比较已有实现，真实 IP 延迟／丢包实验仅证明受控场景；
  用户中继长流程、跨平台和可重复收益仍待验，不把一次吞吐差异写成普遍加速，见[中继指南](product/SSH_RELAY.md)。

## 其余未完成产品范围

下表列当前缺口；已实现能力、历史复核和各自限定证据继续从对应指南／记录查询。

| 优先级 | 范围 | 当前边界与下一步 |
| --- | --- | --- |
| P1 | 工作区 | 分屏、逐叶标签、显式保存／恢复、独立窗口与窗口切换器已有实现；继续多 OS 窗口、外框、完整关闭／重连审核和 worker 回收原生矩阵，见[窗口指南](product/WORKSPACE_WINDOW_SWITCHER.md)。 |
| P1 | 外部 AI／MCP | 已验证网关、两款实装 CLI 的隔离问答、外部命令与文件提案的模拟批准和拒绝、撤权及认证更替。继续核实供应商账户、人工审批、安装发现、完整重连界面和异常中断。启用 CLI 登录身份复用前仍需独立确认请求隔离，见[能力计划](product/DESIGN_AND_AGENT_PLAN.md)。 |
| P2 | 日常文件与编辑器 | UTF-16 LE/BE、五种显式旧编码、审核保存／备份／合并／读回和键盘已有实现；继续更多编码边界、原生文件管理器拖放、完整键盘／辅助技术和其他平台，保持原字节与备份合同，见[文本格式](product/REMOTE_TEXT_FORMAT.md)及[文件键盘](product/FILE_BROWSER_KEYBOARD.md)。 |
| P2 | 监控与网络 | 按项能力、缓存、Linux 恢复、远端 macOS 只读资源及账户可见 TCP/UDP端口与缓存分页已有实现；UDP专项、真实SSH、最终门禁及两位独立复核通过，原生另验。Windows只读采集及界面已整合，本批精确真实OpenSSH两次成功，原件非作者复核批准、新Quality三平台成功并封存；更多工具缺失后恢复、真实错误／取消和ICMP矩阵仍开放，Darwin主动探测／终止及不支持指标保持未知，见[Windows SSH记录](testing/records/2026-11-17-windows-openssh-monitor.md)、[UDP记录](testing/records/2026-11-17-darwin-udp-sockets.md)、[监听记录](testing/records/2026-11-17-darwin-tcp-listeners.md)与[资源记录](testing/records/2026-11-16-host-monitor.md)。 |
| P2 | 持久化隧道 | 命名规则、三方向转发、流量、审核／停止及运行快照显式恢复已有实现；继续完整重连／管理、owner 失效、真实远端和跨平台验收，见[隧道指南](product/NAMED_TUNNEL_RULE_MANAGEMENT.md)。 |
| P2 | 配置恢复／同步 | 审核恢复、回退与认证加密目录同步已有实现；跨机器挂载、断电耐久性、最终一致同步器适用性及约束仍待验，不把原子发布专项扩成这些承诺，见[同步指南](product/PROFILE_SYNC.md)和[原子发布记录](testing/records/2026-11-14-profile-sync-atomic-publish.md)。 |
| P3 | AI 知识复用 | 本地分类、显式 Ask、审核式批量管理与命令片段草稿已有实现；跨设备同步和更多复用待设计，不恢复旧 SSH 权限、不自动执行 runbook，见[知识指南](product/AI_KNOWLEDGE_LIBRARY.md)。 |

## 跨平台原生与发行矩阵

- macOS、Windows、Linux 的 x64／arm64 六目标按[发行合同](RELEASING.md)逐项核验，
  CI runner、编译或包结构成功不等于实际桌面；Linux Wayland／X11 与运行库约束单独记录。
- 三主题、明暗／系统、中文／英文、宽窗／最小及紧凑窗口、焦点／Tab／Shift+Tab、
  IME／CJK／RTL、VoiceOver／NVDA 等辅助技术和像素对比度均需原生证据；完整产品验收继续开放。
- 真实 SSH/SFTP、Podman 长流程、取消／重连／未知结果及多窗口不能由 loopback 或短验统包。
- 六目标包、主程序／MCP 架构和摘要、精确源码来源、签名／公证、权限、隔离安装、升级／回滚及重启均待完整发行验收；
  [自动更新](product/AUTOMATIC_UPDATES.md)已有实现，真实 release 载荷下载和安装目录替换仍需单独验收。
  标签发布授权不包含覆盖安装现有应用或上传遥测。

## 精确证据入口

计数只在绑定的源码／输入／平台范围内有效；历史记录中的原失败、HOLD、UNKNOWN 和签署边界保持。

| 范围 | 记录与边界 |
| --- | --- |
| 当前 Windows 发布／Quality | [根目录发布终态](testing/records/2026-11-16-windows-archive-root-publication.md#精确-ci-终态)、[ZIP 终态](testing/records/2026-11-16-portable-zip-metadata.md#精确-ci-终态补充)、[Zmodem 测试契约](testing/records/2026-11-16-windows-zmodem-test-contract.md)、[工装发布屏障](testing/records/2026-11-16-windows-fixture-publication.md)；原四项 app、新 codec 与 session 修订按各自精确源码通过，当前 ee3 三平台完整 gate 及 macOS／Ubuntu OpenSSH 已成功，桌面／发行仍开放。 |
| Kit 0.10 与三主题 | [指定源码 CI／限定原生](testing/records/2026-11-16-kit010-native-ci.md)；旧包观察不代签后续源码或英文工具栏 P2。 |
| 文件列表与命令框焦点 | [列表键盘](testing/records/2026-11-16-file-browser-keyboard.md)、[双向焦点补验](testing/records/2026-11-16-archive-diagnostics-and-native-focus.md)；双侧各一文件的 Frost 限定路径不等于完整 IME／辅助技术。 |
| 编辑器原生 | [键盘及 UTF-16／GBK](testing/records/2026-11-16-editor-keyboard-native.md)；Frost 仅限定片段，Graphite HOLD、Lavender NOT_RUN，其他平台仍开放。 |
| 路径与真实 IP 实验 | [SSH 路径比较](testing/records/2026-11-16-ssh-path-comparison.md)、[原生／netem](testing/records/2026-11-16-native-network.md)；受控样本不证明生产收益。 |
| 隧道恢复／审核式片段 | [owner 与恢复卡片](testing/records/2026-11-14-named-tunnel-owner-and-recovery-card.md)、[AI 片段保存](testing/records/2026-11-14-ai-reviewed-snippet-save.md)；源码批准不代签完整原生或最终源码全量门禁。 |

新需求记入 `docs/product/`，设计决定记入 `docs/adr/`，实际结果与原件记入 `docs/testing/`。
本页保持精简当前路线，历史批次不再整段追加；交接入口与精确 CI 记录同步维护。
## 2026-12-27 继续推进

- P1-04ac 面板反馈和 P1-04ad 伴随进程实现已完成，本地 `scripts/check.py` 退出码 0。正式改动提交后的跨平台 CI 仍需重新绑定当前提交。
- P1-04ae、P1-04af、P1-04ag 已形成独立 R25 候选，尚未替换正式源码。必须先完成 old/new 冷构建、精确测试清单和 301 秒隔离回环，再进入平台验收。
- macOS 原生英文回环已通过。中文原生流程在连接前停止，不能把英文结果外推到中文。
- Quality 第二次运行已完成，macOS、Ubuntu、Windows x64 和 Windows ARM64 作业均为 success。该回执绑定到基线提交 `3f88d8a48589ccf433a865a04be9c7fd3c955127`，当前改动仍需本地门禁和后续提交对应的 CI 回执。
