# main 整合门禁与磁盘监控回归记录

日期：2026-12-03，时区 Asia/Shanghai。

## 范围

本记录覆盖 `feature/main-visual-integration-20261106` 合并到本地 `main` 后的验证。
合并提交为 `46103c56f2aee781e7ac9f87d8ec31fff0f8a1a3`。
磁盘监控修复提交为 `98b4aead940a2cddbe22b24888e4c3f2546972b0`，已推送到远端 `main`。

合并树相对已验证窗口生命周期分支只新增了三处工作区 UI 变更，其中磁盘监控选择器
的嵌套滚动调整触发了两项现有布局回归。修复将磁盘设备选择器恢复为固定
`160px` 高度，保留既有生产滚动路径，并补做受影响测试。

## 工具链

```text
rustc 1.100.1 (20ddd0171 2026-11-25)
cargo 1.100.1 (3acc79c0c 2026-11-05)
```

workspace 集中声明最低 Rust 版本 `1.100`。仓库没有 `rust-toolchain`、
`rust-toolchain.toml` 或其它精确工具链 pin。直接 registry 依赖继续使用 `x.y`
声明，Cargo.lock 保留实际解析版本。

## 初始合并门禁

按 `docs/testing/SHARED_TARGET.md` 清理六个 KeelShell workspace 包产物后，在合并提交
`46103c5` 上执行：

```text
python3 -B scripts/check.py
```

依赖策略、Python 工具测试、格式和严格 Clippy 均通过。workspace 阶段实际结果为：

```text
keelshell-app: 1426 passed / 2 failed / 2 ignored
```

失败项均为磁盘设备选择器最后一行无法完全进入嵌套滚动区域：

- `monitor::tests::disk_monitor_minimum_workspace_languages_themes_scroll_and_selection_are_stable`
- `monitor::tests::independent_disk_monitor::independent_disk_samples_survive_production_theme_buttons_and_focused_input`

失败原始日志保存在本机 `/tmp/keelshell-main-full-gate-20261203.log`，该日志不作为仓库
交付原件。

## 修复与专项验证

修复文件为 `crates/keelshell-app/src/monitor_disk.rs`。选择器恢复为固定高度
`160px`，避免合并候选中的 `max_h` 与外层布局共同计算出不能容纳最后一行的高度。

修复后执行：

| 命令 | 结果 |
| --- | --- |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo test -p keelshell-app --locked disk_monitor_minimum_workspace_languages_themes_scroll_and_selection_are_stable -- --test-threads=1` | 1 passed |
| `cargo test -p keelshell-app --locked independent_disk_samples_survive_production_theme_buttons_and_focused_input -- --test-threads=1` | 1 passed |

## 修复后完整门禁

在 `98b4aea` 上重新执行：

```text
python3 -B scripts/check.py
```

结果为 `CHECK_EXIT_CODE=0`。依赖版本策略、Python 工具测试、格式、严格 Clippy、
workspace 测试和三个 controller 阶段均通过。

workspace 阶段解析了 102 个 Rust 测试套件，统计为：

```text
3505 passed / 0 failed / 68 ignored
```

其中 `keelshell-app` 为 `1428 passed / 0 failed / 2 ignored`，
`keelshell-core` 为 `262 passed / 0 failed`。Python 工具测试为
`529 passed / 3 skipped`。readiness、observer 和 small-stack controller 均通过，
没有调用供应商 CLI 或模型。

当前 `main` 的本地、tracking 和远端提交均为：

```text
98b4aead940a2cddbe22b24888e4c3f2546972b0
```

## 边界

本记录不扩大三平台原生桌面、真实 SSH/Podman 长流程、IME、辅助技术、签名、公证、
安装、升级、回滚或完整发行验收范围。
