# MCP 完整文件审核固定目标栏 — 2026-11-17

本批把长文件审核中的目标确认信息固定到标题下方，避免正文滚到末尾后
失去当前连接和路径上下文。生产行为仍由现有提案、租约、路线和 generation
检查决定；UI 不发起新请求，也不能批准动作。

## 设计

固定栏分成三行：

- 标题；
- 当前提案连接名称与本地化状态；
- 规范远端路径。

连接名称只显示一行，使用完整的安全化 AX 名称和 Kit tooltip 查看超长内容。
路径只占已注册 pane header 高度，完整安全化文本留在 AX，过长时在行内横向滚动。
正文继续保留路线、连接／会话／路线／动作标识、digest、前后 SHA、
并发写入说明以及完整 diff；底部保留暂不处理、拒绝和确认动作。

布局沿用 Frost、Graphite、Lavender registry、Palette、chrome、typography
和 Kit 控件。业务视图不按主题 ID 分支，未增加字面颜色、字体或动画。
路径正文新增明确的可定位文本子节点，使 headless 和辅助技术能区分固定行
与外层横向滚动容器。

## 实现与回归

变更文件：

- `crates/keelshell-app/src/workspace/mcp/view.rs`
- `crates/keelshell-app/src/workspace/tests/mcp_first_proposal.rs`

测试矩阵覆盖三主题、Light/Dark、中文/英文、900×580 和 1440×900，
像素滚轮、行滚轮、正文滚动条及长 diff 首尾。新增场景使用真实隔离 SFTP
目标，规范路径超过 1 KiB，连接显示名称保持 MCP 支持的 256 字节上限，
包含控制／方向字符的安全化尾部。测试实际执行路径横向滚轮到末尾并返回，
检查文件名末尾可见、文本尺寸和纵向位置不变；随后检查完整 diff 末尾、
反向回到开头、固定目标栏和三个底部动作仍在模态内。

专项第一次编译保留两处测试代码错误；修正后第一次运行因超长显示名称触发
MCP 256 字节协议输出上限而失败，随后将夹具改为受支持的 256 字节以内名称，
保留超过 1 KiB 的规范路径。最终专项真实结果：

```text
workspace::tests::mcp::first_proposal
5 passed / 0 failed / 0 ignored
```

外层命令 `cargo test -p keelshell-app --locked workspace::tests::mcp::first_proposal
-- --test-threads=1` 自然 `exit0/reaped`，116.820497 秒；
最终测试二进制 inventory 为 1411 项，五个专项名称逐项存在，二进制摘要
`b3b20e5e4d0374a856ba5cfe9aefbb73507cc1a232028890753f4165f8f54b83`，
前后未改变。独立非作者使用这个已验证二进制副本复跑和相关文件生命周期回归，
结果为 20 项通过、0 失败、0 忽略，具体见
`2026-11-17-mcp-pinned-file-target-evidence/historical-review.json`。

## 工程门禁与复跑

首轮完整门禁 receipt 保存在
`2026-11-17-mcp-pinned-file-target-evidence/full-gate-r4-failure.json`。
命令 `python3 -B scripts/check.py` 自然 `exit1/reaped`，工作区测试阶段为
1405 通过、4 失败、2 忽略。四个失败均来自既有 scheduled 测试，分别是
两项真实时间／输出出现次数断言和两项同步审批后的输出断言；
固定目标栏专项的五项测试已经在同一门禁中通过。该失败输出和命令日志保留，
不能被后续成功复跑覆盖。

固定目标栏相关的隔离 small-stack controller 使用
`cargo test -p keelshell-ai --test local_agent_process --locked -- --controller-small-stack`，
receipt 为 `2026-11-17-mcp-pinned-file-target-evidence/small-stack-r1.json`，
`exit0/reaped`，耗时 11.704588 秒。

本次收尾执行了 `python3 -B scripts/check.py`，命令、完整输出、退出码、
reaped 状态、Rust/Python/格式化/Clippy/依赖政策和三个 controller 的准确结果写入
新的 owner 目录。

最终统一门禁已完成，receipt 为
`2026-11-17-mcp-pinned-file-target-evidence/full-gate-r1-final.json`，
完整输出为同目录 `full-gate-r1-final.log`：

```text
command: python3 -B scripts/check.py
exit: 0
reaped: true
duration_seconds: 918.482926
Python: 526 run / 3 skipped
Rust workspace: 1409 passed / 0 failed / 2 ignored
dependency version policy: passed
rustfmt: passed
strict Clippy: passed
readiness controller: passed
observer controller: passed
small-stack controller: passed
```

此前四个 scheduled 失败在本次统一门禁中全部通过。单独复跑的
`cargo test -p keelshell-ai --test local_agent_process --locked -- --controller-small-stack`
仍为 `exit0/reaped`，耗时 11.704588 秒。第一次完整门禁的失败输出、
本次完整门禁输出和两个 controller receipt 均保留，测试记录不把一次性失败改写成从未发生。

本次收尾尝试启动新的独立只读 reviewer。可用模型通道分别返回容量不足、
WorkBuddy 配额耗尽、Cursor 配额耗尽或组织级 Codex API 限制，未形成新的 reviewer
receipt。已有 `2026-11-17-mcp-pinned-file-target-evidence/historical-review.json` 是冻结 r4
字节上的历史独立复核，结论为 P0/P1/P2/P3 全 0、20 项 headless 测试通过；
它不代替当前收尾的新 reviewer，也不扩大为原生或完整产品验收。当前提交前只保留
作者本地源码审查和完整门禁结果，独立 reviewer 缺口保持显式开放。

已通过的独立相关回归包括作者本地同一二进制的 5 项专项；
完整工程门禁、正常包原生操作、原生输入和发布仍分别验收。
本记录不把旧 r1 原生截图扩展为新固定目标栏的原生证明。

## 交付边界

此前完整门禁开始于冻结输入 aggregate
`987479836eb2f2a252e681769356d0beaaeb37342c7416013abc1bc3b772c36f`，
正常 arm64 包已生成并通过结构检查，未安装。
旧滚轮对照、当前 Quality pending、CI 原件、非作者源审和新功能原生观察
分开保存；任何一个都不能代替另一个。

待补：新包的实际原生固定栏观察、其他平台 GUI、辅助技术、物理鼠标／触控板、
供应商客户端、完整发行和最终完整产品验收。
