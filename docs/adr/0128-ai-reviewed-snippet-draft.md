# ADR 0128：AI 审核命令保存为片段草稿

日期：2026-12-02。

当前实现处于整合候选阶段。源码提交、专项命令和最终完整门禁以对应测试记录为准。
本 ADR 描述当前源码应保持的不变量，不把 headless GPUI 测试写成原生桌面验收。

## 背景

AI 助手可以在用户明确捕获的终端内容上生成 shell 建议，也可以生成诊断计划。用户
需要把经过审核的命令沉淀为普通本地片段，供以后搜索和命令建议复用。这个动作不能
执行命令，也不能把 AI 响应、SSH 会话或审核凭据带入持久化层。

早期流程使用 `SaveSnippet` 和一个只在事件入口消费的审核状态。当前实现把建议和诊断
步骤统一到 `SaveSuggestion`，并在编辑器打开和最终保存两个时点重新检查授权边界。

## 决策

### 1. AssistantPanel 发出一次性审核事件

建议卡片和诊断计划步骤都构造带有原始命令、target 和 session identity 的
`CommandProposal`，调用现有 `CommandProposal::review`，再从 review ticket 提取
精确命令正文。成功后由 `AssistantPanel` 发出 `AssistantEvent::SaveSuggestion`。

事件携带以下进程内数据：

- 审核后的命令正文；
- 原始 target；
- 原始 session identity；
- 一次性 `review_id`；
- 创建审核票据后的 `reviewed_at`。
- 生成该回复的 `response_revision`。

`AssistantPanel` 不直接写 `StateStore`。审核 ticket 的有效期由
`AI_REVIEW_LIFETIME` 约束。每个 `review_id` 在事件消费前绑定完整的命令、target、
session、时间戳和 response revision，消费时立即删除绑定。回复、target、session 或
审核 ticket 发生变化时，旧候选不能继续进入保存流程，重复事件和字段交叉组合也不能
再次消费。

绑定通过统一的有界 helper 入队。插入前会清理已经超过
`AI_REVIEW_LIFETIME` 的记录，进程内最多保留 32 项，超出时删除最早记录。这个上限
只管理待消费的内存状态，不持久化审核票据，也不改变每次保存仍需显式审核的流程。

### 2. Workspace 是第二次授权边界

Workspace 收到事件后重新确认：

- 当前活动标签仍对应原 SSH session；
- session 仍然存在并处于可用状态；
- 当前远端 target 与审核时完全一致；
- 审核 ticket 未过期且 review ID 有效；
- configuration gate 没有进入保存、重新加载、恢复、失效或关闭边界；
- 当前 modal scope 仍允许打开 `SnippetEditor`。

草稿打开后，最终保存再次执行相同的 session、target、回复 revision、审核时间和配置
状态检查。目标切换、会话关闭、回复 revision 变化、配置状态失效、操作范围替换和
迟到事件都 fail closed，并保留可见的双语错误。保存回调额外绑定编辑器 identity、
modal generation 和保存前 configuration epoch。成功结果只接受预期的单次 epoch 推进，
失败结果要求原编辑器和原 modal 仍在，closing、reload、writer、maintenance、
configuration recovery 或失效状态都会阻止旧回调关闭或修改当前编辑器。

### 3. 审核命令正文在片段编辑器中锁定

`ReviewedCommandSource` 保存原始审核正文、target、session、review ID、`reviewed_at`
和 `response_revision`。`SnippetEditor::new_from_reviewed_command` 将审核正文设置为
disabled，并保留一份正文快照作为不变量检查。

名称、说明和标签可以编辑。审核正文不能通过编辑器直接修改后保存。若内部状态与
审核快照不一致，保存被拒绝，并要求用户取消当前草稿后回到助手重新审核命令。重新
审核不会执行命令。

AI 片段第一次点击保存只进入二次确认，第二次明确确认才发出
`SnippetEditorEvent::Save`。普通片段编辑仍使用一次保存。Workspace 只有在后台
`StateStore` 持久化成功后才关闭编辑器。冲突、I/O 失败和未知结果都会保留完整草稿，
编辑器恢复可操作状态。

### 4. 持久化只保存普通片段

