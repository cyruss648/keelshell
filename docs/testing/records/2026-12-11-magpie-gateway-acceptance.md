# 2026-12-11 本机 magpie 网关与地址策略验收

## 输入与边界

用户指定本机推理网关 `http://10.253.3.86:3425/v1`、本机密钥和模型
`workbuddy/hy4flash-free`。密钥只保存在仓库外 `600` 权限文件，通过进程环境传入
opt-in 测试；本记录和仓库源码不包含密钥原文。本机确认 `10.253.3.86` 是本机网卡地址，
网关监听 `3425`，模型目录返回 25 个模型。

本批取消了此前仅接受 HTTPS 或本机回环 HTTP 的地址限制。现在 API 与本地 CLI 的推理地址
都接受显式配置的绝对 HTTP 或 HTTPS URL；仍拒绝 URL 凭据、query、fragment、控制字符、
非法 scheme、端口 0 和空主机。请求仍禁用重定向、自动重试与环境代理，发送前审核逐字显示
配置地址。用户无需把网关放在回环地址上。

本地 CLI 子进程继续清空环境，但增加了一个显式的测试/部署开关
`KEELSHELL_LOCAL_AGENT_PATH`。在 Unix 上，设置该变量后，其值会置于固定系统 PATH 之前；
未设置时行为不变。这让 Homebrew 安装的 CLI 在隔离环境中仍能找到自身配套的辅助可执行文件。
该值只影响子进程的可执行文件查找，不转交用户环境变量或登录凭据。

## 真实网关协议验收

新增 opt-in 测试 `crates/keelshell-ai/tests/real_provider_http.rs`，默认忽略。
以下命令用用户给出的直连地址运行；三条 API 协议各通过一次连接测试与一次固定回答问答，
均确认模型目录包含所选模型、审核预览不含密钥且包含所选上下文：

```sh
KEELSHELL_TEST_PROVIDER_ENDPOINT=http://10.253.3.86:3425/v1 \
KEELSHELL_TEST_PROVIDER_MODEL=workbuddy/hy4flash-free \
KEELSHELL_TEST_PROVIDER_KEY=<仓库外密钥文件> \
cargo test -p keelshell-ai --test real_provider_http --locked \
  real_gateway_chat_completions -- --ignored --exact --nocapture
```

结果：ChatCompletions 25 个模型 / 回答标记正确；Responses 25 个模型 / 回答标记正确；
Anthropic Messages 25 个模型 / 回答标记正确。连接测试的固定提示为
`Reply with the single word OK. This is a connection test.`，不发送终端上下文。

## 本地 CLI 真实网关验收

Claude Code 测试使用 `/opt/homebrew/bin/claude` 与同一网关。当前 2.1.341 的 bare 模式
相对旧校验增加了 `ui_invalidate` 帧、三个内置插件和顶层 `result` 字段；现在协议层精确接纳
这些已观察字段，同时继续要求空工具、空 MCP、空 slash commands、空 skills、默认权限、
API key 身份、关闭分析/反馈和单轮成功回执。任意未知插件、安装来源、工具、子 assistant、
重复或不完整流仍被拒绝。

Claude Code 会把 `ANTHROPIC_BASE_URL` 当作网关根地址并自行追加 `/v1/messages`。
因此 opt-in 测试对 Claude 从用户给出的 `/v1` 地址去掉 `/v1` 后缀，对 Codex 保留完整
`/v1`。这不是产品中的地址自动改写；产品配置仍逐字展示用户填写的地址。

实际结果：

```text
ClaudeCode kind=ClaudeCode frames=4 answer_bytes=24 scratch_removed=true
```

测试使用直连 `10.253.3.86` 地址通过，回答包含固定标记，临时目录为空。

Codex 路径在同一网关上做过三组区分验证。用户给出的 `workbuddy/hy4flash-free` 路径：
API 协议测试通过；Codex 直接请求该模型会返回固守原始问题的拒绝回答，这是模型路由行为。
目录中的 `gpt-6.2-sol` 在隔离 CLI 请求中返回组织级 Codex BYOK 限制。
`codex/gpt-6.2-sol` 已作为 opt-in 原生 Codex 用例的完整模型参数通过同一 Responses 网关
闭环，回答包含固定标记，临时目录为空：

```text
kind=Codex model=codex/gpt-6.2-sol frames=6 answer_bytes=23 scratch_removed=true
test real_gateway_native_codex ... ok
```

该模型字段只是本网关的路由选择；产品不会自动改写用户填写的地址或模型。此前使用自有
loopback SSE 的 Codex 集成测试仍验证 KeelShell 的进程隔离、协议和清理；本批没有把
云端账号登录或 ChatGPT 订阅身份接入 KeelShell。

## 工程门禁

`python3 -B scripts/check.py` 第二次完整执行 `exit=0`。Python 为 `546 passed /
3 skipped`；Rust workspace 测试全部通过，其中 `keelshell-app` `1433 passed /
0 failed / 2 ignored`，`keelshell-core` lib `262 passed`，`ai_profile_storage`
`14 passed`，`keelshell-session` 各集成目标及 doctest 均为 `ok`。格式化、workspace
全部目标严格 Clippy、依赖策略和三个独立 controller 阶段全部通过。真实网关测试是
opt-in，不属于默认离线门禁。

## 当前源码的 macOS 原生界面验收

从当前未提交源码 `cargo build -p keelshell-app -p keelshell-mcp --locked` 后重新暂存
`work/macos-acceptance-explicit-endpoints/pkg/KeelShell.app`。包内 `keelshell-app`
SHA-256 为 `243e5e094b792accc16dd65d7cd44d65aef9e14c26d9b2ce2b1ce09e1295d335`，
`keelshell-mcp` 与上批相同，为
`23bb21e592417670ce590f4036889ccf792c052b01e4cdb7946a85784852a9e5`。
应用以独立 `HOME` 和 `KEELSHELL_DATA_DIR` 启动，进程 PID 123，真实 AX 树确认前台窗口、
工作区工具栏、AI 助手入口、配置按钮以及新配置表单可访问。

在配置表单中用 AX 输入用户给出的绝对 `http://10.253.3.86:3425/v1` 地址、
`workbuddy/hy4flash-free` 模型和仅存于内存的密钥。点击“应用”后，`state.json` 保存了
配置名、绝对 HTTP 地址、模型和 bearer 认证类型，`credential` 为 `null`；83 个界面/
状态证据文件中均未出现密钥原文。随后重新打开配置、再次输入临时密钥并点击
“测试连接”；AX 树显示“取消请求”进入忙碌状态，说明按钮确实触发了请求。

当前 GPUI/AccessKit 只把表单输入和按钮发布到系统 AX 树，普通文本状态行未生成
`AXStaticText` 节点，因此系统 AX 无法直接读取“连接测试成功”文字。本记录只把原生
界面验收限定为可见控件、输入、保存和请求触发；协议层与真实网关问答由上述 opt-in
测试签收，不把 AX 缺少状态节点写成完整文字回执已验收。

## 开放边界

本批覆盖本机 macOS 的 API 协议、本地 CLI 后端路径和当前源码开发包的 AI 配置界面操作。
Windows/Linux 实体桌面、签名、安装、发行以及供应商账号的完整功能验收仍未完成。
当前开发包的系统 AX 不暴露 AI 配置状态行文字；这不是对终端上下文、VoiceOver、
输入法或完整桌面矩阵的验收。网关密钥不得提交、打印或写入应用日志。
