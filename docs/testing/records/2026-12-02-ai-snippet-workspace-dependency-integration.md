# AI 审核命令片段与 workspace 依赖集中化测试记录

日期：2026-12-02，时区 Asia/Shanghai。

## 范围

本记录覆盖当前整合工作树中的两项变更：

- AI shell 建议和诊断计划步骤统一通过 `AssistantEvent::SaveSuggestion` 保存为本地命令片段。
- 直接依赖集中到根 `Cargo.toml` 的 `[workspace.dependencies]`，成员 crate 使用
  `workspace = true` 继承。

最后一个已提交源码基线为分支 `feature/window-lifecycle-close-reconnect-20261202` 的
本地提交 `4499c1626aafc3816d4dd285144b5ef5d841b2d8`，工作树还包含尚未提交的审核绑定、
保存回调和生命周期投影改动。`8013011` 是本批状态文档的前一个基线。最终源代码 SHA、
远端 SHA 和完整门禁结果会在整合提交后补写到本记录。旧测试记录中的 Rust 1.100.0 只描述
各自历史源码，不代表本次环境。

## 工具链和环境

```text
rustc 1.100.1 (20ddd0171 2026-11-25)
cargo 1.100.1 (3acc79c0c 2026-11-05)
```

仓库没有 `rust-version`、`rust-toolchain`、`rust-toolchain.toml` 或其它工具链 pin。
本次验证直接使用开发环境提供的 Rust/Cargo 1.100.1。项目仍只对直接 registry 依赖使用
`x.y`，Cargo.lock 保留实际解析版本。

共享 target 归属按照 `docs/testing/SHARED_TARGET.md` 处理。当前 target 的 Rust 编译指纹
已确认来自 Rust 1.100.1。构建和测试命令串行执行。

## AI 片段行为

专项覆盖以下行为：

- shell 建议和诊断计划步骤都先经过 `CommandProposal::review`；
- `SaveSuggestion` 携带命令正文、target、session identity、review ID、`reviewed_at` 和
  response revision，并在消费后删除一次性绑定；
- Workspace 在打开草稿和最终保存前重新核对 response revision、会话、target、审核有效期和配置状态；
- 审核命令正文在编辑器中锁定；
- AI 片段第一次保存点击只进入二次确认；
- target 切换、会话关闭和审核失效时 fail closed；
- StateStore 冲突保留完整草稿和错误；
- 保存片段不执行命令，也不持久化 session、target、凭据、AI 上下文或 review 状态；
- Frost、Graphite、Lavender、Light/Dark 和中英文界面继续使用同一套视图代码。

## 已执行命令

以下历史命令均在当前工作树执行，使用锁定依赖和 Rust/Cargo 1.100.1。

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo check -p keelshell-app --tests --locked` | exit 0 |
| `cargo clippy --locked -p keelshell-app --bin keelshell-app --tests -- -D warnings` | exit 0 |
| `cargo test -p keelshell-app --locked command_review_target -- --test-threads=1` | 5 passed，1407 filtered |
| `cargo test -p keelshell-app --locked snippet_editor -- --test-threads=1` | 11 passed，1401 filtered |
| `cargo test -p keelshell-app --locked ai_snippet_save -- --test-threads=1` | 6 passed，1406 filtered |
| `python3 -B -m unittest discover -s scripts -p 'test_*.py'` | 529 passed，3 skipped |
| `PYTHONPATH=scripts python3 -B -m unittest scripts.test_check -v` | 3 passed |
| `python3 -B scripts/check.py --policy-only` | exit 0 |
| `cargo metadata --no-deps --format-version 1 --locked` | exit 0 |
| `git diff --check` | exit 0 |

## 续接验证

本次续接先依据 `docs/testing/SHARED_TARGET.md` 清理当前应用包的共享 target 产物，
再在同一工作树串行执行专项测试。当前新增测试和修复结果如下。

| 命令 | 结果 |
| --- | --- |
| `cargo check -p keelshell-app --locked` | exit 0 |
| `cargo test -p keelshell-app --locked assistant::tests::reviewed_snippet_binding -- --test-threads=1` | 2 passed |
| `cargo test -p keelshell-app --locked workspace::tests::ai_command_review_target -- --test-threads=1` | 1 passed，1419 filtered |
| `cargo test -p keelshell-app --locked snippet_editor::tests -- --test-threads=1` | 11 passed |
| `cargo test -p keelshell-app --locked workspace::tests::ai_snippet_save -- --test-threads=1` | 10 passed |
| `cargo test -p keelshell-app --locked workspace::tests::session_tabs -- --test-threads=1` | 9 passed |
| `cargo test -p keelshell-app --locked i18n::tests -- --test-threads=1` | 5 passed |

并行启动 session tabs 专项时曾出现 1 项既有生命周期竞态，单独串行重跑仍失败，
原因是标签栏投影复用了前台输入生命周期。修复为标签栏读取最新 watch 状态、输入路径
继续使用前台投影后，串行 9 项全部通过。第一轮完整门禁随后发现 `remote_only` 架构守护
测试把根 workspace 中供其他 crate 使用的 `nix` 误判为 session 的实际依赖。修复测试为
分别检查 session manifest 的实际依赖和根表中禁止出现的 `portable-pty` 后，专项
`cargo test -p keelshell-session --locked --test remote_only -- --test-threads=1`
为 6 项通过。该两次首次失败的原始输出保留在本次会话记录中。

新增回归验证了片段编辑器打开后 AI 回复发生变化时，最终保存会被拒绝并保留完整草稿，
不会写入 StateStore，也不会向远端终端发送命令。

## 当前工作树完整门禁

2026-12-03 使用 Rust/Cargo 1.100.1，在清理当前 workspace 包 target 产物后执行的第二轮
`python3 -B scripts/check.py` 属于 TransportGate 和审核绑定回收修复前源码，结果为
exit 0。Python 工具测试为 529 项通过、3 项跳过，格式检查、workspace 严格 Clippy、
workspace 测试、doctest、readiness controller、observer controller 和 small-stack
controller 均通过。应用测试阶段为 1422 项通过、0 项失败、2 项忽略。当前门禁还记录了
macOS linker 的 unwind 表大小 warning，未影响命令 exit 0。该结果不能代签当前修复，
修复后的专项命令见[新测试记录](2026-12-03-transport-close-gate-and-review-binding.md)。
完整门禁的具体命令输出由本次会话保留，不能扩大为三平台原生桌面、真实供应商、完整
SSH/Podman 长流程或发行验收。

独立复核随后检查了 closed lifecycle producer 在前台 poll 前的普通 terminal 输入路径，
确认既有 `end_reason()` 已经让 `is_open()` 和 `try_write()` fail closed。此前添加的
等价 `lifecycle_end_published()` 判断已移除，并保留普通输入回归测试。复核同时记录
`try_write()` 检查到发送之间的并发时间窗，该边界仍需单独设计和验证。修订后的专项、
最终提交和远端 SHA 读回仍待绑定。

## 待完成验证

本记录当前仍未绑定到最终整合提交的结果如下：

- 独立非作者代码与功能复核；
- 远端分支推送、main 合并和 local/tracking/remote SHA 读回；
- 三平台原生桌面、真实 SSH/Podman 长流程、真实 AI provider、辅助技术和发行验收。

这些边界不能由上述 focused 或 headless GPUI 结果代签。
