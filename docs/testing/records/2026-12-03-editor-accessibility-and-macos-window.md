# 编辑器动作可达性与 macOS 多窗口原生补验 — 2026-12-03

## 范围

本次补验绑定当前仓库 `main` 的源码提交 `49f46b7ee36b21efe6bfaa7d0400da84a603d48c`，
源码树为 `a3cd13fc2b004b75c1b6ca310df7be9f7cc4e41e`，本机使用 Rust/Cargo
`1.100.1`。验证分为当前源码重新编译后的 GPUI 专项、严格 Clippy、隔离 macOS arm64
包启动和多窗口关闭审核。没有使用旧测试二进制、旧应用包或旧源码结果。

## 当前源码专项

按 `docs/testing/SHARED_TARGET.md` 先清理六个 KeelShell workspace 包的共享 target
产物，再串行执行以下命令：

```text
cargo test --locked -p keelshell-app review_viewport -- --nocapture --test-threads=1
cargo test --locked -p keelshell-app conflict_merge -- --nocapture --test-threads=1
cargo test --locked -p keelshell-app editor_format -- --nocapture --test-threads=1
cargo clippy --locked -p keelshell-app --all-targets --all-features -- -D warnings
cargo build --locked -p keelshell-app --bin keelshell-app
```

结果如下：

- `review_viewport`：`12 passed / 0 failed / 0 ignored`
- `conflict_merge`：`35 passed / 0 failed / 0 ignored`
- `editor_format`：`20 passed / 0 failed / 0 ignored`
- 严格 Clippy：exit `0`
- 当前工作树应用构建：exit `0`

关键路径 `merge_adopt_save_keeps_late_newer_draft_and_rebases_next_save`、
`inline_editor_scroll_extent_includes_wrapped_actions_and_diff`、
`expanded_merge_versions_and_review_actions_fit_minimum_file_pane`、
`inline_merge_card_keeps_review_actions_visible_while_body_scrolls` 和
`independent_editor_format_no_newline_keeps_lf_policy_across_empty_and_plain_saves`
均在当前源码重新编译的测试二进制中通过。

随后在同一工作树串行运行 `python3 -B scripts/check.py`，返回 `0`。当前完整门禁
统计为 workspace Rust `3505 passed / 0 failed / 68 ignored`，其中
`keelshell-app` 为 `1428 passed / 0 failed / 2 ignored`，Python 工具测试为
`542 tests / 3 skipped`，独立 local-agent controller 为 `30 tests`，依赖版本策略、
`cargo fmt --all --check`、workspace 严格 Clippy、readiness、observer 和 small-stack
controller 均通过。

这些结果关闭了原生观察中已修复的 inline 底部动作布局源码阻断，覆盖合并采用、
完整保存审核、迟到新草稿、滚动动作区、最小支持尺寸的 headless GPUI 路径和连续
无换行保存。真实 macOS 编辑器上的合并采用、确认保存、迟到保存和连续无换行保存
仍需使用当前包与自有 SSH/SFTP 夹具完成。

## 隔离 macOS arm64 包

使用当前构建结果创建临时包：

```text
python3 packaging/package.py macos \
  --binary target/debug/keelshell-app \
  --mcp-binary target/debug/keelshell-mcp \
  --target aarch64-apple-darwin \
  --output /tmp/keelshell-continue-20261203/package-macos
```

打包脚本明确没有安装、签名或发布。包内文件摘要如下：

| 文件 | SHA-256 |
| --- | --- |
| `KeelShell.app/Contents/MacOS/keelshell-app` | `e37125022f247a2e0cced0fef17059f9426b1b3c3b4ba4c3afb8a7e909397259` |
| `KeelShell.app/Contents/MacOS/keelshell-mcp` | `5217cdf73c0afbca831fcf3a41621b5e62df0b22d27a281fd087fef223777c37` |
| `KeelShell.app/Contents/Info.plist` | `dd22add85ade50271b72d6e67859f36c19c9a64c88df25bf51d5a161a1973c70` |
| `KeelShell.app/Contents/Resources/KeelShell.icns` | `781f0bb16c48eb7dbd2281aae9b2b1267d59bab64b428b82333add377b107425` |

应用使用隔离数据目录启动，没有读取或覆盖现有 KeelShell 配置。

## macOS 原生观察

CUA 绑定当前临时包并取得以下观察：

- 默认工作区真实启动，连接库为空状态、快速连接表单、工作区工具栏和底部工具标签可见。
- `Graphite` 深色和 `Lavender` 浅色主题切换后，AX 文案和实际画面同步变化。
- 中文与英文界面切换后，工作区工具栏、连接表单、搜索占位符和空状态文案同步变化。
- 创建第二个工作区窗口后，工作区切换器 AX 状态显示 `Workspace windows 2`，两个窗口均为
  空连接状态。
