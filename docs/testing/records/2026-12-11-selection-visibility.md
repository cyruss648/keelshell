# 2026-12-11 主题选中态可见性全量排查与修复

## 用户观察与范围

用户提供的 `关于与更新` 界面显示，雾紫浅色主题下“关闭/每天/每周”
选择按钮与周围卡片几乎无法区分。本轮排查所有内置主题族、浅深变体和
`selected` / `surface_active` / `surface_hover` 使用点，不把图片范围限定为
唯一问题。

## 根因

- Kit 的 `.selected()` ghost 按钮使用 `button_active` 背景，
  原映射为 `surface_active`；列表和表格的 active 背景也使用同一 token。
- 六个变体中，`surface_active` 和 `selected` 与相邻表面的亮度比仅为
  `1.01–1.60:1`。原设计测试检查 `text/muted/accent` 在选中背景上的可读性，
  但没有检查选中背景与未选中表面本身的区别。
- 部分自定义视图把 `accent` 文字叠在 `selected` 背景上。加深背景后，
  该组合在浅色主题下会低于 `4.5:1`，因此不把 accent 作为通用选中态前景。

## 修复

- `crates/keelshell-app/src/design/palette.rs` 与 `registry.rs` 调整六个变体的
  `selected`：浅色主题使用更深的有色灰，深色主题使用更亮的有色灰。
- `design/kit.rs` 让 Kit 的列表和表格 active 背景使用同一个 `selected` token。
- 所有 ghost 按钮通过既有 Kit adapter 和 `selected` token 一起变化；
  更新设置、AI 后端、隧道方向、文件操作、工作流选择等共享该路径。
- `design/tests.rs` 添加三类约束：
  1. `selected` 与 canvas/surface/hover/active/chrome/toolbar/sidebar 至少 `1.5:1`；
  2. `text` 在 `selected` 上至少 `4.5:1`；
  3. Kit 列表与表格 active 色等于当前 Palette 的 `selected`。
- ADR 0170 记录决定，避免业务视图按主题 ID 分支。

## 验证

```
cargo fmt --all -- --check
cargo test -p keelshell-app --locked design::tests -- --test-threads=4
```

设计专项为 `4 passed / 0 failed`。第一次实现尝试曾因格式字符串参数错误和
accent 前景约束失败，已改为显式位置参数并移除不适用的通用 accent 组合。

当前源码完整门禁 `/tmp/keelshell-selection-visibility-gate.log` 为 `EXIT=0`：
Python `546 passed / 3 skipped` 与归档专项 `30 passed`，workspace Rust 共
104 个测试组 `3515 passed / 0 failed / 73 ignored`；格式化、严格 Clippy、
依赖策略、readiness、observer 与 small-stack controller 阶段均通过。

六个变体实测的最小选中背景对比度：

| 主题/模式 | 选中背景 vs 相邻表面 | 正文 vs 选中背景 |
| --- | ---: | ---: |
| Frost / Light | 1.51:1 | 8.71:1 |
| Frost / Dark | 1.97:1 | 5.43:1 |
| Graphite / Light | 1.52:1 | 7.72:1 |
| Graphite / Dark | 1.97:1 | 6.13:1 |
| Lavender / Light | 1.58:1 | 7.09:1 |
| Lavender / Dark | 1.85:1 | 5.92:1 |

## 边界

本记录证明 token 数值和 GPUI 映射。真实 macOS 窗口截图、不同显示器、
Windows/Linux 桌面及 VoiceOver/NVDA 仍需独立原生验收。隐藏在自定义视图内部、
不通过 `selected` token 的装饰性状态不属于本次“选中项”修复范围。
