# 在受控回环中验证已安装的客户端

这组测试回答两个问题。KeelShell 能否在既有登录之外单独运行 Codex CLI 和 Claude Code？
客户端拿到正常答复、在两个时点被取消或收到认证拒绝时，能否保持审核范围并完成本地清理？
在测试机上运行，使用可信的原生程序。服务端和认证信息均由夹具临时生成，不需要提供个人登录、网关地址或密钥。

## 复验步骤

在仓库根目录运行。准备已缓存的锁定 Cargo 依赖和 Python 3.11 或更新版本。
如果切换过共用构建目录的源码，先执行[共享构建目录核验](SHARED_TARGET.md)。
务必使用本机架构的二进制程序。Unix 检查器只验证程序文件格式，运行前还须分别核对客户端和测试程序的架构。
启动脚本、包管理器的脚本入口或模拟程序无法提供原生验收证据。

1. 先跑默认测试和报告解析。两个客户端的实装用例在默认 Rust 测试中都标记为忽略。

```sh
cargo test --locked --offline -p keelshell-ai --test local_agent_cli
python3 -B -m unittest discover -s scripts -p 'test_check_local_agent_cli.py'
python3 -B -m unittest discover -s scripts -p 'test_check_windows_local_agents.py'
```

2. 让 `CODEX_NATIVE`、`CLAUDE_NATIVE` 分别指向两款已有原生程序的绝对路径。
   `REPORT` 指向私有工作目录中尚不存在的 JSON 文件。报告已存在时检查器会拒绝覆盖。

```sh
python3 -B scripts/check_local_agent_cli.py \
  --codex "$CODEX_NATIVE" --claude "$CLAUDE_NATIVE" --json-report "$REPORT"
```

3. Windows x64 与 ARM64 也可以在原生 Python 环境中选择下面的分发包检查。
   这个入口需要联网获取两款固定版本的包、可用的 OpenSSL 和已缓存的 Cargo 依赖。
   它验证包签名、完整性和 PE 架构，将两个主程序提取到临时目录，执行相同的回环检查。
   在 PowerShell 中为本次运行设置独立的新报告路径 `$env:REPORT`。

```powershell
python -B scripts/check_windows_local_agents.py --json-report "$env:REPORT"
```

仅在命令退出码为零、报告状态为 `passed` 且源码和程序摘要与候选环境一致时认定通过。
出现超时、子进程异常或目录占用时，保留失败结果，先核对本次创建的进程与目录归属。
如需复跑，使用新的报告文件。不要直接运行整包 `--ignored`，那样缺少逐项建立的隔离环境与服务端证据。

## 每个平台应核对哪些结果

| 分组 | 数量 | 通过条件 |
| --- | ---: | --- |
| 默认测试 | 4 | 认证解析反例 1 项、审核输入 3 项。这 4 项不启动实装客户端 |
| `installed` | 8 | 两款客户端各在隔离目录和指定目录完成一次问答、一次首段后取消。核对认证、审核输入、增量、断连及清理 |
| `early_cancellation` | 2 | 两款客户端各在隔离目录发出完整推理请求。服务端未写响应字节时取消，无正文或协议完成，5 秒内断连 |
| `authentication_denials` | 2 | 两款客户端各在独立目录只发一次带显式认证的推理请求。审核输入匹配后，服务端写出 401，客户端结果为 `InferenceFailed` |

默认测试清单共 14 项，其中 10 项需显式启用。提前取消复用两个取消测试名，使用单独的入口和全新的回环服务。
每个平台都要拿到 12 份摘要互异的实装回执。两条 401 回执按 Codex、Claude Code 顺序排列。
只允许 Claude Code 在推理前另做至多一次健康检查。认证拒绝不允许出现取消、正文、协议完成或额外连接。
还要确认合成登录未变化，推理结果与关闭结果均有记录，临时目录已清理。协议开始事件可以早于拒绝，
单独看到开始事件不足以证明产生过正文。

## 伴随程序的 Unix 进程边界

```sh
cargo test --locked --offline -p keelshell-mcp --test ipc_transport -- unix_signals:: --test-threads=1
```

三个用例分别让本次启动的独立伴随程序在会话查询阻塞期间收到 SIGINT、SIGTERM 和 SIGKILL。
发送 SIGINT 和 SIGTERM 需要系统提供 `/bin/kill`。测试保持标准输入打开，
检查原连接的在途查询释放、已有同伴连接仍可使用、新连接按原授权查询，以及监听器正常关闭。
只作用于测试自有进程。Windows 上不包含此组测试。

## 结论边界

以上检查覆盖受控回环。它们不能确认商业服务返回的认证分类、真实账户状态、系统级网络封锁、
特定外部客户端主动关闭输入、真实用户审批或发行安装结果。测试源码见
[实装入口](../../crates/keelshell-ai/tests/local_agent_cli.rs)、
[认证拒绝断言](../../crates/keelshell-ai/tests/local_agent_cli/denial.rs)和
[IPC 进程检查](../../crates/keelshell-mcp/tests/ipc_transport.rs)。
实测范围见[认证拒绝与 Unix 伴随进程](records/2026-12-27-cli-auth-and-ipc-signals.md)。
