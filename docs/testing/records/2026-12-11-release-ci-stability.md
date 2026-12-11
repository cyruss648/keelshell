# 2026-12-11 Release CI 稳定性修复

首个 `v0.1.0` Release run `48685905367` 已通过 validate 和五个平台构建，
但 `Build x86_64-apple-darwin` 的 Quality gate 两次失败，collect 与 publish 因而跳过。

第一次失败为 `workspace::tests::remote_completion::pending_cancel_input_and_tab_switch_discard_network_results`
等待远程 READDIR 句柄时超过 3 秒；同文件既有异步结果等待使用 6 秒。
第二次失败为 `local_agent_process` 的 `configured_budget_cases` 在 Claude 夹具帧间被
CI 调度暂停，5 秒请求期限触发 `EmptyReply`。两处都只放宽测试等待窗口，保留
输出字节预算、`OutputTooLarge` 分类、协议完整性和清理断言。

修复后的本机完整门禁 `/tmp/keelshell-release-fix-gate.log` 为 `EXIT=0`：
Python `546 passed / 3 skipped`，Rust workspace 104 个测试组共
`3515 passed / 0 failed / 73 ignored`，格式化、严格 Clippy、依赖政策和
readiness/observer/small-stack 三个独立阶段全部通过。

第二次 Release run `48701110626` 暴露 runner 差异：x86_64 macOS 的 active stable
从 `1.100.1` 回退到 `1.98.0`，低于 workspace 的 `rust-version = "1.100"`，
cargo 在 Clippy 阶段直接拒绝构建。`setup-build` 现在读取 workspace MSRV，仅在
runner 工具链低于该值时刷新 stable；项目不增加精确工具链 pin。脚本语法、
版本比较和 YAML 均已在本地校验。

第三次 Release run `48702920448` 的五个平台构建成功，x86_64 macOS 在
`archive_validation::tests::actual_archive_validation_python_safety_suite_runs_under_the_default_gate`
失败：Python 的 `test_actual_review_command_has_no_user_arguments_or_persistent_script`
在 CI 上超过默认 1 秒单命令预算，得到 `timed_out/-9`。现在只有该测试把命令期限
提高到它已有的 9 秒总期限；固定审查命令、进程组清理和 32768 字节输出预算不变。
单独 Python 套件 `30 tests / OK`，第三次完整门禁 `/tmp/keelshell-release-fix-gate-r2.log`
为 `EXIT=0`。

第四次 Release run `48717159746` 的 macOS arm64 在 `progress_admission_cases`
断言最后一条进度为 `Finalizing` 时读到 `ProtocolCompleted`。进度通道按设计是
非阻塞、无强顺序保证的观察事实；测试现在在 3 秒有界窗口内继续读取同一通道，
直至观察到 `Finalizing`，请求结果与清理断言不变。完整门禁
`/tmp/keelshell-release-fix-gate-r3.log` 为 `EXIT=0`。

发布标签指向包含此修复的提交；发布完成后的资产、SHA-256、安装和启动证据在本文件续记。
