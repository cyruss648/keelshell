# MCP 固定目标栏工程门禁封存

本目录封存 2026-11-17 MCP 固定目标栏增量的两次完整工程门禁结果。

## 首轮失败

`full-gate-r4-failure.json` 和 `full-gate-r4-failure.log` 来自提交前冻结的
`b44391b0bb47e7c1c2a11f09928263de167df44f` 工作区输入。命令自然
`exit1/reaped`，workspace 阶段为 1405 通过、4 失败、2 忽略。四个失败是既有
scheduled 测试的真实时间／输出竞态，固定目标栏专项的五个测试均通过。原始结果完整保留。

## 最终成功

`full-gate-r1-final.json` 和 `full-gate-r1-final.log` 来自本次收尾工作区，命令为
`python3 -B scripts/check.py`，自然 `exit0/reaped`，耗时 918.482926 秒。

- Python：526 run，3 skipped
- Rust workspace：1409 passed，0 failed，2 ignored
- 依赖版本政策：passed
- `cargo fmt --all --check`：passed
- 严格 Clippy：passed
- readiness controller：passed
- observer controller：passed
- small-stack controller：passed

这两次门禁在不同 owner 目录中运行，失败原件没有被成功结果覆盖。该封存只证明
工程门禁，不证明新鲜原生固定目标栏、Windows/Linux GUI、物理输入、辅助技术、
供应商客户端、完整发行或整个 KeelShell 产品完成。

## 相关专项与历史复核

- `focused-r4.json` 是固定目标栏专项 5/0/0 的命令 receipt，`focused-r4-inventory.json` 保存测试清单来源。
- `historical-review.json`、`historical-review.md` 和 `historical-review-integrity.json` 是 2026-11-17 冻结 r4 字节上的历史独立复核，P0/P1/P2/P3 全 0，20 项 headless 测试通过。它们不代替当前收尾的新 reviewer。
- `small-stack-r1.json` 保存独立 small-stack controller 的 `exit0/reaped` receipt。
- `native-cleanup-r7.json` 保存 `mcp-pinned-target-native-20261117` owner 的精确原生资源清理 receipt。

原始 work 目录在正式证据复制并核对后清理。正式证据不包含私钥目录或应用安装结果。
JSON receipt 和历史报告中保留了执行时的原始绝对路径，作为来源绑定和历史事实；
这些路径对应的临时目录已经按 owner 清理，正式入口以本目录内的复制件为准。
