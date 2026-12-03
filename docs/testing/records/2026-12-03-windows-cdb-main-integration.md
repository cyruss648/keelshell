# Windows CDB 诊断候选整合记录 — 2026-12-03

## 范围

本记录绑定当前 KeelShell `main` 的 Windows CDB 诊断候选整合：

- `e62aea90` `fix(ci): use attached CDB network symbol option`
- `f0e43e24` `test(windows): expose bounded debugger parser diagnostics`

候选改动只涉及 `scripts/windows_native_crash.py`、`scripts/test_windows_native_crash.py`
和两份测试记录。没有修改 Rust 生产源码、Cargo manifest、Cargo.lock 或精确 Rust 工具链
配置。

## 工具链与依赖

```text
rustc 1.100.1 (20ddd0171 2026-11-25)
cargo 1.100.1 (3acc79c0c 2026-11-05)
```

根 `Cargo.toml` 集中声明最低 Rust 版本 `1.100`。仓库没有
`rust-toolchain.toml` 或其它精确工具链 pin，因此本次 Cargo 命令使用开发环境提供的
Rust/Cargo 1.100.1。直接 registry 依赖继续使用 `x.y` 声明，Cargo.lock 保留解析出的
patch 版本。

## 专项验证

在本工作树的 `f0e43e24` 上执行：

```text
python3 -B scripts/test_windows_native_crash.py
```

实际结果为 `85 tests`，其中 `83 passed`、`0 failed`、`2 skipped`。受控 POSIX 子进程
和并发投影检查通过，子进程完成回收，失败诊断内容保持在有界私有原始回执中，固定词汇
投影不包含原始路径、参数、nonce、PID、地址、异常参数或其它任意输入。

脚本通过 `-netsyms:no` 的单参数构造、含空格和 Unicode 路径、选项样参数边界、目标参数
尾部、固定阶段顺序、nonce 和重复/缺失标记拒绝、固定计数上限、诊断错误饱和、快照分离
以及原始失败优先级。

## 当前源码整仓门禁

```text
python3 -B scripts/check.py
```

实际返回 `0`，包含以下结果：

- Rust 102 个测试套件，`3505 passed / 0 failed / 68 ignored`
- `keelshell-app`，`1428 passed / 0 failed / 2 ignored`
- Python 工具，`542 tests / 3 skipped`
- 依赖版本策略、`cargo fmt --all --check`、严格 Clippy 和 readiness、observer、
  small-stack 三个 controller 阶段通过

完整日志曾写入本机 `/tmp/keelshell-main-final-gate-20261203.log`，该日志在本次资源
清理阶段删除，不作为仓库交付原件。

## 独立复核

独立只读复核固定在 `f0e43e24`，不修改源码、文档、索引或资源，不提交、不推送、不清理
资源。复核结论如下：

| 严重级别 | 发现 |
| --- | ---: |
| P0 | 0 |
| P1 | 0 |
| P2 | 0 |
| P3 | 0 |

复核范围包括 CDB 命令参数边界、固定诊断投影的隐私边界、测试覆盖和文档状态。独立复核
确认源码没有 P0、P1 或运行时 P2。复核发现历史 parser trace 记录的提交绑定和测试计数
仍对应 2026-10-08 的候选状态，属于文档证据绑定 P2。该问题已在本次交接文档更新中修复，
历史记录现在明确保留原日期、原提交和原测试结果，并链接当前整合记录。修复后的本次
文档变更通过 `git diff --check` 和 JSON 解析检查。

独立复核确认本候选只允许作为离线诊断能力进入主线，不能把 POSIX 回归或脚本解析结果
写成真实 Windows/CDB 成功。

## 未验证边界

真实 Windows CDB 启动、五项 Windows 控制、固定原应用诊断、原始 `0xc0000409` 原因、
Windows/Linux 原生桌面和完整发行验收仍为开放状态。后续真实 Windows 结果必须绑定新的
Windows 提交、原始运行回执和独立复核。
