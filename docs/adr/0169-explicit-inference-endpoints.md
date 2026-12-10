# ADR 0169：显式推理地址与当前 CLI 启动帧兼容

日期：2026-12-11。

## 背景

产品此前只接受 HTTPS 或本机回环 HTTP 推理地址。用户配置本机网关
`http://10.253.3.86:3425/v1` 进行真实 AI 验收时，该策略阻止了显式选择私有网络地址。
同时，真实 Claude Code 2.1.341 在隔离 Ask 中发出此前校验器未覆盖的 `ui_invalidate`
系统帧、额外内置插件元数据和顶层 `result` 字段。

## 决策

- API 配置与本地 CLI 推理地址都接受显式选择的绝对 HTTP 或 HTTPS URL。
  仍然拒绝 URL 凭据、query、fragment、控制字符、非法 scheme、端口 0 和空主机。
  审核预览逐字显示配置地址。请求继续禁用重定向、自动重试与环境代理；
  用户配置的显式代理仍按既有审核规则处理。
- Unix 上本地 CLI 子进程继续从空环境建立，但允许 `KEELSHELL_LOCAL_AGENT_PATH`
  把一段可信 PATH 置于固定系统 PATH 之前，使包管理器安装的 CLI 能找到配套
  可执行文件。未设置时保持原有 PATH；变量名仅为部署开关，不承载凭据或日志。
- Claude 协议校验接纳当前 bare 模式已观察到的 `ui_invalidate` 帧、五个固定内置
  `cc-plugin-*` 条目和带 `type: "result"` 的单轮成功回执。未知插件、安装来源、
  工具事件、子 assistant、api retry、重复帧和不完整流仍 fail closed。
- Claude Code 把 `ANTHROPIC_BASE_URL` 当作网关根地址并自行追加 `/v1/messages`。
  产品不自动改写用户填写的地址；opt-in 测试按 CLI 的实际约定传入根地址。

## 影响

真实网关 API 三种协议和 Claude Code 本机问答已通过直连地址验收，精确结果见
[magpie 网关验收记录](../testing/records/2026-12-11-magpie-gateway-acceptance.md)。
地址放宽扩大了用户可选择的网络范围，但不改变审核后发送、隔离 CLI 和凭据临时性边界。
Codex 在该网关上的模型路由限制、Windows/Linux 实体桌面、签名、安装和发行仍未验收。
