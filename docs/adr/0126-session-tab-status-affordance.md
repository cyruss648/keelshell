# ADR 0126：SSH 会话标签状态提示

- 日期：2026-11-13
- 状态：已实现；focused 修订门禁通过；新的完整门禁、独立复核和原生桌面验收仍待完成
- 范围：工作区会话标签、状态语义、关闭操作提示
- 关联：[原生工作区](../product/NATIVE_WORKBENCH.md)、[测试记录](../testing/records/2026-11-13-session-tab-status-affordance.md)

## 背景

会话栏已经支持多个 SSH 标签、活动标签切换和独立关闭。标签主体只有标题和
关闭动作，连接中、已连接、已结束或恢复占位状态主要依赖标题下的文字，长标题
和窄窗口中不容易快速扫描。

## 决定

- 每个会话标签显示一个 7px 状态点。状态来自当前 `TerminalView`：
  - 已结束使用 muted token；
  - 已连接使用 success token；
  - 连接中或未连接使用 warning token。
- 标签的 `aria_description` 使用当前语言公开 `Status: ...` 或对应中文状态，
  复用终端已有状态文本，不在视图中复制连接生命周期。
- 关闭按钮补充双语 tooltip；既有 `close-tab` action、事件阻止、焦点恢复和
  会话实体身份保持不变。
- 颜色只消费 `Palette` 语义 token，Frost、Graphite、Lavender 共用同一会话视图，
  不按主题 ID 分支。

## 验证

- 实现修订 SHA：
  `e3b9060d7b7733e0aaea121728f3fa21b7f5186b`；
- `session_tabs`：`8 passed / 0 failed / 1123 filtered out`；
- `workbench_layout`：`10 passed / 0 failed / 1121 filtered out`；
- app 严格 Clippy：通过；
- 上一提交 `8c35da2` 的独立复核指出的状态测试覆盖和交接状态两个 P2 已在本片
  修订中关闭；新的 exact SHA 独立复核与 `python3 scripts/check.py` 仍需执行。

## 边界

这些结果证明真实 GPUI 渲染树、状态语义、生命周期 fail-safe 投影和事件路由。
macOS/Windows/Linux 原生
窗口、VoiceOver/NVDA、IME、像素对比度、真实 SSH 长流程、安装包和签名仍需单独
验收；headless 测试不代签这些边界。
