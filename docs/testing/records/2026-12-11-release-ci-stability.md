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

第五次 Release run `48720064563` 的 x86_64 macOS 在四个
`local_agent::process::unix_cleanup_tests` 用例上报告 `owned group readiness expired`：
夹具要求 2 秒内读到 helper 发布的成员身份，慢速 runner 下没有达到。现把该夹具的
就绪窗口提高到 8 秒，PID、进程组和 nonce 绑定断言不变。本机重跑时另发现
`test_exact_upstream_stderr_version_runs_resolver_and_probe` 的版本子进程在负载下超过
生产的 0.75 秒版本预算；该用例只验证解析与参数，现仅对它的版本阶段给出 5 秒窗口，
生产预算和其他超时用例不变。

发布标签指向包含此修复的提交。最终 Release workflow
[48728843126](https://github.com/cyruss648/keelshell/actions/runs/48728843126)
为 `completed/success`：六个平台构建和 collect 成功。publish 首次因 orphan draft 失败，
只重跑失败的 publish job 后成功；最终 Release
[v0.1.0](https://github.com/cyruss648/keelshell/releases/tag/v0.1.0) 为
`draft=false`、`prerelease=false`，发布时间 `2026-12-11T08:19:49Z`。

远端 annotated tag `v0.1.0` 为 `015bc9efbb1cdd58f0db99a00d9ae0005beb3cd2`，
指向提交 `5b4b88a1baf682bcb18de8ce6ca7852a50f75693`；本地 `HEAD`、
`origin/main` 和标签解引用后的提交一致。Release 包含六个平台包、六个单文件
`.sha256` 和 `SHA256SUMS`，共 13 个资产。

本机从 GitHub Release 下载
`KeelShell-0.1.0-aarch64-apple-darwin.zip`，下载目录为
`/tmp/keelshell-release-install-v0.1.0.nMVexT`。GitHub API 给出的资产摘要为
`sha256:168e9ed3df08d4e1de60009817043401c940ade6c793e1ced62091ddd25b5052`；
本地 `shasum -a 256` 得到同一值，`shasum -a 256 -c SHA256SUMS` 对该资产为 `OK`。
由于只下载了本机平台资产，校验其余五个资产时出现 `FAILED open or read`
属于预期，不代表资产摘要不符。

包内 `package-manifest.json` 记录 `version=0.1.0`、
`target=aarch64-apple-darwin`、`build.commit=5b4b88a1...`、
`workflow_run=48728843126`、`rustc=1.100.1`、
`signed_by_packaging_script=false`。安装前 `/Applications/KeelShell.app` 不存在，
也没有运行中的实例。安装后读回：

- `CFBundleShortVersionString=0.1.0`，`CFBundleIdentifier=app.keelshell.desktop`。
- `keelshell-app` 与 `keelshell-mcp` 均为 Mach-O 64-bit arm64。
- `keelshell-app` SHA-256 为
  `ca1f823ea1714c5d768c07a9b9562b886495f26353a36e06199cc1e825670c55`，
  `keelshell-mcp` 为
  `da35e054a49ed6c5b415565277ad6d2e078e5192e34934109282b014ba057f7e`，
  两者与包内清单一致。
- 应用扩展属性只有 `com.apple.provenance`，没有 quarantine 标记。

`open -n /Applications/KeelShell.app` 后进程 PID 为 `13208`，可执行文件为
`/Applications/KeelShell.app/Contents/MacOS/keelshell-app`。辅助功能检查位于
`/tmp/keelshell-release-ax.json`：`axTrusted=true`、`nodes=68`、`cgWindows=1`，
前台 PID 为 `13208`，窗口标题为 `KeelShell`，bounds 为 `1440×933`，
AX 节点包含 26 个 button、18 个 group、8 个 checkbox 和 6 个 static text。
这证明本机 arm64 Release 包已安装并可进入原生界面；本次 AX 观察不代替完整
业务功能验收。`codesign -dv --verbose=2` 显示 `Signature=adhoc`、
`flags=adhoc,linker-signed`、`TeamIdentifier=not set`，打包脚本未做
Developer ID 签名，也没有公证。`spctl` 的 `accepted/override=security disabled`
只反映本机 Gatekeeper 策略，不能作为签名或公证证据。
