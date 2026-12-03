# 传输关闭门禁与审核绑定回收测试记录

日期：2026-12-03，时区 Asia/Shanghai。

## 范围

本记录覆盖当前工作树中以下修复：

- `TransportGate` 统一终端命令入队、SSH bridge 关闭检查、生命周期投影和 ZModem resume；
- bridge 在 worker 创建失败时保存原始启动错误并发布 `Ended(ConnectionClosed(Unknown))`；
- shell 已确认终态后继续排空尾部输出；
- AI 审核绑定清理过期记录并限制为最多 32 项。

当前最后一个已提交源码基线仍为
`4499c1626aafc3816d4dd285144b5ef5d841b2d8`。本记录的专项结果绑定当前工作树，
最终源代码 SHA、远端 SHA 和完整门禁结果在提交后补写。

## 工具链

```text
rustc 1.100.1 (20ddd0171 2026-11-25)
cargo 1.100.1 (3acc79c0c 2026-11-05)
```

workspace 集中声明最低 Rust 版本 `1.100`，仓库没有 `rust-toolchain`、
`rust-toolchain.toml` 或其它精确工具链 pin。本次命令使用开发环境提供的
Rust/Cargo 1.100.1。直接 registry 依赖继续使用 `x.y` 声明，Cargo.lock 保留实际
解析版本。

## 专项命令

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --all` | exit 0 |
| `git diff --check` | exit 0 |
| `cargo check -p keelshell-app --locked` | exit 0 |
| `cargo test -p keelshell-app --locked initial_ended_lifecycle_is_visible_before_foreground_poll -- --test-threads=1` | 1 passed |
| `cargo test -p keelshell-app --locked closed_ready_lifecycle_rejects_terminal_input_before_foreground_poll -- --test-threads=1` | 1 passed |
| `cargo test -p keelshell-app --locked closed_transport_marker_rejects_stale_connected_projection -- --test-threads=1` | 1 passed |
| `cargo test -p keelshell-app --locked zmodem_resume_is_discarded_after_transport_close -- --test-threads=1` | 1 passed |
| `cargo test -p keelshell-app --locked zmodem_control_is_rejected_after_transport_close -- --test-threads=1` | 1 passed, 1429 filtered out |
| `cargo test -p keelshell-app --locked worker_start_error_remains_visible_after_unknown_lifecycle_end -- --test-threads=1` | 1 passed, 1429 filtered out |
| `cargo test -p keelshell-app --locked reviewed_snippet_bindings_expire_and_remain_bounded -- --test-threads=1` | 1 passed |
| `cargo test -p keelshell-app --locked ssh_bridge -- --test-threads=1` | 15 passed |

## 修复后完整工程门禁

在完成专项验证后，按 `docs/testing/SHARED_TARGET.md` 先清理六个 workspace 包的共享
target 产物：

```text
cargo clean --locked --offline -p keelshell-app -p keelshell-core -p keelshell-session \
  -p keelshell-ai -p keelshell-mcp -p keelshell-platform
```

清理命令 exit 0，移除当前六个本地包的 62,126 个产物和约 17.3 GiB。随后在同一工作树
使用 Rust/Cargo 1.100.1 执行：

```text
python3 -B scripts/check.py
```

脚本按顺序完成依赖策略、Python 工具测试、格式、严格 Clippy、workspace 测试和三个
AI controller 阶段，没有输出失败异常。workspace 测试共解析 102 个 Rust 测试套件，
统计为 `3505 passed / 0 failed / 68 ignored`。其中 `keelshell-app` 为
`1428 passed / 0 failed / 2 ignored`，`keelshell-core` 为 `262 passed / 0 failed`。
Python 工具测试为 `529 passed / 3 skipped`。readiness、observer 和 small-stack
controller 均完成，输出均报告断言和场景组通过，未调用供应商 CLI 或模型。

本次首轮外层终端回执曾使用 zsh 只读变量名，导致包装命令没有读回脚本退出码。随后
使用独立日志和 `pipestatus` 读取真实命令状态，脚本完成后返回
`CHECK_EXIT_CODE=0`。日志完整到达 `after-small-stack-controller`，且脚本本体没有失败
输出。

## 失败与修复

第一次运行 `ssh_bridge` 专项时，`blocked_input_preserves_tail_and_exit_when_write_fails`
返回 `bridge lost tail`。关闭标记在 shell 终态发布后使 pump 立即退出，跳过了仍在
协议输出队列中的尾部数据。

修复后，pump 只在尚未确认 shell 终态时响应外部关闭。已确认终态仍使用原有有界预算
排空尾部。该测试单独重跑通过，随后完整 `ssh_bridge` 专项为 15 项通过、0 项失败。

## 当前状态

当前专项和修复后完整门禁通过。格式、编译和 bridge／lifecycle／ZModem／审核绑定回归
已绑定本工作树。完整 `scripts/check.py` 返回 `0`，workspace 测试为
`3505 passed / 0 failed / 68 ignored`，其中 `keelshell-app` 为
`1428 passed / 0 failed / 2 ignored`，Python 工具测试为 `529 passed / 3 skipped`。

## 独立非作者复核

独立复核 agent 以当前工作树的有效内容为对象，包含已暂存和未暂存差异。复核时没有修改
源码、文档、索引或资源，也没有提交、推送、清理资源或运行整仓长门禁。本轮执行 3 个
只读检查，结论如下：

| 严重级别 | 发现 |
| --- | ---: |
| P0 | 0 |
| P1 | 0 |
| P2 | 0 |
| P3 | 0 |

复核确认关闭门禁、生命周期投影、尾部输出排空、worker 启动错误、ZModem 控制阻断、
审核绑定一次性消费与回收以及保存回调上下文校验均覆盖当前实现。两个边界继续保留在验收
范围中。关闭标记设置前已经被工作线程取出的字节可能仍进入异步 I/O。审核绑定的主动过期
清理在响应失效或下一次绑定写入时触发，保存事件仍通过审核时间和 response revision
校验限制复用。

最终独立复核没有发现需要阻断合并的问题。

本记录不能证明三平台原生桌面、真实供应商、完整 SSH/Podman 长流程、辅助技术、签名、
安装升级或发行验收。
