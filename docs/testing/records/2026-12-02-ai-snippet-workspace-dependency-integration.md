# AI 审核命令片段与 workspace 依赖集中化测试记录

日期：2026-12-02，时区 Asia/Shanghai。

## 范围

本记录覆盖当前整合工作树中的两项变更：

- AI shell 建议和诊断计划步骤统一通过 `AssistantEvent::SaveSuggestion` 保存为本地命令片段。
- 直接依赖集中到根 `Cargo.toml` 的 `[workspace.dependencies]`，成员 crate 使用
  `workspace = true` 继承。

当前源码基线为分支 `feature/window-lifecycle-close-reconnect-20261202` 的本地提交
`8013011`，并包含尚未提交的工作树改动。最终源代码 SHA、远端 SHA 和完整门禁结果会在
整合提交后补写到本记录。旧测试记录中的 Rust 1.100.0 只描述各自历史源码，不代表本次
环境。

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
- `SaveSuggestion` 携带命令正文、target、session identity、review ID 和 `reviewed_at`；
- Workspace 在打开草稿和最终保存前重新核对会话、target、审核有效期和配置状态；
- 审核命令正文在编辑器中锁定；
- AI 片段第一次保存点击只进入二次确认；
- target 切换、会话关闭和审核失效时 fail closed；
- StateStore 冲突保留完整草稿和错误；
- 保存片段不执行命令，也不持久化 session、target、凭据、AI 上下文或 review 状态；
- Frost、Graphite、Lavender、Light/Dark 和中英文界面继续使用同一套视图代码。

## 已执行命令

以下命令均在当前工作树执行，使用锁定依赖和 Rust/Cargo 1.100.1。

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

## 待完成验证

本记录创建时以下结果还没有绑定最终整合提交：

- 独立非作者代码与功能复核；
- 当前源码的完整 `python3 -B scripts/check.py`；
- workspace doctest；
- 最终测试二进制库存核对；
- 远端分支推送、main 合并和 local/tracking/remote SHA 读回；
- 三平台原生桌面、真实 SSH/Podman 长流程、真实 AI provider、辅助技术和发行验收。

这些边界不能由上述 focused 或 headless GPUI 结果代签。
