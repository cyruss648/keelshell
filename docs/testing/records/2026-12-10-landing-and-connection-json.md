# 2026-12-10 空工作区入口与自有连接 JSON 往返

## 范围与源码基线

工作区为 `/Users/hdh/work/develop/projects/keelshell`，分支 `main`。本批开始前的
CI 修复基线为 `4bef3522d5224a497cbd30dd018de22d1a2c055f`；该提交的 `Quality`
run `48447290548` 在 Windows、Ubuntu 和 macOS 三个 job 全部成功。本批在
`4bef3522` 基础上修改启动页信息层级和专项证据，提交后的新 run 另记。

## 空工作区入口

`empty_workspace_body` 不再内联快速连接表单，启动后的主区域直接显示连接库。
`library-quick-connect` 按钮放在连接库工具栏，调用原有 `open_quick_connect`；
命令面板入口继续可用。表单可用 Escape 关闭，原有一次性连接和“保存为持久
连接”动作不变。UI 只使用现有组件和语义 token，没有新增 theme id 分支或
字面颜色。

专项命令与结果：

```sh
cargo test -p keelshell-app --bin keelshell-app --locked quick_connect -- --test-threads=1
```

结果 `6 passed, 0 failed`。其中启动断言确认 `quick-connect-surface` 不存在，
`library-quick-connect` 与 `connection-library` 可见；480 像素宽窗口测试先
确认连接库可用，再打开表单验证 Connect 动作仍在表单边界内。连接库相关专项
`workspace::tests::library` 为 `31 passed, 0 failed`。

## 自有 JSON 导入导出

产品只保留 KeelShell 自己的“导入 JSON / 导出 JSON”。测试素材来自本机已有的
另一 SSH 客户端配置，离线只提取名称、地址、端口、远程用户名和文件夹分组，再
转换成 schema v1 的 KeelShell JSON。源配置中的加密密码字段没有解密、复制、
入库或提交；夹具文件中也不含 `password`、`credential_ref` 或其它秘密。转换
只作为测试数据准备，不形成产品内的外部格式导入能力。

完整离线转换得到 60 条 SSH 记录和 9 个文件夹，跳过 3 条非 SSH 记录；测试夹具
筛选其中 5 条 loopback 记录，端口为 `10023` 至 `10026`，组路径为
`公司/京东云`。夹具位于
`crates/keelshell-core/tests/fixtures/derived_connections.json`。

领域专项：

```sh
cargo test -p keelshell-core --locked --test derived_connection_import
```

结果 `1 passed, 0 failed`。覆盖 JSON 导入计数、组路径和文件夹解析、StateStore
保存加载、导出、再次导入、导出不含凭据或密码字段。

生产 UI 端到端专项：

```sh
cargo test -p keelshell-app --bin keelshell-app --locked \
  derived_connection_json_imports_exports_and_connects_to_a_real_loopback_ssh -- --nocapture
```

结果 `1 passed, 0 failed`。测试通过生产剪贴板按钮导入夹具，确认 5 条记录与
端点，点击“导出 JSON”解析剪贴板并确认 5 条记录及无秘密字段，再次导入确认
重复项全部跳过。随后用导入档案打开生产登录提示，在测试内把目标改为本机
loopback SSH 夹具的临时端口和账户，输入夹具密码并固定测试服务器 SHA-256
指纹。russh 服务器记录到成功认证，会话成功建立，最后关闭标签并停止服务器。

这是本机真实 SSH 传输认证测试，不是连接本机其它客户端配置中的生产服务器，
也不提供物理桌面窗口截图。外部配置转换脚本未进入产品源码或仓库。

## 工程门禁

- `cargo fmt --all --check`：通过。
- `cargo clippy -p keelshell-app --all-targets --locked -- -D warnings`：通过。
- `python3 -B scripts/check.py --policy-only`：依赖版本政策通过。
- 首次严格 Clippy 发现专项中直接 `expect` 剪贴板文本，已改用测试模块的
  `checked_option` 辅助；原始失败由命令日志保留。

首轮完整门禁 `/tmp/keelshell-2026-12-10-gate-r1.log` 在 workspace 严格 Clippy
发现新增 core 集成测试中的 10 处 `expect`，说明只检查 app crate 的专项不足以
覆盖新文件。改为与仓库其它 core 测试一致的 `checked` 辅助后，workspace
Clippy 与专项重新通过。

第二轮完整门禁 `/tmp/keelshell-2026-12-10-gate-r2.log` 在 workspace 测试阶段
发现三处旧测试仍假设首页内联快速连接：`modal_scope` 两项断言找不到
`quick-connect`，首启动测试找不到 `quick-host`。这些测试现先点击连接库中的
`library-quick-connect`，再检查原表单、模态隔离和双语标签；没有修改生产行为。
失败原件保留。

最终完整门禁：

```sh
python3 -B scripts/check.py
```

结果 `exit=0`，原始日志 `/tmp/keelshell-2026-12-10-gate-r3.log`：Python 工具
`546 tests / 3 skipped`，格式化、workspace 全部目标严格 Clippy 和依赖版本政策
通过，Rust workspace 汇总 `3508 passed / 0 failed / 68 ignored`，其中
`keelshell-app` 为 `1430 passed / 0 failed / 2 ignored`；readiness error、
observer IO-error 和 small-stack controller 三个独立阶段全部通过。日志中的
linker `__eh_frame` 提示是现有调试构建链接器警告，不影响测试或 Clippy 退出码。

## 独立复核与边界

