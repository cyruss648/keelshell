# P1-04　授权回读、监听中断和 CLI 提前取消

2026-12-27，第 18 轮。从 [cce5914c 的原生门禁](2026-12-27-mcp-listener-and-grant-review.md#提交后的原生门禁)接续。
对应[改造方案第 11.6 节](../../REMEDIATION_PLAN.md#116-p1-04-外部客户端停用和窗口退出)中的 P1-04h、04i 与 04j。
本轮加强测试和验收脚本。应用增加一处仅测试时可用的读取接口，未改变生产授权规则、传输实现或模型请求。

## 验收输入

| 清单 | 项数 | SHA-256 |
| --- | ---: | --- |
| 构建、脚本、打包和工作流 | 763 | `f3c185a693f3b53749781c27e112e87173ea4fc6f09f364f4ea53046134abd28` |
| 实装回环独立构建快照 | 705 | `71b16e828587840559879227a882dbefb7cf469f9c63ef812e89d99197c80d8a` |
| AI 模块与根清单、锁文件 | 47 | `f8c189d51dabec55dc37278f78278602ca7b1f85e194cc05578a1271eb2862d5` |

相对父提交，公开输入变化 8 项。其中 3 项为应用和应用测试，1 项为 AI 集成测试，4 项为验收脚本及脚本测试。
47 项 AI 输入只有 [local_agent_cli.rs](../../../crates/keelshell-ai/tests/local_agent_cli.rs) 变化。
仍注册 1 项默认认证反例和 8 项选择执行的客户端测试。
本轮额外两项按客户端复用隔离目录的取消用例，以独立参数、独立进程和新回执运行。
不能将它们计入常规工作区的通过数，也不能把第 16 轮的真实网关结果归给此清单。

[脱敏回执](2026-12-27-mcp-and-cli-cancellation-evidence.json)的 SHA-256 为
`0157b294bf8d153d1e155a0f03eaacb55ac7a4b0cee4a974ad1101f3f468fe93`。
其中 `parent_ci` 对应第 17 轮，`installed_clients` 和 `local_macos_arm64` 对应本轮本机与 Linux 实装复验。

## 非空目录和终端片段

在[授权重开测试](../../../crates/keelshell-app/src/workspace/tests/mcp_worker_retirement.rs)中，
先后只改变工具、根目录和片段编号，逐一重放变更前保留的授权按钮。
即使两次捕获的文本相同，旧按钮也不得启动校验或改变授权版本。

提交目录 `/approved` 时，让自有 SFTP 服务暂缓路径解析。将终端选区从 `reviewed` 改为 `unshared`，
收起面板再打开，再切到另一条连接并返回。核对目录、勾选项、片段原文和第二次捕获的 UUID。
另一条连接没有该片段。放行后两次经 MCP 查询会话并读回同一片段，原授权目标无法继续读取。
另行保留第 17 轮对后台校验失败后原授权仍有效的中英文提示检查。

## 在途读取时监听停止

[独立伴随程序测试](../../../crates/keelshell-app/src/workspace/tests/mcp_companion_process.rs)
分别触发主动停用和隐藏面板时监听意外终止。后者关闭监听所在的独立运行时，
让真实伴随进程的标准输入保持打开，让自有服务继续等待 SFTP `REALPATH`。
故障发生后不手动驱动维护，依靠工作区自身的周期检查回收。

从派发读取开始的 4 秒内，必须观察到临时权限失效、排队请求归零、工作任务停止、
本地 IPC 与关窗条件恢复空闲、子进程退出。此时服务端仍有一个挂起请求。
这些条件满足后才放行对端，另查通道清空、传输失败退出码、无迟到回复和临时目录回收。
重新授权同一保存连接后，新伴随进程必须分别对两个旧目标返回 `STALE_SESSION`。
没有用客户端主动关闭输入作为停止条件，也没有请求业务写入。

## 收到响应头前取消

Codex 0.180.0 和 Claude Code 2.1.358 使用隔离的临时用户目录、合成登录信息和受控回环服务。
macOS 运行本机原生程序，Linux 使用本机虚拟机内的 arm64 容器，仅开放回环。
每端另核对 4 项完整问答、4 项首段后取消和 1 项认证拒绝。指定目录与默认隔离目录都覆盖在前 8 项中。
响应头前取消仅在默认隔离目录中执行。

| 环境 | 客户端 | 断连耗时（微秒） | 协议开始 | 推理响应字节 | 正文事件 | 重试 |
| --- | --- | ---: | --- | ---: | ---: | ---: |
| macOS arm64 | Codex | 2,586 | 有 | 0 | 0 | 0 |
| macOS arm64 | Claude Code | 2,489 | 有 | 0 | 0 | 0 |
| Linux arm64 | Codex | 5,819 | 有 | 0 | 0 | 0 |
| Linux arm64 | Claude Code | 6,348 | 有 | 0 | 0 | 0 |

服务收到唯一且认证正确的完整推理 POST 后，不回送状态行、响应头或正文。
计时从检查连接仍打开并准备触发取消开始，到观察到 EOF 或连接重置为止，上限 5 秒。
允许另有不带正文的健康检查。重复长度、非零健康检查长度和传输编码均不接受。
核对取消分类、无完成事件、无其他连接、进程结束和隔离目录回收。协议开始标志可有可无，
本批 4 次均观察到开始标志，不能用该标志代替正文。两次独立读回的汇总摘要均为
`ef6b9f5f8bc0ba911152d92a4b0d039e48fb2bd91fdbf36d51e68f3cdc5f2479`。

以上是 S2。没有复用个人登录、发送真实模型请求或证明服务端停止计算。
另见[第 16 轮真实网关](2026-12-27-mcp-retirement-and-agent-review.md#真实网关)和
[第 17 轮外部客户端中断](2026-12-27-mcp-listener-and-grant-review.md#九轮在途读取中断)。
外部客户端的 MCP 通知、标准输入结束和此处的 HTTP 连接断开分别判定。

## 本机工程门禁

macOS arm64 上使用 Rust 和 Cargo 1.100.1。详见[脱敏回执](2026-12-27-mcp-and-cli-cancellation-evidence.json)。
检查工作区和独立专项各自的程序摘要后，得到下列结果。

| 检查 | 观察 |
| --- | --- |
| 依赖、格式和全目标 Clippy | 两次核对 6 个成员、127 项声明和 39 个直接注册表包，最新稳定版与锁文件无需调整。格式与 Clippy 通过 |
| 常规工作区 | 107 个 Rust 分区，3,756 项通过、89 项忽略、0 失败。另有 3 项控制器检查通过 |
| 桌面测试程序 | 1,575 项逐名核对，1,572 项通过、3 项忽略。与第 17 轮清单相同，测试程序摘要不同 |
| 验收脚本和打包 | 577 项脚本中跳过 3 项，另有 57 项打包通过。CLI 脚本专项 21 项包含在脚本总数中 |
| 非空目录与片段 | 工作区用例通过。另对清单绑定的应用测试程序连续运行 3 次，均通过 |
| 伴随进程与设置 | 测试构建和开发包中的真实伴随程序各连续 3 次通过。设置的 3 项自有探测各复验 3 次 |
| OpenSSH | 互操作 18 项及转发 6 项通过，进程与临时目录已清理 |
| 工作区构建、开发包、更新助手 | 构建成功，包内 5 个文件摘要核对一致。开发包内的助手通过 12 项隔离检查，含父进程超时。未安装、签名或发布 |

Apple 链接器报告 `__eh_frame` 超过紧凑展开表能表示的 16 MiB。
未测量该提示对应的异常展开性能。新应用二进制摘要与上轮不同，本轮没有将旧的原生界面成绩计入。
独立复核补强了同文片段编号检查、健康请求长度检查和父子测试输出的逐名配对。

## 复验方法

使用新的临时数据和自有端点。共用构建输出前先按[共享目录说明](../SHARED_TARGET.md)核对测试清单。
本机门禁按以下入口运行，CLI 变量须指向原生程序。

```sh
python3 -B scripts/check.py
python3 -B -m unittest discover -s packaging -p 'test_*.py'
cargo build --workspace --locked
python3 -B scripts/check_ai_probe_fixtures.py
python3 -B scripts/check_mcp_companion.py
python3 -B scripts/openssh_interop.py --output "$NEW_SSH_RUN"
python3 -B scripts/openssh_interop.py --forwarding --output "$NEW_FORWARD_RUN"
python3 -B scripts/check_local_agent_cli.py --codex "$CODEX_BIN" --claude "$CLAUDE_BIN"
```

[通用控制器](../../../scripts/check_local_agent_cli.py)按普通、认证和提前取消三组核对。
[Windows 入口](../../../scripts/check_windows_local_agents.py)另核对安装分发和 PE 架构。
普通回答要求按增量重建，首段后取消要求已收到正文，提前取消要求推理响应为零字节。
这些条件不能互相替代。后续改造还需覆盖 Agent 停止时的面板清理、
未编辑问题时的旧取消按钮，以及跨窗保存后的配置失效。

## 提交后的原生门禁

提交 `af5ba844487c10817dd28844d1c5ee156d1d0f44` 的三组作业复核完成，共 6 项通过、1 项附加预检跳过。

| 原生运行器 | Rust 通过 | 忽略 | 附加检查 |
| --- | ---: | ---: | --- |
| [macOS 26](https://github.com/cyruss648/keelshell/actions/runs/52065145754/job/160986928720) | 3,756 | 89 | OpenSSH 互通和转发 |
| [Ubuntu 24.04](https://github.com/cyruss648/keelshell/actions/runs/52065145754/job/160986928792) | 3,746 | 90 | OpenSSH 互通和转发 |
| [Windows 2025 x64](https://github.com/cyruss648/keelshell/actions/runs/52065145754/job/160986928855) | 3,725 | 87 | 实装客户端和进程清理 |
| [Windows ARM64](https://github.com/cyruss648/keelshell/actions/runs/52065145754/job/160986928472) | 专项 | 专项 | 7 项 GPUI 与 2 项 IPC |

Windows 两架构各核对 138 项 AI 专项、8 项实装回环、1 项认证拒绝和 2 项响应头前取消。
[OpenSSH 监控](https://github.com/cyruss648/keelshell/actions/runs/52065145284/job/160986926760)
与[系统监控](https://github.com/cyruss648/keelshell/actions/runs/52065145828/job/160986928241)分别通过。
核验汇总摘要 `ec49fa0d2c55e359c214de92baa9ad5ad61c7e7eac25f722e48d751e81077432`。
上述实装数据只涵盖当时检查的请求字段。嵌套工具声明与审核正文的逐字绑定见
[第 19 轮](2026-12-27-ai-window-and-request-retirement.md#实装客户端的嵌套工具声明)。
