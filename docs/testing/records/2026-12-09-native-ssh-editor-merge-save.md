# 2026-12-09 原生 SSH 编辑器三方合并、迟到保存与换行策略验收

本记录在真实 macOS GPUI 应用中，用本机自有 OpenSSH/SFTP 夹具验证远程文本编辑器的
三方合并采用、保存期间迟到草稿保留、下一次保存基线重建，以及连续无末尾 LF 保存。
本机限定结果不替代 Windows/Linux 桌面、物理紧凑窗、IME、辅助技术或发行验收。

## 源码和包绑定

- 仓库：`/Users/hdh/work/develop/projects/keelshell`。
- 基线：`2383ff889c49f41775a148790ae9ec2285bcbb92`，`main` 与 `origin/main` 一致。
- 源码树摘要：`65ea41f28a547bddb08d3486a4c87f7490676a9a`。
- 工作区在文档更新前无未提交改动。
- Rust/Cargo：`1.100.1`。
- 应用测试清单：`/tmp/keelshell-native-20261209-eio2ih4c/evidence/app-test-inventory.txt`，1430 项。
- 目标用例存在于该清单：
  `files::transfer_tests::conflict_merge_tests::merge_adopt_save_keeps_late_newer_draft_and_rebases_next_save`、
  `files::transfer_tests::conflict_merge_tests::editor_format_tests::independent_editor_format_no_newline_keeps_lf_policy_across_empty_and_plain_saves`、
  `files::transfer_tests::conflict_merge_tests::editor_format_tests::independent_editor_format_r1_late_save_rebases_new_bom_once`。
- 本次包：`/tmp/keelshell-native-20261209-eio2ih4c-rerun/KeelShell.app`。
- `keelshell-app` SHA-256：`bf6778fabfc42bd61454f6a39197990a0cfe58cddcabd7bdcc215fffccef5dc0`。
- `keelshell-mcp` SHA-256：`ddadff6ff0be14e3e8d78dc7f3aacbe090365c12ca7f2af93fd5d2d803958b7c`。
- 清单记录 `native_acceptance: "not performed by this script"`，原生结果由本记录单独提供。
- 首次包路径曾出现 `sandbox_extension_issue_file_to_process ... Operation not permitted`，
  启动没有成功；该失败保留在 `/tmp/keelshell-native-20261209-eio2ih4c/evidence/app-merge.log`，
  不用于验收。复制到独立路径后重新启动成功。

## 本机 SSH 夹具

- 根目录：`/tmp/keelshell-native-20261209-eio2ih4c`。
- 服务：本机 `sshd -D -e -f .../sshd_config`，端口 `51368`，用户 `hdh`。
- 主机指纹：`SHA256:flwki12RkDccewN8qE3SNBvqUc3em+NJYEkLZD2Ikh8`。
- 私钥、`known_hosts` 和口令只存在于临时夹具，不写入仓库。
- 应用使用独立 `KEELSHELL_DATA_DIR=/tmp/keelshell-native-20261209-eio2ih4c/native-data-merge-rerun`。
- AX 显示连接 `hdh@127.0.0.1:51368`，状态“已连接”，认证使用私钥并确认了主机指纹后重连。
- 远端工作目录：`/private/tmp/keelshell-native-20261209-eio2ih4c/remote`。
- 初始 `merge.txt`：`base line\nunchanged\n`，20 字节，SHA-256
  `05d8f9d4e5a2dc2543bf4d338fd9f6630d6af445bd0948a0574a4741c3595af4`。
- 初始 `no-newline.txt`：`seed`，4 字节，无末尾 LF，SHA-256
  `19b25856e1c150ca834cffc8b59b23adbd0ec0389e58eb22b3b64768098d002b`。

所有 UI 操作使用 `cua_repl` 原生可访问性动作；每次点击、展开、滚动或模式切换后都重新读取 AX。

## 三方合并采用

1. 在 `merge.txt` 编辑草稿写入 `local line\nunchanged\n`，AX 状态显示
   `正在编辑 .../merge.txt · 20 字节 · UTF-8；BOM：无；换行：LF`。
2. 独立通过 SSH 将远端改为 `base line\nremote line\n`，22 字节，SHA-256
   `62e5735823a4a542eaad8b8fc8ae62bd307b93ac737d9d25c3970e3f521fd802`。
3. 在新鲜 AX 中点击“读取远端并合并”，进入合并审核；点击“合并全文”显示
   `已解决的合并全文（尚未写入） · 23 字节 · 末尾 LF: 有`，`当前冲突` 为 disabled，
   全文为 `local line` 与 `remote line`。点击“采用合并草稿”后，编辑草稿显示两行合并结果，
   远端仍未写入。
4. “审核并保存”显示 `22 → 23 字节`、`UTF-8；BOM：无；换行：LF`、
   `末尾 LF：有；末尾 CR：无`、完整最终全文和“展开审核”。展开后点击“确认”。
