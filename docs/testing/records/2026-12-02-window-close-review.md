# 窗口关闭审核信息层级 — 2026-12-02

日期：2026-12-02（Asia/Shanghai）

范围覆盖窗口关闭审核的意图、范围、窗口摘要、未确认清理提示、双语无障碍标签和
窗口 owner 清理状态。实现位于
`crates/keelshell-app/src/workspace/window_lifecycle.rs`，生产 GPUI 回归位于
`crates/keelshell-app/src/workspace/tests/windows.rs`。

## 实现

- `CloseIntent` 提供关闭窗口、退出应用和安装更新三种标题与影响范围文案。
- `CloseReview` 快照保存稳定窗口序号和当前主机上下文，并继续绑定现有会话、草稿、
  pane revision 与窗口身份。
- 审核弹窗增加主题化标题、范围卡片、风险提示、每窗口摘要卡和固定底部操作。
- 未确认清理状态保留原始意图，显示人工核对提示，并要求用户显式确认后重新生成审核。
- 窗口摘要卡使用 Group 语义和中英文完整无障碍标签，所有视觉值来自语义 Palette、
  组件 token 和 GPUI Kit 图标资源。

## 定向验证

命令和结果如下。

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --all` | 通过 |
| `git diff --check` | 通过 |
| `cargo test --locked -p keelshell-app --bin keelshell-app workspace::tests::windows::window_close_cancel_preserves_drafts_and_terminal_input` | `1 passed / 0 failed` |
| `cargo test --locked -p keelshell-app --bin keelshell-app workspace::tests::windows::unknown_quit_cleanup_releases_global_quit_lock_without_retry` | `1 passed / 0 failed` |
| `cargo test --locked -p keelshell-app --bin keelshell-app workspace::tests::windows::` | `19 passed / 0 failed` |
| `cargo clippy --locked -p keelshell-app --bin keelshell-app --tests -- -D warnings` | 通过 |

测试二进制在当前 worktree 的独立 `target` 目录中重新生成。完整测试清单包含本批
新增的关闭审核断言，窗口专项运行时为 `19` 项通过、`0` 项失败。

## 边界

本记录证明源码和 GPUI 测试控制器的行为。它不证明 macOS/Windows/Linux 原生窗口
外框、物理鼠标与键盘、IME、VoiceOver/NVDA、多显示器几何、真实远端 SSH、Podman
长流程、外部 AI provider、签名、公证、安装升级或完整发行验收。共享配置和窗口清理
的既有未知结果、撤权和有界回收约束继续有效。
