# ADR 0168：Codex 启动警告帧的受限兼容

日期：2026-12-10。

## 背景

本机安装的 Codex CLI 为 `0.175.0`，而 KeelShell 最初的本地 Ask 精确准入
`0.160.0` / `0.160.1`。后续决策取消按版本号准入，只保留严格三段格式校验。
既有严格 JSONL 解析器还假设首帧只能是
`thread.started`，随后才是 `turn.started`。真实 Codex 在工具全部关闭时仍可能
在两者之间发送一条 `item.completed` 错误帧，内容为此前已核对的受限启动警告，
导致 0.160.x 和 0.175.0 的真实子进程被拒绝，尽管模型请求尚未发出。

## 决策

- 所有可接入 CLI 不按具体版本号限制；只接受严格 `major.minor.patch` 数字输出，
  并在每次调用时检查有效能力、隔离策略和受支持的协议。
- 所有 Codex Ask 路径显式传入 `--disable code_mode_host`，并在能力探测中要求
  `code_mode_host` 有效为 false；目录模式的 `skip_host_skill_discovery` 断言不变。
- 严格解析器只在 `thread.started` 之后、`turn.started` 之前接纳至多一条
  `item_0` / `error` 帧，且消息必须严格匹配已观察到的四类启动警告：host 已禁用、
  host 可执行文件缺失、模型元数据回退、忽略若干配置项。路径、模型名和数量都
  受非空与格式约束，重复键、未知字段、其它 ID、其它文字、迟到帧、工具事件和
  普通错误继续拒绝。警告不进入回答，也不推进 started/completed 状态。
- 不复用 Codex 的 ChatGPT 登录态，不新增第三方 MCP 客户端或凭据回退。

## 影响

本机 opt-in 原生 CLI 测试使用真实 `/opt/homebrew/bin/codex 0.175.0` 和自有
loopback SSE，验证了单次问答、无工具调用和隔离清理。它不证明云端账号或模型
可用，也不证明 Windows/Linux 原生验收。精确命令和回执见
[测试记录](../testing/records/2026-12-10-macos-codex-0175.md)。
