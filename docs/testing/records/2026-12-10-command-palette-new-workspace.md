# 2026-12-10 快速操作中心新增窗口动作

## 范围与源码基线

工作区为 `/Users/hdh/work/develop/projects/keelshell`，分支 `main`。本片从
`59db0d3c70924ba3f9f88606552b2712f3f50313` 继续，只扩展快速操作中心的动作目录
和 Workspace 映射，复用既有 `Workspace::new_workspace_window`。新建窗口仍受
`AppWindows::can_open` 和配置有效性约束，不新增 I/O、凭据或远端权限路径。

## 变更

- 纯动作模型增加 `NewWorkspaceWindow`、稳定路由键 `new-workspace-window`、
  中英文标题/说明/关键词，以及需要窗口额度的上下文准入条件。
- Workspace 每次渲染命令面板时读取 `app_windows.can_open()` 与
  `configuration_current(cx)`；额度用尽或配置待重载时结果中不显示该动作。
- Enter 与鼠标点击共用 `run_command_palette_action`，最终调用原有新建窗口入口；
  配置写入、维护、关闭或待重载的拒绝逻辑保持在原处理函数中。
- 该动作追加在注册目录末尾，空查询默认前 12 项和既有同等级排序不变。

## 专项验证

```sh
cargo fmt --all --check
cargo clippy -p keelshell-app --all-targets --locked -- -D warnings
cargo test -p keelshell-app --locked command_palette -- --test-threads=1
```

结果分别为通过、无 Clippy 问题、`23 passed / 0 failed`。专项覆盖：

- 中英文关键词均可检索到新动作，默认上下文不显示；
- 900×580、空工作区通过中文搜索和 Enter 打开第二个独立窗口，面板关闭，
  两个窗口的 window/layout ID 不同，共享 `AppWindows` 实体相同，新窗口没有
  继承标签、草稿、会话或登录状态；
- 配置失效后同一英文查询不再显示该动作。

首轮严格 Clippy 因测试辅助函数使用 `expect` 失败，已改为本模块内的匹配辅助；
只读复核发现测试记录声称 900×580 而专项仍使用默认窗口，随后把该测试改为
`mount_sized(cx, Vec::new(), 900., 580.)`，重新执行通过。复核复检后没有
P0–P2 发现，merge recommendation 为 `APPROVE`。没有放宽生产断言。

最终完整门禁 `python3 -B scripts/check.py` 退出码 0，原始日志
`/tmp/keelshell-2026-12-10-gate-command-palette-final.log`：Rust workspace
合计 `3511 passed / 0 failed / 68 ignored`，其中 `keelshell-app` 为
`1433 passed / 0 failed / 2 ignored`，Python 为 `546 tests / 3 skipped`；
格式、workspace 全部目标严格 Clippy、依赖策略和三个 controller 阶段全部通过。

功能提交 `cac58c7635548c6d60838a345632528998a33c5d` 推送后，`Quality` run
`48515588618` 的 `windows-2025`、`ubuntu-24.04` 和 `macos-26` 三个 job 全部
成功；`Windows monitor integration` run `48515588587` 与
`Windows OpenSSH monitor integration` run `48515588493` 也全部成功。
精确 HEAD、tracking 分支和 `origin/main` 均为该提交。CI 成功只覆盖仓库定义的
工程门禁与集成专项，不代签三平台真实桌面、辅助技术和发行验收。

## 边界

GPUI 专项验证的是受控测试窗口与共享状态，不等于三平台真实桌面、物理
`900×580`、IME/CJK/RTL、VoiceOver/NVDA 或发行安装验收。命令面板仍不能绕过
SSH、文件、AI 与配置写入的既有审核路径。