- 退出审核显示 `Quit KeelShell` 及两个窗口的摘要，包含窗口序号、Quick connect、
  `0 SSH session` 和 `0 file draft`。
- 逐次确认关闭后，应用从 macOS 运行应用清单中消失。CUA 最后的应用回执返回
  `procNotFound`，对应应用进程已经退出。

当前控制器没有成功把物理窗口缩放到 `900×580`，因此紧凑窗口的物理 macOS 操作仍为
`UNVERIFIED`。当前源码的 `review_viewport` 和相关文件布局专项仍覆盖 `900×580`，
但这不能代替物理窗口证据。

## 隔离环境下的真实 SSH/SFTP 编辑闭环

第一次通过 `.app` 路径直接启动的观察没有可传递的 `KEELSHELL_DATA_DIR` 绑定，
只保留为原始观察，不计入隔离验收。随后从终端以以下方式启动包内 Mach-O，并由
原生控制器绑定 `app.keelshell.desktop`：

```text
KEELSHELL_DATA_DIR=/tmp/keelshell-continue-20261203/native-data-ssh-rerun \
  /tmp/keelshell-continue-20261203/package-macos/KeelShell.app/Contents/MacOS/keelshell-app
```

使用本机自有临时 OpenSSH 夹具、固定 ed25519 客户端密钥和一次性主机指纹，未连接
外部或客户主机。隔离数据目录实际生成 `state.json` 和备份文件，应用界面显示
中文工作区与真实端点 `hdh@127.0.0.1:64982`。

- 公钥认证完成，首次主机指纹显示后明确点击信任并重新连接。
- 终端输入 `printf isolated-native-command`，真实终端显示同样的输出并返回 shell
  提示符。
- SFTP 读取夹具目录中的 `fixture.txt`，编辑器显示原始 `base line` 与
  `second line`。
- 在真实编辑器中改为 `base line` 与 `edited native`，滚动到编辑器动作区并通过
  完整保存审核确认。审核显示 `24 → 24 字节`、UTF-8、LF、权限 `0644`、完整结果和
  固定确认/取消操作。
- 应用回报“远程文件已原子保存并完整读回”，并显示原内容备份路径。
- 独立 SSH 读回确认目标为 24 字节，SHA-256 为
  `29611efb953740f8b2bcb39976f9826a5091bb8426c43b0ad916f32c4cef2bc4`，正文为
  `base line\nedited native\n`。
- 独立 SSH 读回确认第二次保存产生的原内容备份为 24 字节、同一 SHA-256 和同一正文。
  第一轮运行产生的 22 字节原始备份 SHA-256 为
  `336ba86b62bfb9f606377f104bde4cd56b4cb520937088f0740c5c592a310bfa`，正文为
  `base line\nsecond line\n`。
- OpenSSH 夹具进程和隔离应用均在回执核对后停止，临时私钥和 sshd 配置不进入 Git。

这次闭环覆盖当前 macOS arm64 包上的真实 SSH 公钥认证、主机指纹确认、终端输入、
SFTP 读取、编辑器动作可达性、保存审核、原子发布和目标/备份完整读回。三方合并、
迟到新草稿、连续无换行保存、物理 `900×580`、Windows/Linux、IME、VoiceOver/NVDA
和真实客户主机仍保持开放。

## 同一工作树的真实 OpenSSH 互操作

在应用层补验前后，使用当前工作树的自有 disposable loopback OpenSSH 夹具串行执行：

- 普通 SSH/SFTP/PTY 互操作：`18 passed / 0 failed`，Darwin，48.888 秒。
- 本地、远端和 SOCKS loopback 转发：`6 passed / 0 failed`，Darwin，2.416 秒。
- Darwin 资源/进程/端口监控：`15 passed / 0 failed`，Darwin，5.815 秒。

三次回执的 `cleanup.observed_processes_stopped`、`cleanup.owned_processes_stopped` 和
`cleanup.temporary_directory_removed` 均为 `true`。夹具脚本没有修改用户 SSH 配置，
临时 host/client key 只在脚本自有目录内使用并在结束时回收。三次结果的边界仍是
loopback 协议与受控本机 Darwin 夹具，不能扩大为客户主机、Windows/Linux 或发行验收。

## 边界

本次没有连接真实客户主机，没有执行真实 Provider/OAuth 请求，没有创建业务 Run，没有
写入远端文件，没有覆盖安装现有应用，也没有签名、公证或发布。Windows/Linux 桌面、
IME、VoiceOver/NVDA、真实 SSH/SFTP 长流程、当前包上的 macOS 文件合并闭环和发行安装
仍保持开放。

