# 2026-12-27 第 23 轮 MCP 写入结果和片段预览

从 [`5ced9967`](https://github.com/cyruss648/keelshell/commit/5ced9967b310ecfc3211d92a30f70bbb47597e8d) 接续。
本轮关闭 P1-04aa 和 P1-04ab 的受控回归。外部客户端主动结束和人工审批仍待确认。
见[改造方案](../../REMEDIATION_PLAN.md#1110-p1-04-审核和授权反馈)、[设计决定](../../adr/0185-reviewed-sftp-negotiation-and-fragments.md)和[分层回执](2026-12-27-mcp-write-outcomes-and-fragment-preview-evidence.json)。

## 判定写入前的拒绝

旧版在写入通道没有 `posix-rename@openssh.com` 第 1 版时也会留下结果未知的记录。
用户需要手工核对，窗口关闭受到限制。为隔离原因，先在旧逻辑上运行两个对照。缺少扩展的用例
未能进入失败状态，已经暂存后遭拒绝的用例通过。另一轮诊断确认前者没有新增修改请求、
没有暂存，仍落入 `outcome_unknown`。两次预期失败的测试进程均返回 101。诊断断言已撤回。

| 情况 | 验收结果 |
| --- | --- |
| 首次只读核对时内容已经改变 | 拒绝覆盖，未显示能力不足提示 |
| 实际写入通道未声明所需版本 | 在首个可修改文件的打开请求前返回 `ReviewedWriteError::PosixRenameUnavailable`。桌面与客户端均见 `failed`，双语界面只对本次记录解释原因。修改计数未增长，没有暂存文件、重试或未知结果确认按钮 |
| 声明扩展版本为 2 | 详细接口同样返回专用拒绝原因。另在缺少扩展的场景验证旧会话接口仍返回 `SessionError::Unsupported` |
| 已暂存后发布请求遭到拒绝 | 64 KiB 替换内容分两次写入，修改请求总数增加 5。独立列目录仅见原四项，原文件逐字节未变。仍保留 `outcome_unknown` 和人工核对入口。总计数没有用来推断每个请求的类型 |
| 编辑器先备份、目标通道随后拒绝 | 已发布的备份仍为原内容，权限为 0600。目标保持原状。桌面中“未写入”的说明只针对本次 MCP 替换 |

仅协商阶段产生新的专用错误。未知结果、超时、撤权及清理不确定性仍有各自的保护，不能按错误文字
推断“没有写入”。既有传输队列和取消优先级单独测试。保留原本的原子发布约束和一次性授权。
没有用成功列目录或客户端退出证明生产远端最终状态。

## 授权前解释片段预览

草案预览与原文不同时才显示说明。测试终端选中 12 个单元格、13 个 UTF-8 字节的字面文本
`écho\u{0009}`。预览为 `écho\u{005c}u{0009}`，按被授权的编号读回原来的 13 字节。
另将真实制表符放入测试草案以检查预览，不将其算作终端选区的读回。重新捕获普通文本
`second` 后重授失败，原授权仍可读，新编号被拒。没有新增工具、扩大可见范围或发送其他上下文。

转义说明覆盖中文 560 × 580、英文 900 × 580 的 GPUI 测试窗口。完整的语言和宽度交叉组合、
切换客户端后的提示以及同一真实伴随进程的重授前后读回留给下一轮。上轮 11 份已有观测的
标签与几何关系经独立复查，4 轮完成记录包含 20 帧保留原权限的说明。6 张退出卡片均为
零会话、零草稿，其中包含 2 次未完成操作的收尾。此次没有新增原生桌面操作。

## 源码和工程检查

| 对象 | 数量 | SHA-256 |
| --- | --- | --- |
| 测试输入 | 768 | `25dac9825f5ddd8b61426075d7fa6a4d5d443085d8181535816c7619b211fa9f` |
| 冷构建使用的源快照 | 710 | `cc07179f0f28d44217ac6f47b16b7f2247bf9cb5997ab6e7def860b519e7b5ec` |
| 桌面与会话各五份变更 | 10 | `e99e15c9b75320e2c74f6a045fd254757cc84da8dcdb5469a40cb0c7f82cdacc` |
| AI 输入 | 50 | `0b4e5c931d0ea210380486f686004e4d16c9099795cebb87af3f0306f2c2fe2f` |

旧逻辑对照后重新编译应用和会话，逐项核对应用 1,625 项、会话库 429 项、SSH 回环 175 项的注册清单。
以下四组专项分别通过 2、7、16、78 项，合计 103 次通过，去重 101 项。最后一组另有一项显式忽略，
真实伴随进程单独运行。专项数量不累加到工作区总数。

```sh
cargo test --offline --locked -p keelshell-app --bin keelshell-app -- workspace::tests::mcp::file_changes::mcp_file_changes_after_review_and_missing_atomic_extension_do_not_overwrite workspace::tests::mcp::file_changes::mcp_file_rename_rejected_after_staging_keeps_unknown_review --exact --test-threads=1
cargo test --offline --locked -p keelshell-session --lib -- sftp::queue::tests::missing_posix_rename_keeps_queue_failure_and_uncertain_precedence sftp::control::cancellation_type_tests:: --test-threads=2
cargo test --offline --locked -p keelshell-session --test ssh_loopback -- reviewed_file:: editor_reviewed:: sftp_atomic_capability_and_failed_write_preserve_original --test-threads=3
cargo test --offline --locked -p keelshell-app --bin keelshell-app -- mcp command_text:: --test-threads=4
```

`python3 -B scripts/check.py` 通过。107 个 Rust 测试分区共 **3,825 项通过、0 项失败、91 项忽略**。
桌面 1,622 通过、3 忽略，工作区此次新增的 3 项均通过。Python 登记 582 项，跳过 3 项。
默认栈和小栈分别观察 664 和 660 个事件，规范化后各 660 个，配置的 12 个后代进程均释放。
OpenSSH 互通 18 项与转发 6 项另验通过。两次核对官方索引，6 个成员共 127 项直接声明、
39 个注册表包，未发现需升级的稳定版本，锁文件不变。

工作区测试程序配套伴随、设置探测和开发包内伴随程序各通过 3 次。普通伴随检查使用
`python3 -B scripts/check_mcp_companion.py`，探测使用 `python3 -B scripts/check_ai_probe_fixtures.py`。
独立核对启动脚本、退出状态、9 个输出文件的身份与时间顺序、开发包内 5 个文件和最终调试程序摘要。
首次本机回读只预期 3 行结果，实际另有前后共 4 行输入核对信息。改为逐字核对 7 行，
增加缺行和变异反例，合计拒绝 266 个合成反例。首次总表脚本请求了当前 Python 不提供的纳秒创建时间，
随后按创建时间和纳秒修改时间分别验证先后关系。保留失败日志。macOS 链接器仍有
`__eh_frame` 超过 16 MiB 的提示。开发包未经发行签名，未覆盖安装。

## 实装客户端与外部连接

macOS arm64 与 Linux arm64 均使用 Codex 0.180.0 和 Claude Code 2.1.358。实装验证入口见[公开步骤](../INSTALLED_CLI.md)。
每端 4 次正常回答、4 次首段后取消、2 次响应头前取消、2 次实际返回 HTTP 401。
两端合计 24 项，12 次取消均观察到断连。回执按每端的 `passed_answers`、`passed_first_text_cancellations`、
`passed_before_headers` 和 `passed_denials` 汇总。普通实装 16 项、响应头前取消 4 项、
实际写出 401 的拒绝 4 项。另有 2 项认证夹具检查（`authentication_rejections`）和 6 项
输入审核检查（`reviewed_input_tests`），均未计入这 24 项。

首次 macOS 调度遇到 Linux 批次的独占锁，
在启动前被拒，后续使用新的批次串行执行。两次跨端核对结果一致。使用受控服务和隔离目录，
没有登录真实账号。第 20 轮的真实供应商记录单列，本轮没有向真实模型网关发请求。

### Linux 外部 Claude Code

另做一次无外网的直接观察。保持受测的 25 份伴随程序相关源输入，28 份输入冷构建测试宿主，
启动已安装的 CLI 及正式伴随程序。测试宿主未授予任何会话权限。两次受控 Messages 请求均核对
同一审核问题和八项工具，空参数的会话枚举被拒绝并返回 `DISABLED`。客户端正常收到终答并退出。

第一次观察在确认交接前停止，未取得足以判定原因的证据。中间版本完成构建，静态复核发现审批范围和
重复登记核验不完整，未启动客户端。修正后先核验临时目录归属、首次登记、重复与失败标记，
将允许的标准流类型明确列入计划。离线覆盖 160 种顺序与变体，拒绝 1,328 个反例。
正式观察核对了直接父进程、同一进程替换前后的镜像和两个不同的匿名 Unix 流套接字描述符。
只观察元数据，没有中转伴随标准流。观察到一次启动登记及一次交接，无法由此排除客户端内部重试。

| 位置 | 观察 |
| --- | --- |
| 客户端 | 退出码 0。观察到伴随进程结束和输入截断后，分别核对客户端仍存活 |
| 伴随程序 | 通过进程描述符观察到终止。退出码、是否收到信号及主动关闭意图均未知 |
| 宿主 | 接受、认证、释放各 1 次。输入截断 1 次，认证结束帧、匹配取消、读取错误及释放前主动关停均为 0 |
| 收尾 | 确认释放后关闭宿主。构建与观察容器均已移除，无强制回收。独立复验与观察均返回 3，结论为 `UNPROVEN` |

上述观察顺序不能确定伴随进程结束与输入截断的实际先后。该观察没有复用用户的工作区或认证数据。
与[上轮外部 Codex](2026-12-27-mcp-review-and-grants.md)分开计。客户端主动结束、macOS 受限目录的正常运行、
真实用户审批和业务结果、其余原生桌面及签名安装仍开放。

[分层回执](2026-12-27-mcp-write-outcomes-and-fragment-preview-evidence.json)的 SHA-256 为
`eca459ff056c8a8dbca64b4945e9ca264960e53feb69d2dc0b84227b1bac5b71`。其中 `parent_ci` 只对应上轮提交，当前提交另作验收。
