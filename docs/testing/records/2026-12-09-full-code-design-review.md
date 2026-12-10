# 2026-12-09 全量代码与设计评审记录

## 范围与基线

- 工作区：`/Users/hdh/work/develop/projects/keelshell`
- 起始提交：`c6f2eb80c6c4e178feef6bde66c4186d8a7fb8c8`，local、tracking、`origin/main` 一致，工作区干净。
- 本轮改动后提交：`f7225a609d18cf632be789f186e1cf4d361c4a4b`，本地、tracking 与 `origin/main` 已读回一致。
- 评审方式：四个独立只读 agent 并行覆盖 core/session、app/AI/MCP/platform、需求与 ADR 矩阵、测试覆盖缺口；主会话逐条复核并修复确认问题。
- 规模：6 个 crate，633 个 `.rs`，约 327,135 行 Rust；测试属性约 3,590 项，Python `test_*` 函数约 535 项（本轮门禁精确计数见下）。

## 评审结论

P0 为零。确认并处理两项实现问题（1 项 P1、1 项 P2）、一项门禁驱动 P2 缺口和多项 P3 文档证据漂移。

| 级别 | 问题 | 证据 | 处理 |
| --- | --- | --- | --- |
| P1 | 多窗口更新审核后，安装 helper 在所有窗口完成清理前启动，可能在旧进程仍存活时改写安装目录 | `crates/keelshell-app/src/workspace/window_lifecycle.rs`、`crates/keelshell-app/src/updater.rs` | 审核只进入 `InstallPending`；所有参与窗口清理完成后才启动 helper；helper 在写目标前等待旧进程退出；启动失败恢复审核状态且保留 staged 包 |
| P2 | SOCKS5 取消分支复用握手截止时间，已 admitted 的 channel open 可能在截止边界被误判为未确认并断开共享 SSH | `crates/keelshell-session/src/forwarding/socks.rs:210-224`、`crates/keelshell-session/tests/fixtures/socks.rs:359` | 取消后为 admitted open 使用独立 1 秒宽限期；未 admitted open 不启动 SSH 请求；文档说明和负例测试同步更新 |
| P2 | `scripts/check.py` 的命令序列、首失败即停、`--policy-only` 与 `--fresh-dependencies` 顺序没有 driver 级测试 | `scripts/check.py`、`scripts/test_check.py` | `check.main` 接受显式 argv；新增 4 项 driver 测试并抑制测试夹具输出 |
| P3 | `PROJECT_STATUS.json` revision/summary/recent commits、`PROJECT_STATUS.md` 编辑器待验行、产品文档和两篇 ADR 状态与 12 月 9 日原生验收记录冲突 | `docs/PROJECT_STATUS.json`、`docs/PROJECT_STATUS.md`、`docs/product/REMOTE_TEXT_FORMAT.md`、`docs/product/TEXT_CONFLICT_MERGE.md`、`docs/adr/0121-*`、`docs/adr/0122-*` | 修正为当前提交与 12 月 9 日源码基线分层的表述，保留平台边界 |

## 新增与加强的测试

- `crates/keelshell-app/src/updater/tests/automatic/painted_actions.rs`
  - `reviewed_install_waits_for_helper_until_all_windows_finish_cleanup`：测试二进制不是可替换安装布局，审核按生产门禁拒绝且不进入 `InstallPending`；真实安装布局下的延迟启动由代码路径和聚合清理状态绑定。
- `crates/keelshell-session/tests/fixtures/socks.rs`
  - `socks_unadmitted_open_cancellation_preserves_shared_ssh`：未 admitted 的部分请求取消后不启动 SSH open，共享 session 仍可执行命令。
- `scripts/test_check.py`
  - `test_policy_only_skips_gate_commands`
  - `test_fresh_dependency_check_is_the_only_policy_only_command`
  - `test_gate_runs_expected_command_sequence`
  - `test_gate_stops_on_first_failed_command`

## 当前源码门禁