保存结果继续使用 `keelshell_core::Snippet`，只包含片段本身的 UUID、名称、说明、标签、
命令正文和参数化设置。以下数据只存在于事件或 Workspace binding 中：

- session ID、terminal Entity identity 和 target；
- AI profile、provider、模型和请求上下文；
- `review_id`、review ticket 和审核有效期；
- 凭据、主密码、API key 和其它秘密。

编辑器提示片段会以明文保存在本机。保存和取消都没有命令执行副作用，保存成功后片段
只进入本地搜索和命令建议来源。

### 5. 主题、语言和可达性

新增文案同时提供中文和英文。片段编辑器继续使用独立滚动表单、固定底部操作区和
稳定的 accessibility/test hooks。审核正文、二次确认、明文保存提示、保存失败和
目标失效状态都能在三套主题和 Light/Dark 模式下显示。

Frost、Graphite、Lavender 通过设计 registry、Palette、组件 token、Chrome token
和 Typography token 提供视觉差异。业务视图不按主题 ID 分支。未来新增主题只扩展
注册表和语义 token。

## 分层与并发

`keelshell-ai` 负责命令提取、target 绑定和 review ticket。`AssistantPanel` 负责
AI 事件。`Workspace` 负责第二次 admission、编辑器生命周期和后台 StateStore
persist。`SnippetEditor` 负责草稿校验、正文锁定和二次确认。`keelshell-core` 的
片段领域模型负责本地验证和搜索输入。

StateStore 的阻塞 I/O 继续由 Workspace 后台 executor 处理。UI 线程只负责读取当前
状态、发出事件和展示反馈。

## 依赖治理

本批同时把直接依赖集中到根 `Cargo.toml` 的 `[workspace.dependencies]`。成员 crate
中的依赖声明使用 `workspace = true`，features 仍可在使用方按需补充。脚本策略检查
要求每个成员直接依赖都存在于根 workspace 表中，且 registry 版本使用 `x.y`。

## 验证和边界

当前专项记录覆盖：

- `workspace::tests::ai_command_review_target`，1 项通过；
- `snippet_editor`，11 项通过；
- `ai_snippet_save`，10 项通过；
- 审核绑定，3 项通过；
- `session_tabs`，9 项通过；
- tooltip i18n，5 项通过；
- `keelshell-session` `remote_only`，6 项通过；
- `cargo check -p keelshell-app --tests --locked`；
- `cargo clippy --locked -p keelshell-app --bin keelshell-app --tests -- -D warnings`；
- `cargo fmt --all -- --check`；
- Python 工具测试 529 项通过、3 项跳过；
- workspace 依赖策略、`scripts/test_check.py` 和 `cargo metadata --locked`。

当前本机实测 Rust/Cargo 为 `1.100.1`。workspace 已集中声明最低 Rust 版本 `1.100`，
项目没有精确工具链 pin，因此该记录允许在当前及后续满足最低版本的工具链上复现。

第一轮完整门禁发现 `remote_only` 守护测试把根 workspace 中供其他 crate 使用的 `nix`
误判为 session 的实际依赖。测试已改为分别检查 session manifest 的实际依赖和根表中
禁止出现的 `portable-pty`。TransportGate 和审核绑定回收修复之前的第二轮完整
`scripts/check.py` 已 exit 0，覆盖 Python 工具、格式、workspace 严格 Clippy、workspace
测试、doctest、readiness、observer 和 small-stack controller。该结果不能代签当前修复。

独立复核随后检查了 closed lifecycle producer 在前台 poll 前的普通 terminal 输入路径，
确认既有 `end_reason()` 已经让 `is_open()` 和 `try_write()` fail closed。此前添加的
等价 `lifecycle_end_published()` 判断已移除，并保留普通输入回归测试。复核同时记录
`try_write()` 检查到发送之间的并发时间窗，该边界仍需单独设计和验证。

传输关闭门禁、worker 失败终态和尾部输出排空的当前修复见
[ADR-0165](0165-transport-close-gate-and-review-binding-bounds.md)及其专项记录。

真实供应商请求、完整 Agent 客户端流程、真实 SSH/Podman 长流程、macOS/Windows/Linux
原生窗口、IME、辅助技术、签名、公证、安装升级、发布制品和最终产品验收仍需单独记录。
