# SSH 会话标签状态提示 — 2026-11-13

## 范围与结论

本片为工作区会话标签增加连接状态点、双语状态 description 和关闭 tooltip。
会话实体、标签排序、活动切换、关闭路由、焦点恢复、草稿和终端写入边界没有改变。

实现修订 SHA：
`e3b9060d7b7733e0aaea121728f3fa21b7f5186b`。

结论：**focused 修订门禁通过；新的完整工程门禁、独立复核和原生桌面验收仍待
执行**。

## 实现

- `session-tab` 为每个标签增加 `session-status-dot`，颜色来自 `Palette` 的
  `muted`、`success` 和 `warning` 语义 token；
- `aria_description` 复用终端当前状态文本，支持中文和英文；
- `close-tab` 增加 “关闭 SSH 会话 / Close SSH session” tooltip；
- `SessionTabStatus` 统一生命周期到语义颜色的映射，视图与回归共享同一投影；
- 新增 GPUI 回归驱动真实 lifecycle source，覆盖 Starting、Ready、typed Ended 和
  producer 关闭后的 Unknown fail-safe，检查 `muted/success/warning` registry token、
  中英文状态 description、关闭动作的双语 tooltip 语义，并继续检查活动标签的关闭
  控件在窗口边界内。

## 命令与结果

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo test -p keelshell-app --bin keelshell-app session_tabs --locked --offline -- --test-threads=1` | `8 passed / 0 failed / 1123 filtered out` |
| `cargo test -p keelshell-app --bin keelshell-app workbench_layout --locked --offline -- --test-threads=1` | `10 passed / 0 failed / 1121 filtered out` |
| `cargo clippy -p keelshell-app --locked --offline --all-targets -- -D warnings` | 通过；保留已有 `anyhow` workspace dependency warning |
| `git diff --check` | 通过 |
| `python3 scripts/check.py` | 本次修订后待重新执行；上一提交已有 `0` 回执不能代签本片修订 |

本片没有引入依赖、凭据、网络调用或真实客户机器操作。测试夹具没有向 SSH
传输写入字节。

## 验收边界

当前记录只覆盖受控 GPUI 渲染树和应用内事件路由。macOS/Windows/Linux 原生窗口、
真实窗口截图、VoiceOver/NVDA、IME、像素对比度、真实 SSH/Podman 长流程、安装包、
签名和公证仍未由本片证明。
