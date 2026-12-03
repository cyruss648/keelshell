# SSH 会话标签状态提示 — 2026-11-13

## 范围与结论

本片为工作区会话标签增加连接状态点、双语状态 description 和关闭 tooltip。
会话实体、标签排序、活动切换、关闭路由、焦点恢复、草稿和终端写入边界没有改变。

结论：**focused 与完整工程门禁通过；原生桌面验收未执行**。

## 实现

- `session-tab` 为每个标签增加 `session-status-dot`，颜色来自 `Palette` 的
  `muted`、`success` 和 `warning` 语义 token；
- `aria_description` 复用终端当前状态文本，支持中文和英文；
- `close-tab` 增加 “关闭 SSH 会话 / Close SSH session” tooltip；
- 新增 GPUI 回归检查状态点可见、尺寸不塌陷、状态 description 存在，并继续检查
  活动标签的关闭控件在窗口边界内。

## 命令与结果

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 通过 |
| `cargo test -p keelshell-app --bin keelshell-app session_tabs --locked -- --test-threads=1` | `7 passed / 0 failed / 1123 filtered out` |
| `cargo test -p keelshell-app --bin keelshell-app workbench_layout --locked -- --test-threads=1` | `10 passed / 0 failed / 1120 filtered out` |
| `cargo clippy -p keelshell-app --locked --offline --all-targets -- -D warnings` | 通过；保留已有 `anyhow` workspace dependency warning |
| `git diff --check` | 通过 |
| `python3 scripts/check.py` | 退出 `0`；app 测试清单 `1130` 项，普通测试全部通过，2 项 ignored；workspace 测试、14 项 doctest、严格 Clippy、依赖策略和 readiness/observer/small-stack AI controller 通过 |

本片没有引入依赖、凭据、网络调用或真实客户机器操作。测试夹具没有向 SSH
传输写入字节。

## 验收边界

当前记录只覆盖受控 GPUI 渲染树和应用内事件路由。macOS/Windows/Linux 原生窗口、
真实窗口截图、VoiceOver/NVDA、IME、像素对比度、真实 SSH/Podman 长流程、安装包、
签名和公证仍未由本片证明。
