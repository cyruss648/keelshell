# 测试索引

- [MCP 写入结果与片段预览](records/2026-12-27-mcp-write-outcomes-and-fragment-preview.md)覆盖传输能力拒绝、已暂存后拒绝、原文读回和双语说明。[分层回执](records/2026-12-27-mcp-write-outcomes-and-fragment-preview-evidence.json)单列实装回环和上一轮原生观察。

- [MCP 提案原文与授权反馈](records/2026-12-27-mcp-review-and-grants.md)包括真实字符和字面文本、文件末尾、输出截断、重授后的片段访问、配置复制失败和双语窗口撤权。[分层回执](records/2026-12-27-mcp-review-and-grants-evidence.json)另列外部客户端输入截断和受限目录诊断。

- [已安装客户端回环与 Unix 伴随进程](INSTALLED_CLI.md)包括复验步骤、认证拒绝、两个取消时点和进程退出后的连接核对。

- [Windows 真实 OpenSSH](records/2026-11-17-windows-openssh-monitor.md)：隔离服务器、公开生产路由、独立 Win32 对照与原采集进程终态；精确修复后的两次真实SSH、新API和三平台Quality成功，非作者原件复核批准，[510成员CI终态](records/2026-11-17-windows-openssh-monitor-evidence/ci-completion/README.md)已封存。首轮FAIL及未知子条件保持。
- [三主题英文工具栏原生子集](records/2026-11-17-native-toolbar-evidence/README.md)：正常 macOS 包、10 组原图／AX和新非作者限定批准；紧凑尺寸及完整原生矩阵保持开放。
- [窗口关闭审核信息层级](records/2026-12-02-window-close-review.md)：关闭意图、聚合范围、窗口主机与草稿摘要、未知清理状态、19 项窗口专项和受影响包 Clippy；完整门禁、独立复核和原生验收保持开放。
- [AI 审核命令片段与 workspace 依赖集中化](records/2026-12-02-ai-snippet-workspace-dependency-integration.md)：`SaveSuggestion`、审核正文锁定、二次确认、session/target/审核有效期二次校验和根 workspace 依赖策略；Rust 1.100.1 下专项与 TransportGate 修复前的完整工程门禁已通过，当前修复的独立复核与最终整合提交待绑定。
- [传输关闭门禁与审核绑定回收](records/2026-12-03-transport-close-gate-and-review-binding.md)：统一关闭门禁、worker 失败终态、尾部输出排空、审核绑定过期清理和数量上限；修复后完整门禁返回 0，独立复核 P0–P3 均为 0。
- [Rust 1.100 最低版本声明](records/2026-12-03-rust-1-100-msrv.md)：workspace 集中声明最低 Rust 版本，六个成员 crate 继承该版本，保留环境提供的精确 toolchain 选择。
- [编辑器动作可达性与 macOS 多窗口原生补验](records/2026-12-03-editor-accessibility-and-macos-window.md)：当前源码重新编译后的编辑器视口、合并和格式专项通过，隔离 macOS arm64 包完成主题、语言、两窗关闭审核与自然退出观察；物理紧凑窗口、真实 SSH/SFTP 编辑闭环和跨平台桌面仍开放。
- [Rust 1.100.1 工具链与项目版本观察](records/2026-12-02-rust-1-100-1-toolchain.md)：记录在新增 workspace 最低版本声明前的本机默认 Rust/Cargo、直接依赖版本策略和当时 checkout 的 metadata、policy、fmt 读回。
- [监控渲染栈边界](records/2026-11-17-monitor-render-stack.md)：保留原Ubuntu／Windows真实栈溢出；731输入的私有分区构建、显式2 MiB完整app1375/0/2、两位独立限定批准及正常包结构通过，修复后精确CI与原生另验。
- [远端 macOS UDP 端口与缓存分页](records/2026-11-17-darwin-udp-sockets.md)：严格双栈绑定／指定对端、未绑定过滤、完整帧／描述符预算、双语三主题及全部缓存行分页；真实OpenSSH15项、最终普通Rust3325项与两位独立复核通过，桌面与发行另验。
- [审核式 SSH 路径比较](records/2026-11-16-ssh-path-comparison.md)：两条真实连接的审核、交替内存样本、严格协议与取消、三主题双语和真实 localhost OpenSSH 流延迟/限速实验；原生与 IP 丢包分别验收。
- [显式远程文本旧编码](records/2026-11-15-legacy-editor-encodings.md)：五种严格编码、原生 Kit 选择器、保存/冲突/迟到、固定向量 OpenSSH、最终集中门禁与非作者复核。

