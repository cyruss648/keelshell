# ADR 0164 — 窗口关闭审核的信息层级与未确认清理状态

- 日期：2026-12-02
- 状态：源码候选已实现；窗口专项与受影响包 Clippy 已通过；独立复核、完整门禁和原生桌面验收待完成
- 关联：[工作区窗口指南](../product/WORKSPACE_WINDOW_SWITCHER.md)、[独立工作窗口](0114-independent-workspace-windows.md)、[测试记录](../testing/records/2026-12-02-window-close-review.md)

## 背景

窗口关闭已经使用精确的 `CloseReview` 票据保护窗口 owner、SSH 连接、未保存草稿、
远程面板和后台 worker。原审核弹窗只显示简短的字符串摘要，用户无法快速判断本次
审核覆盖的是当前窗口、整个配置组，还是安装更新流程，也无法在确认前看到每个窗口
的主机上下文和待丢弃草稿数量。

清理结果未知时，owner 必须继续保留，系统不能自动重试或误认为 SSH 已经关闭。这个
状态也需要显示原始关闭意图，让用户知道重新审核对应的是关闭窗口、退出应用还是安装
更新。

## 决定

关闭审核继续使用现有 `CloseReview` 和精确快照作为唯一授权边界。UI 增加三层信息。

- 标题区显示关闭审核和当前 `CloseIntent`，并使用锁图标表达资源回收边界。
- 范围卡片显示关闭意图、该意图的影响范围和参与审核的窗口数量。
- 每个窗口卡片显示稳定窗口序号、当前主机上下文、已拥有 SSH 会话数量和文件草稿数量。

未确认清理状态使用危险语义卡片和单独的人工核对提示。它保留原始 `CloseIntent`，
提供保留窗口和确认后重新审核两个入口。重新审核只重新读取当前 owner 状态并生成新
票据，不重放旧的清理动作。

所有颜色、圆角和图标继续从现有主题语义 Palette、组件 token 和 GPUI Kit asset
路径获取。窗口卡片使用 Group 语义和完整双语无障碍标签。关闭审核正文继续使用
`framed_modal` 的独立滚动区域，底部操作保持可达。

## 后果

用户在确认前可以区分单窗关闭、聚合退出和安装更新，也可以看到每个参与窗口的清理
上下文。窗口、会话、草稿或格式变化仍会让旧票据失效。信息展示不改变 owner 回收、
撤权、未知结果保留或 sibling 隔离的状态机。

本批已通过 `workspace::tests::windows::` 的 19 项 GPUI 生产回归，以及
`cargo clippy --locked -p keelshell-app --bin keelshell-app --tests -- -D warnings`。
完整 `scripts/check.py`、非作者复核、真实 SSH/Podman 长流程、macOS 多窗口、Windows/Linux
桌面、IME、VoiceOver、签名、公证和安装验收仍需独立完成。