- `python3 -B scripts/check.py`：最终完整门禁 `exit=0`，原始日志 `/tmp/keelshell-full-review-final4-check.log`。该日志包含本记录所述的全部评审、修复与最终状态文档更新；第三轮日志 `/tmp/keelshell-full-review-final3-check.log` 为收紧 helper 等待身份来源和启动失败恢复路径之前的同量级回执，保留作为过程证据。
- 依赖版本政策、格式和严格 Clippy：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings` 均已退出 0。
- Python 工具测试：`546 tests / 3 skipped`，OK；其中 gate driver 新增 4 项测试。前一轮基线为 `542 tests / 3 skipped`。
- Rust workspace：`cargo test --workspace --locked -- --test-threads=4` 汇总 `3506 passed / 0 failed / 68 ignored`，其中 `keelshell-app` 为 `1429 passed / 0 failed / 2 ignored`。
- Rust doctest：15 passed / 0 failed（涵盖 5 个 crate 的 doc-test 条目；另有 10 ignored 属于前一项 workspace 测试集合）。
- 独立 controller 专项：readiness error 11/11 passed；observer IO-error 原始成功、8 秒超时和 scratch 诊断回执全部通过；small-stack 在 `Codex CLI` 与 `Claude Code` 两种 adapter 下全部断言与场景组通过，全程未调用供应商 CLI 或模型。
- 收尾一致性：`git diff --check` 与 `python3 -m json.tool docs/PROJECT_STATUS.json` 通过；提交后另读回本地、tracking 与 `origin/main` SHA。

## 2026-12-10 CI 失败修复

- GitHub `Quality` run `48337079148` 的 `native (windows-2025)` 在 `Rust quality gate` 失败；macOS job 被取消，Ubuntu job 成功，`Windows monitor integration` run `48337079147` 成功。
- 失败测试为 `crates/keelshell-ai/tests/header_name_secrets_http.rs::snapshot_known_names_reject_all_nine_protocol_operations_without_http`。其夹具在关闭监听器后立即重绑同一 `127.0.0.1:0` 地址，Windows 返回 `Os { code: 10048, kind: AddrInUse }`。产品凭据拦截断言在此之前已经通过，错误来自夹具的端口释放确认方式。
- 夹具现在对 `AddrInUse` 做 5 秒有界重试，其它 I/O 错误仍立即失败，最终仍要求地址可以重绑；没有放宽凭据发送前拦截、HTTP 零连接或监听器回收断言。
- 本地复验：`cargo fmt --all --check`、`cargo clippy -p keelshell-ai --all-targets --locked -- -D warnings` 和 `cargo test -p keelshell-ai --test header_name_secrets_http --locked -- --test-threads=4` 均通过，测试 4/0/0。
- 同一 `Quality` run 的 `native (ubuntu-24.04)` 在长时间全量矩阵的末尾出现 `saturated_pending_files_scroll_to_middle_and_last_clickable_reviews` 失败，注册路径中目标按钮已由 `PendingReview` 转为其它状态；该失败发生在 `1429 passed` 之后，属于共享 300 秒审核期限被大型 UI 矩阵耗尽的测试时长问题。矩阵现在只对夹具中的这些 proposal 延长测试期审核期限，生产 300 秒期限和过期检查不变，专项重新编译后 1/1 通过。
- 本机首轮完整门禁另外暴露 traceroute 离线 Python 夹具在 0.75 秒版本探测预算下偶发超时；独立重复未稳定复现，原始日志 `/tmp/keelshell-ci-48438849070-check.log` 保留。随后恢复该文件到已提交字节，避免未经复核放宽生产夹具期限。
- 最终候选的完整门禁 `python3 -B scripts/check.py` 已 `exit=0`，原始日志 `/tmp/keelshell-gate-final-r1.log`：Python 546/3 skipped、格式、workspace/all-targets 严格 Clippy、普通 Rust 3506/0/68 ignored（其中 `keelshell-app` 1429/0/2）、readiness/observer/small-stack 控制器均通过。
- 修复提交 `2e7454d5db84b0b9b2f4a0afdfcce685de1b9478` 后的 `Quality` run `48438849070` 在 Windows `Rust quality gate` 再次发现测试平台假设失败：`reviewed_install_waits_for_helper_until_all_windows_finish_cleanup` 假定测试二进制在所有平台都不是可替换安装布局，但 `installation_root()` 对 `windows-msvc` 会把任何绝对可执行文件的父目录视为安装根目录，因而 `install_reviewed` 返回 `true`。该测试现显式设置不受支持的 target，使审核门禁在所有平台一致拒绝，并保持失败状态；测试不会调用 `start_reviewed_helper`，不会复制或启动测试二进制。

## 需求覆盖与开放边界

已由当前或绑定源码证据关闭：架构分层、依赖策略、AI 显式审核、凭据存储边界、host key fail closed、MCP 提案授权、编辑器原始字节与备份、三方合并采用、迟到保存、连续无末尾 LF 保存、命令面板不绕过审核、传输未知结果隔离、监控按项降级。

仍开放，不能宣称全量产品验收通过：

1. Windows/Linux 真实桌面启动、输入、退出、主题、语言与窗口矩阵。
2. 物理 `900×580` 关键动作可达性和焦点矩阵。
3. IME/CJK/RTL、VoiceOver/NVDA 辅助技术矩阵。
4. 六目标签名、公证、隔离安装、升级、回滚、重启与卸载数据保留。
5. 真实 AI 供应商、外部 MCP 客户端、撤权重连与未知结果矩阵。
6. FILE-05/M4 高级传输，独立 peer Zmodem 空文件与严格 `OO` 矩阵。
7. 真实 ICMP/traceroute 取消回收、OS 凭据库锁屏与崩溃回读。
8. 本地 Agent 三平台孤儿进程与清理失败 UNKNOWN 矩阵。

本记录只覆盖上述明确列出的已验证项；开放项需另建绑定当前源码的证据，不能用历史成绩或 headless 测试代签。