5. 应用状态显示“远程文件已原子保存并完整读回”，备份为
   `.merge.txt.keelshell-backup-4c74dc9f-ab9f-4ff1-8cd1-3ea9e0fcc1b9.txt`。
6. 独立 SSH 读回目标为 23 字节，SHA-256
   `600cda93d170a45035e365b09ad154b5aae9c904d1e97fc5e69cdee923f8bbd4`，
   正文 `local line\nremote line\n`。备份为 22 字节，
   SHA-256 `62e5735823a4a542eaad8b8fc8ae62bd307b93ac737d9d25c3970e3f521fd802`，
   正文与采用前远端一致。

结论：本机 macOS 原生三方合并采用、完整审核、原子保存、备份和目标读回闭环通过。

## 保存期间迟到草稿与下一次保存基线

本场景复用同一合并路径：

1. 基线仍为 `base line\nunchanged\n`，本地草稿 `local line\nunchanged\n`，独立远端改为
   `base line\nremote line\n`。合并审核显示无冲突，采用后草稿为 `local line\nremote line\n`。
2. 保存审核显示 `22 → 23 字节`。点击“确认”后，在同一次原生交互中把草稿改为
   `latest line\nremote line\n`。
3. 保存完成后 AX 保留新草稿，并显示“远程文件已原子保存并完整读回”，备份
   `.merge.txt.keelshell-backup-b0a8ed3d-dc45-476b-815b-4d29fa6fb84a.txt`。
4. 独立 SSH 读回审核版目标为 23 字节，SHA-256
   `600cda93d170a45035e365b09ad154b5aae9c904d1e97fc5e69cdee923f8bbd4`，
   正文 `local line\nremote line\n`；备份为 22 字节，等于采用合并前的远端版本。
5. 再次进入“审核并保存”，审核显示 `23 → 24 字节`，基线元数据的修改时间为
   `2026/12/09 12:22`，最终全文为 `latest line\nremote line\n`。这证明下一次审核使用
   成功保存后的 23 字节读回作为新基线，并准备保留的新草稿内容。
6. 展开审核并点击“确认”，备份为
   `.merge.txt.keelshell-backup-43c9942b-8dc7-4570-98aa-ac9711986a97.txt`。
7. 独立 SSH 读回最终目标为 24 字节，SHA-256
   `3bf5fb34d6fbf1bdcb246e3db248a66b054deb1ca57bfa8b5ebce0bba968bb1e`，
   正文 `latest line\nremote line\n`；备份为 23 字节，SHA-256
   `600cda93d170a45035e365b09ad154b5aae9c904d1e97fc5e69cdee923f8bbd4`，
   等于第一次成功保存的版本。

结论：审核确认后保留下来的新草稿没有被成功保存结果覆盖；下一次保存审核以成功保存的
读回为新基线，并最终按用户新草稿落盘。本机 macOS 原生闭环通过。

## 连续保存与末尾换行策略

`no-newline.txt` 初始载入时 AX 显示
`4 字节 · UTF-8；BOM：无；换行：无换行；新增使用 LF`。

1. 草稿改为 `seed\n`；审核显示 `4 → 5 字节`、`末尾 LF：有；末尾 CR：无`。
   确认后独立 SSH 读回 5 字节，SHA-256
   `4a6689419b00b11700c9b6246bcfa8936c8f5e1e824db3a7e57030e2d1c1a684`，
   正文 `seed\n`；备份为原始 4 字节无 LF 的 `seed`。
2. 草稿清空；审核显示 `5 → 0 字节`、`末尾 LF：无；末尾 CR：无`。
   确认后独立 SSH 读回 0 字节，SHA-256
   `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`；
   备份为 5 字节 `seed\n`。
3. 草稿改为 `plain`；审核显示 `0 → 5 字节`、`末尾 LF：无；末尾 CR：无`。
   确认后独立 SSH 读回 5 字节，SHA-256
   `a116c9ed46d6207734a43317d30fd88f52ac8634c37d904bbf4e41d865f90475`，
   原始字节为 `b'plain'`，末尾 LF 为 false；备份为 0 字节。

结论：显式写入的 LF 被保留；空内容保存保持 0 字节；普通文本保存不会自动补末尾 LF。
本机 macOS 原生闭环通过。

## 边界和开放项

- 本记录只覆盖本机 macOS arm64、当前隔离包、当前本机 OpenSSH/SFTP 夹具和文件中所列路径。
- 没有执行物理 `900×580` 缩放、真实 Windows/Linux 桌面、IME、VoiceOver/NVDA、签名、
  公证、安装、升级或回滚。
- 没有扩大为 FILE-05/M4、三平台产品完成或完整发行验收。
- 代码未修改；本轮是精确源码上的原生验收和状态文档更新。
- 临时私钥、主机密钥和指纹只用于本机夹具；仓库记录不包含凭据或可访问 URL。