当前状态以[开发交接](../HANDOFF.md)为入口；
[验证策略](STRATEGY.md)区分源码、受控工程、平台 CI、原生与发布安装。
本索引列最近阶段记录，实时交付与执行状态从交接入口接续；
完整历史保留在[记录目录](records/)，早期PENDING不覆盖后续验收。

多作者或源码副本复用编译缓存前，先遵循[共享target归属](SHARED_TARGET.md)，
串行移交Cargo槽并核对实际编译的测试清单。

| 日期（Asia/Shanghai） | 记录与范围 |
| --- | --- |
- 2026-11-13 | [SSH 会话标签状态提示](records/2026-11-13-session-tab-status-affordance.md)：状态点、双语状态 description、关闭 tooltip，focused 与完整工程门禁通过，原生桌面仍待验收。
| 2026-11-15 | [工具版本与流式自测集中验证](records/2026-11-15-archive-tool-validation.md)：607 输入零漂移，普通 Rust `2987/36 ignored`、rustdoc `14`、工程 Python `187 run/1 skipped`、helper Python `25/25`；29 项新增默认 Rust 逐名通过，真实 OpenSSH `16/16`、Linux arm64 helper 专项和正常 GUI/MCP 构建通过。两个非作者范围批准、两个 P2 关闭、零开放 P0–P3，预构建限制与原生 NOT_RUN 保留。 |
| 2026-11-15 | [审核式 PTY Zmodem 候选集中验证](records/2026-11-15-reviewed-pty-zmodem.md)：最终普通 Rust `2876/34 ignored`、rustdoc `14`、Python `141 run/1 skipped`，新增 `129` 项逐名通过，`570 + 12` 输入零 drift；两名非作者关闭四项 P2、一项 P3，零开放 P0–P3，预构建专项范围明确。直接 PTY 本机 `6/7`、Debian `5/7` 和 `4/7` 的最终 OO 缺失保持 HOLD/PARTIAL；relay `7/7`、真实 archive/ACL `17/17` 不代签直接 PTY、Linux 本地后端或三平台原生验收。 |
| 2026-11-15 | [客户端归档传输集中验证](records/2026-11-15-reviewed-archive-transfer.md)：ZIP/tar.gz 完整成员审核、源重验、新目标发布、取消与隔离；两项 P2 先红后绿并经独立复核关闭，P0–P3 为零，独立预构建 `9/9`。最终普通 Rust `2601/25 ignored`、rustdoc `14`、Python `131/1 skipped`，真实本机 OpenSSH `13/13` 和正常 GUI/MCP 构建通过；Windows 解包后端、原生矩阵及其余高级传输范围开放。 |
| 2026-11-15 | [恢复记录批量整理集中验证](records/2026-11-15-transfer-recovery-batch-integration.md)：有序逐条审核、显式批量丢弃、快照/claim/旧回调及三主题双语紧凑布局；worker 启动失败回队 P2 已修复，两项 GPUI 先红后绿，传输队列 `29/29`。最终完整门禁普通 `2533/23 ignored`、rustdoc `14`、Python `131/1 skipped` 通过；新独立复核批准冻结修复，P0–P3 均为零。修复前真实本机 OpenSSH `11/11` 与 macOS 可见窗口短验保留原归属；Podman 与在线依赖检查网络受阻，历史 rustdoc 重复分类已校正。 |
| 2026-11-14 | [连接状态灯审查修复](records/2026-11-14-connection-indicator-review-fix.md)：`9363485` 修复首轮独立 P2；完整门禁 ordinary `2442/23 ignored`、app `1134/2 ignored`、doctest `14` 通过，新冻结源码复核 `APPROVE`（P0–P3 全 0），独立预构建回归 `36` 项通过，519 个提交输入与冻结摘要一致；原生仍 `HOLD`。 |
| 2026-11-14 | [依赖官方复查与升级](records/2026-11-14-dependency-refresh.md)：`98f8f9d` 八个直接包升级，官方 `33/103/5` 版本检查与 Rust 1.100.0 完整门禁通过；ordinary `2440/23 ignored`、doctest `14`、app 清单 `1134`；首轮 `E0514` 原件保留，独立复核发现 UI 状态灯 P2，依赖输入无待修发现。 |
| 2026-11-14 | [响应式工作台紧凑修复](records/2026-11-14-responsive-workbench-follow-up.md)：`a33e4c3b154867e4ef542cd9ef6a1193aee31c19` 收口紧凑 AI/磁盘布局、stale Edit 与 session-tab reveal 修复；Rust 1.100.0 完整门禁通过，文档提交 `251a8ee` 的独立复核返回 `APPROVE`（P0/P1/P2/P3 均为 0）；原生桌面和真实联调边界保持开放。 |
| 2026-11-14 | [响应式工作台 macOS 精确包与启动短验](records/2026-11-14-responsive-workbench-native-smoke.md)：当前 `e4e9eb5` 的 arm64 包结构检查、真实进程启动和 57 项打包测试通过；窗口级 AX、跨平台桌面和真实联调边界保持开放。 |
| 2026-11-08 | [工作区窗口切换器](records/2026-11-08-workspace-window-switcher.md)：窗口摘要、真实原生窗口激活、稳定序号，以及 modal/Dialog、focus trap、Escape 和焦点恢复；作者完整工程门禁与独立复核通过，原生多窗口仍待收口。 |
| 2026-11-06 | [文本与路由诊断组合](records/2026-11-06-editor-traceroute-integration.md)：543输入/21源码路径，2355 ordinary/23 ignored、14 rustdoc、Python131/1 skip通过；combined-r3/r4限定批准源码和新包。 |
| 2026-11-06 | [文本与路径探测原生](records/2026-11-06-editor-traceroute-native.md)：38组macOS AX/JPEG，BOM/CRLF取消与保存、SSH UDP双栈一跳获native-r1限定批准；inline动作P2与合并验收开放，完整native HOLD。 |
| 2026-11-06 | [文本格式](records/2026-11-06-editor-format.md)：r3隔离538输入与25新增通过，差分审关闭三项P2；父最终组合、新包及限定原生续记分别列明。 |
| 2026-11-06 | [监控能力与知识分类](records/2026-11-06-monitor-knowledge-categories.md)：已交付fa7c059；fresh组合门禁/包通过，首轮HOLD保持；修后同包28对限定A/B原件获native-r2独立批准，完整矩阵另验。 |
| 2026-11-06 | [资源趋势与知识批量管理](records/2026-11-06-resource-knowledge-integration.md)：已交付850b77b；530输入完整门禁、独立源码/文档复核；[限定原生](records/2026-11-06-resource-knowledge-native.md)保留实际A/B、原capture拒绝及父只读导出归属。 |
| 2026-11-06 | [诊断与画布整合](records/2026-11-06-reviewed-diagnostics-integration.md)：5b7772c源码交付与精确三平台CI、CLI probe及画布限定原生分别验收。 |
| 2026-11-05 | [单窗启动恢复](records/2026-11-05-workspace-startup-restore.md)：源码、完整门禁及新包离线重启的限定读回，完整原生矩阵另行验收。 |
| 2026-11-05 | [CI 容量修订](records/2026-11-05-ci-storage-capacity.md)：新 profile 门禁通过，506 项输入一致，Nash 源码复核通过；原提交 Windows 重跑成功与 Linux/macOS 继承结果分开记录，Nash 组合复核通过、文档 P3 关闭，新提交绑定及精确 CI 仍 PENDING。 |
| 2026-11-05 | [本地 Ask scratch 诊断](records/2026-11-05-local-ask-scratch-diagnostics.md)：已提交诊断的本机门禁与非作者复核；旧 Linux 根因仍 UNKNOWN。 |

各切片按自己的冻结输入、开发包和回执验收；工程、原生、CI及安装结论不相互代签。
## P1-04ac、P1-04ad 记录

使用本轮 Markdown 记录及同名 JSON 证据。原生桌面回环记录按 LOCAL、FIXTURE、REAL 分层。单窗内存图像和 Vision 占位提示只证明受限 UI 状态，不证明真实口令、认证成功或系统级隐私隔离。未完成项目保持 UNKNOWN。
