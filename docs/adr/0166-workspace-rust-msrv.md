# ADR 0166：集中声明 workspace Rust 最低版本

日期：2026-12-03。

## 背景

开发环境当前使用 Rust/Cargo `1.100.1`。项目此前没有机器可读的 Rust 最低版本声明，
因此成员 crate 的实际语言与标准库兼容边界只能通过当前源码和 CI 工具链间接观察。
项目仍需要跟随开发环境或 CI runner 提供的工具链，不应通过仓库文件选择某一个精确
patch 版本。

## 决策

根 `Cargo.toml` 的 `[workspace.package]` 集中声明：

```toml
rust-version = "1.100"
```

六个 workspace crate 通过 `rust-version.workspace = true` 继承该声明。`1.100` 是
项目支持的最低 Rust 版本，允许使用 `1.100.1` 及后续兼容工具链。项目不新增
`rust-toolchain`、`rust-toolchain.toml` 或其它工具链选择文件。

直接 registry 依赖仍集中在根 `[workspace.dependencies]`，并继续使用 `x.y` 版本要求。
`Cargo.lock` 保留 Cargo 解析出的完整 patch 版本。

## 影响

Cargo metadata、构建和 CI 会明确展示统一的 `rust_version`。开发机升级 Rust 时，
只需验证新工具链满足该最低版本，不能把新 patch 版本写入 manifest。若未来需要降低
最低版本，必须重新检查源码 API、依赖支持范围和跨平台 CI 结果。