独立只读复核在本批提交前检查：启动页是否仍挂载内联表单、快速连接是否保留
Escape 与命令面板路径、自有 JSON 是否保持 schema v1 和秘密字段排除、测试
夹具是否含密码或凭据引用、新增测试是否覆盖真实服务器认证，以及文档是否把
外部客户端私有格式误写成产品能力。复核发现的问题已在提交前修正；详细结论
与提交后 CI 回执在下方继续记录。复核结论为 P0–P3 均为 0。

## 提交后 CI 与夹具时序修复

提交 `c0eb564525522900eee6a3c19138d444a7517b89` 触发的三个 workflow 中，两条
Windows 专项 run `48460830807` 和 `48460830770` 全部成功。`Quality` run
`48460830801` 的 macOS job 在 `Rust quality gate` 失败。原始日志保存为
`/tmp/keelshell-ci-macos-quality.log`：失败项为
`crates/keelshell-ai/tests/request_options_http.rs` 的
`isolated_proxy_failure_diagnostics_preserve_child_status_and_reap`，期望
`Some("child nonzero exit")`，实际得到 `Some("pipe EOF deadline")`。子进程已
被回收且 stderr 已包含目标诊断文本，只有 pipe EOF 比 `try_wait` 晚约 60 毫秒；
这是测试夹具把 EOF 延迟覆盖为更强失败证据的时序假设问题，产品隔离和清理逻辑
不变。

夹具现在只在子进程仍存活时报告 `child execution deadline`，在子进程已回收但
pipe 未 EOF 时报告 `pipe EOF deadline`；子进程和两条 pipe 都已结束时不再把
有效失败改写成超时分类。原始失败日志保留，修复后的
`cargo test -p keelshell-ai --test request_options_http --locked -- --test-threads=4`
为 `18 passed / 0 failed`，`cargo fmt --all --check` 和
`cargo clippy -p keelshell-ai --all-targets --locked -- -D warnings` 均通过。

修复后的完整门禁 `/tmp/keelshell-2026-12-10-gate-r5.log` 以 `EXIT=0` 收口：
Python 工具 `546 tests / 3 skipped`，格式化、workspace 全部目标严格 Clippy
和依赖版本政策通过，Rust workspace 汇总 `3508 passed / 0 failed / 68 ignored`，
其中 `keelshell-app` 为 `1430 passed / 0 failed / 2 ignored`；readiness error、
observer IO-error 和 small-stack controller 三个独立阶段全部通过。中间一轮
`/tmp/keelshell-2026-12-10-gate-r4.log` 在 small-stack controller 出现一次
`EmptyReply`，单独重跑两次均通过，第五轮完整门禁也通过；该失败原件保留，
未据此放宽生产协议或清理断言。

修复提交 `dd51d813988aa1b7342c0d53ded87f09f99657ee` 的三个 run 全部成功：
`Quality` `48466410242`（Windows、macos-26、ubuntu-24.04、windows-2025 三个
job）、`Windows monitor integration` `48466410204` 和 `Windows OpenSSH monitor
integration` `48466410248`。这组回执绑定包含夹具修复的精确源码提交。
之后先追加证据文档，当前本地、tracking 和 `origin/main` 一致；本批末尾另有
未提交的连接库工具栏分组切片，其最终门禁和 CI 回执单独收口。
上述 `dd51d813` HEAD 的 `--policy-only` 依赖政策、`git diff --check` 和 JSON
格式检查通过。

## 连接库工具栏信息层级

`library_import_toolbar` 仍把六个动作和搜索框放在同一行，紧凑窗口里新建、
一次性连接、导入、导出和加密同步同时竞争注意力。本次将按钮保留在原有
`library-actions-toolbar` 中，同时拆为两个带 Role::Group 和双语 aria 标签的
子组：`library-connect-actions` 收纳“新建连接/快速连接”，
`library-data-actions` 收纳“导入 JSON/从剪贴板导入 SSH 配置/加密同步/导出 JSON”。
按钮 ID、双语 Accessibility 标签、tooltip、禁用条件、点击动作和生产状态机均未
改变；没有新增主题 ID 分支或字面颜色。

`compact_library_exposes_bilingual_toolbar_and_batch_semantics` 在 480×580、
中英文下新增断言：两个子组的 Role 与标签正确，六个按钮（含快速连接）仍全部
可见、标签正确并位于外层工具栏边界内；同时用 GPUI 元素路径分别验证按钮属于
对应子组且不出现在另一个子组。按最终源码执行的 `cargo fmt --all --check`、
专项测试与 `cargo clippy -p keelshell-app --all-targets --locked -- -D warnings`
均通过。

最终提交 `a86833958b7003903e47db1031889cd6939cfe3e` 的完整
`scripts/check.py` 退出码 0，Rust workspace `3508 passed / 0 failed /
68 ignored`，其中应用 `1430 passed / 0 failed / 2 ignored`，Python
`546 tests / 3 skipped`，三个 controller 阶段全部完成。推送到 `origin/main`
后，`Quality` run `48495570748` 的 macOS、Ubuntu、Windows 三个 job 全部成功；
`Windows monitor integration` run `48495570760` 与 `Windows OpenSSH monitor
integration` run `48495570762` 也全部成功。本地、tracking 与远端回执见末尾。

本机真实 loopback SSH 认证不等于用户 FinalShell 配置中生产服务器的连接测试。
物理桌面窗口、Windows/Linux 原生矩阵、辅助技术和发行验收继续开放。
