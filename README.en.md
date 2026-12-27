<p align="center">
  <img src="assets/icons/png/256.png" width="112" height="112" alt="KeelShell application icon">
</p>

<h1 align="center">KeelShell</h1>

<p align="center">
  <strong>Connect to your servers. Stay focused on your work.</strong><br>
  A native SSH workspace built with Rust and GPUI Kit, bringing remote terminals, files, host status and AI assistance together.
</p>

<p align="center">
  <a href="README.md">简体中文</a> · English
</p>

<p align="center">
  <a href="https://github.com/cyruss648/keelshell/actions/workflows/ci.yml"><img src="https://github.com/cyruss648/keelshell/actions/workflows/ci.yml/badge.svg" alt="Quality"></a>
  <a href="https://github.com/cyruss648/keelshell/actions/workflows/release.yml"><img src="https://github.com/cyruss648/keelshell/actions/workflows/release.yml/badge.svg" alt="Release"></a>
</p>

<p align="center">
  <a href="#getting-started">Getting started</a> ·
  <a href="#features">Features</a> ·
  <a href="#ai-assistance-and-external-mcp">AI and MCP</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="docs/ROADMAP.md">Roadmap</a>
</p>

> **Development preview:** building from source is recommended. Cross-platform desktop flows, complete external-client workflows and installed updates remain under verification. See the [capability ledger](docs/product/CAPABILITIES.md) for scope.

![KeelShell remote terminal, host status and SFTP workspace](assets/screenshots/workspace-macos.jpg)

<p align="center"><sub>A native macOS development build connected to an owned, isolated SSH/SFTP service. The interface evolves with development.</sub></p>

KeelShell is for developers and operators who connect to servers, inspect logs and work with remote files. Terminals, files and host status follow the active SSH session, while commands and AI suggestions show their intended destination.

Simplified Chinese is the default, with English available. Appearance follows the system by default, or can be set to Light or Dark. The application focuses on remote SSH workflows; AI is optional.

The [native workspace](docs/product/NATIVE_WORKBENCH.md) includes a connections and host-information sidebar, a separate session strip, and Files, Commands and Tunnels controls that show the current selection. Hiding the sidebar or switching the AI assistant preserves sessions and drafts.

The connection tree supports folder folding, arrow-key browsing, restored search state and a single Tab stop.
Its [scoped native record](docs/testing/records/2026-11-05-navigation-keyboard.md) preserves early successful observations,
later unresponsive keys and unsuccessful input positive controls; complete keyboard isolation remains open.
Source commit e331372 for [combined navigation, panes and Ask diagnostics](docs/testing/records/2026-11-05-workspace-integration.md) has passed CI on all three platforms.
Scoped macOS observations of navigation, themes, drafts and panes in the new combined package have passed a non-author evidence review.
Each source package retains its own acceptance scope; the ordinary character-input anomaly and full platform matrix remain open.

The [file workspace](docs/product/FILES_WORKSPACE.md) gives browsing priority with two file lists and a dedicated path row. Vertical input browses file rows; horizontal input reveals remote columns. File actions and transfer settings expand on demand; batch upload/download and the queue remain accessible, preserving drafts and review rules across switches.

Both lists support [keyboard browsing](docs/product/FILE_BROWSER_KEYBOARD.md): arrows, Shift ranges, paging, edge navigation and select all follow the visible order and scroll the cursor into view. Remote F2 followed by editing and Enter proposes a rename review; Delete proposes a deletion review. Both require separate confirmation. Local Enter only browses a folder or fills a transfer path.

[Workspace layout](docs/product/WORKSPACE_LAYOUT.md) supports bounded nested horizontal/vertical splits, pointer and keyboard ratio controls, per-pane tabs, merging, focus and explicit saving. The repaired package has [scoped native evidence](docs/testing/records/2026-11-05-native-pane-layout.md) for four controlled macOS SSH channels, retained tool selection, pointer dragging on both axes, keyboard control of all three dividers and saved-layout readback. A fresh non-author combined review and Hallmark finish have passed for the inspected subset.

Single-window startup restoration now restores the saved active window's pane layout, tab order and selection, with disconnected, unsaved and missing-connection states. Only an explicit Connect action authenticates using the current profile. Startup does not replay commands, transfers, tunnels or AI actions. Focused checks have passed; the full gate and new-package native checks are tracked in the [restoration record](docs/testing/records/2026-11-05-workspace-startup-restore.md). OS window positioning, multiple native windows, compact OS geometry and the complete platform matrix remain open. Commit, push and exact CI outcomes are recorded separately.

The tunnel panel provides an explicit local configuration reload to recover rule management after a conflict. Drafts, live SSH and running tunnels are retained, while old reviews expire. Failed reads keep writes blocked and allow a retry after repair. Engineering and native acceptance are tracked in the [reload record](docs/testing/records/2026-11-16-tunnel-configuration-reload.md).

## Features

| Workflow | Capabilities |
| --- | --- |
| **Connections** | One-time quick connections, folders, tags, favorites, recent connections and trash; reviewed bulk organization, import/export and encrypted profile sync; password, private key, SSH Agent and keyboard-interactive authentication; jump hosts and SOCKS5 / HTTP CONNECT upstream proxies |
| **Remote terminals** | Session and per-pane tabs, nested splits, explicit layout saving and single-window startup restoration, ANSI/VT terminal, scrollback search, selection, paste and CJK input; manual reconnection in the original tab and optional bounded automatic reconnection |
| **Remote files** | SFTP browsing, file and recursive directory transfers, pause and content-verified resumption; reviewed ZIP/tar.gz packed uploads, server packing and downloaded extraction; permissions, text editing, three-way merging with individual conflict choices and strict patch drafts; folder comparison, content verification, bidirectional merging and individually reviewed directory mirrors |
| **Commands and tasks** | Session history, snippets, explicit parameters, remote command/path completion; per-target batch commands, dependency workflows, finite schedules and read-only task history |
| **Monitoring and networking** | Linux host status and per-device disk I/O, macOS read-only resources and process listing; [Windows read-only monitoring implementation and acceptance boundaries](docs/product/WINDOWS_MONITORING.md); [per-function capabilities, unknown values and explicit rechecks](docs/product/MONITOR_CAPABILITIES.md); Linux TCP/UDP, macOS TCP listeners and bound UDP endpoints visible to the current account, and remote DNS / TLS / HTTP(S) HEAD diagnostics; an explicitly reviewed, bounded [ICMP ping candidate](docs/product/ICMP_DIAGNOSTICS.md); local/remote TCP forwarding and loopback SOCKS5 tunnels; [reviewed named-rule creation, editing, deletion and stopping](docs/product/NAMED_TUNNEL_RULE_MANAGEMENT.md); [user-managed SSH relays and reviewed path comparisons](docs/product/SSH_RELAY.md), with network conditions and native acceptance recorded separately |
| **AI assistance** | Named model API, Codex CLI and Claude Code profiles, model discovery and connection checks, explicit context selection, API body or CLI input review, streaming replies and cancellation, diagnostic suggestions and a bounded Agent workflow reviewed each round. Save local knowledge with its sources, search and categorize entries, review edits and delete multiple entries together |
| **External MCP** | External agents read explicitly granted session information, terminal fragments, SFTP and monitoring; commands and file changes are proposed for review and execution in the desktop app |
| **Configuration recovery** | Up to eight local metadata snapshots rotated before saves; replacement previews, explicit confirmation, preserved originals and rejection of concurrent changes; credential stores stay independent |
| **Themes and appearance** | Built-in Frost, Graphite and Lavender families, each with Light/Dark/System modes; persisted selection preserves live sessions and drafts; [theme guide](docs/product/THEME_PREFERENCES.md) |
| **About and updates** | Project link, version and bundled changelog; daily background checks with off/weekly settings, optional SHA-256 verified downloads and confirmed installation/restart |

Canceling a transfer or mirror retains completed operations; disconnection does not replay commands, transfers or tasks. Directory comparison/sync has explicit size, type and path limits. Protocol diagnostics require remote POSIX / Python 3.8+. See the [file workspace](docs/product/FILES_WORKSPACE.md), [directory mirrors](docs/product/DIRECTORY_MIRROR.md), [remote protocol diagnostics](docs/product/REMOTE_PROTOCOL_DIAGNOSTICS.md) and [capability ledger](docs/product/CAPABILITIES.md) for workflows and boundaries.

The ICMP candidate admits only remote Linux iputils 20240117. Utility-reported attempts and unanswered counts establish neither successful sends nor exclusively network loss. The exact production Python command passed owned OpenSSH CLI probes against real Linux IPv4/IPv6 loopback targets. Rust transport/parser, review UI, external routing and native acceptance remain open; see the [diagnostic integration record](docs/testing/records/2026-11-06-reviewed-diagnostics-integration.md).

The [multi-selection and reviewed batch-transfer workflow](docs/product/FILE_BROWSER_BATCH_TRANSFERS.md) integrates selection, complete per-target previews and the transfer queue. Drag-and-drop upload has a controlled GPUI event path; native file-manager drag-and-drop retains separate acceptance gaps. See [HANDOFF](docs/HANDOFF.md) for current evidence and next steps.

[Client-side archive transfers](docs/product/ARCHIVE_TRANSFERS.md) pack selected local files and folders into ZIP/tar.gz uploads, or download and extract one remote archive into a new local folder. Every member, path and size is reviewed before confirmation, sources are revalidated and existing targets are preserved. Format and size limits apply. macOS/Linux use directory handles for safe publication; Windows now integrates component-relative handles, private permissions and no-replace publication. Windows native filesystem and desktop workflows remain unverified. Platform-specific results are tracked in the [local backend record](docs/testing/records/2026-11-15-windows-local-backend.md); initial real OpenSSH interoperability is in the [archive test record](docs/testing/records/2026-11-15-reviewed-archive-transfer.md).

[Server archives](docs/product/SERVER_ARCHIVES.md) pack sibling remote selections into a new ZIP/tar.gz. Confirm the complete read-only inspection command first, then separately review every member, digest, packing command and exact standard input. Completion requires full readback verification; download or extraction is a separate choice. The remote host needs macOS/Linux, Python 3.8+ and verifiable private permissions. Existing targets are preserved and unknown results remain isolated without automatic retry. Engineering, review and native acceptance scopes are tracked separately in the [server archive record](docs/testing/records/2026-11-15-server-archive-integration.md).

[Terminal Zmodem](docs/product/ZMODEM.md) handles `rz` / `sz` on the existing SSH PTY. Uploads require review of complete paths, sizes and digests; each download requires its own new destination and confirmation. Ordinary input is blocked during the exchange, existing local targets are preserved, and verified file saves remain distinct from batch handshake completion. Receive cleanup waits for a bounded interval after confirmed output of the final reply and reports missing `OO` as an unconfirmed handshake; exact input handoff permits new input on the same shell. Strict completion still requires actual `OO`. Windows now integrates safe local file handling and file selection; native execution remains unverified, as tracked in the [local backend record](docs/testing/records/2026-11-15-windows-local-backend.md). Direct-TTY strict handshake compatibility and native interactions on all platforms retain separate acceptance gaps; see the [test record](docs/testing/records/2026-11-15-bounded-zmodem-farewell.md).

[Server archive tool inspection](docs/product/ARCHIVE_TOOL_INSPECTION.md) reviews the complete fixed command before observing PATH resolution for seven tool names in the current SSH environment. A discovered path does not verify a version, feature or interoperability. tar.gz gains a [bounded PAX subset](docs/adr/0134-bounded-pax-archive-metadata.md) while retaining checks on ordinary and effective paths and the complete raw size. Both increments passed the combined engineering gate, real OpenSSH interoperability and independent source review. Native platform interactions remain open; see the [integration record](docs/testing/records/2026-11-15-archive-tools-pax-integration.md).

[Tool versions and stream checks](docs/product/ARCHIVE_TOOL_INSPECTION.md#versions-and-stream-checks) use a separate approval to run seven fixed version invocations and tiny in-memory tar, gzip and Python archive samples. They create no files, read no user archives and never start Zmodem. zip, unzip, rz and sz functional checks remain explicitly untested; version text and passing samples authorize no subsequent transfer. The engineering gate, real OpenSSH, Linux helper checks and scoped nonauthor reviews passed; this batch's native desktop acceptance remains open. See the [batch record](docs/testing/records/2026-11-15-archive-tool-validation.md).

The [local knowledge library](docs/product/AI_KNOWLEDGE_LIBRARY.md) organizes explicitly reviewed terminal summaries. Editing and deletion require preview and confirmation. [Reviewed batch deletion](docs/product/KNOWLEDGE_BULK_MANAGEMENT.md) selects up to 32 entries, includes hidden selections in the full review, writes nothing on cancel and persists once on confirmation. Management selection stays independent of [Ask attachments](docs/product/AI_KNOWLEDGE_CONTEXT.md). Sending still requires historical-source and complete-request review; starting a save immediately revokes affected old reviews. Engineering and new-package native results are tracked in the [integration record](docs/testing/records/2026-11-06-resource-knowledge-integration.md).

[Host resource trends](docs/product/HOST_RESOURCE_TRENDS.md) reuse Linux sampling on the current authenticated session to show up to 60 CPU and memory samples from the last five minutes. Unknown values are not zeros; pauses, errors and counter anomalies break the series. Drawing and theme changes add no remote commands. History stays in that session's memory; real sampling and native platform coverage have separate acceptance in the integration record.

[Per-function monitoring capabilities](docs/product/MONITOR_CAPABILITIES.md) preserve valid resources when filesystem, process or listener tools are unavailable, with reasons, actual check ages and an explicit recheck. [Knowledge categories](docs/product/KNOWLEDGE_CATEGORIES.md) provide all, uncategorized and category counts with intersecting text filters; category changes require review, and labels remain local. Combined engineering and same-package native progress for both additions are recorded in the [acceptance record](docs/testing/records/2026-11-06-monitor-knowledge-categories.md).

[Text-format preservation](docs/product/REMOTE_TEXT_FORMAT.md) retains one leading UTF-8 BOM and the original uniform LF/CRLF policy; mixed or CR-only drafts stay verbatim. Review and complete target readback compare exact bytes without forcing a final newline. Incompatible format changes require a new read and review. The new package has scoped macOS observations of BOM/CRLF cancel and confirmed saving; see the [format record](docs/testing/records/2026-11-06-editor-format.md) for full scope.

[Explicit read encodings](docs/product/REMOTE_TEXT_FORMAT.md) add GBK, GB18030,
Big5, Shift_JIS and Windows-1252. The choice affects the next open; the current
document retains its save format. Reads and saves require exact lossless round
trips, rejecting unmappable characters and silent best-fit substitutions before
writing. Original byte backups, complete target readback and dirty-draft reread
approval remain. Engineering, real OpenSSH, independent review and native scopes
are tracked in the [batch record](docs/testing/records/2026-11-15-legacy-editor-encodings.md).

The remote draft area supports macOS `Cmd+S` / `Cmd+F` and Windows/Linux
`Ctrl+S` / `Ctrl+F`. Save opens the complete review and still needs separate
confirmation; Find focuses search within the local draft. Terminal and other
inputs retain their own shortcuts. UTF-16 save reviews describe final LF/CR
characters. Engineering, native keys and complete byte readback have separate
scope in the [batch record](docs/testing/records/2026-11-16-editor-keyboard-native.md).

Reviewed saves completely reread and compare the original backup before replacing
the target. A failed backup check retains the draft and old baseline and states
that this target replacement has not started. Failed readback after target
publication has a separate message; hover the compact status for full details.
Design, engineering and native boundaries are in the
[backup verification record](docs/testing/records/2026-11-17-editor-backup-readback.md).

[Reviewed traceroute](docs/product/TRACEROUTE_DIAGNOSTICS.md) exposes explicit UDP/ICMP, IPv4/IPv6 and bounded probe options with complete target and command review. Missing hops and stars remain unknown. The same package's real SSH UI returned one-hop replies for UDP loopback in both IP families. Scoped native coverage, incomplete merge acceptance and the footer-action accessibility issue are tracked in the [native record](docs/testing/records/2026-11-06-editor-traceroute-native.md); engineering evidence is in the [combined record](docs/testing/records/2026-11-06-editor-traceroute-integration.md).

Text merging and patches first produce a local draft. Saving remotely requires complete review and a fresh baseline check. File reviews can expand while keeping confirmation and cancellation visible; drafts and patch inputs have explicit editing controls. See [review and editing](docs/product/FILE_REVIEW_AND_FOCUS.md) and the [text merge guide](docs/product/TEXT_CONFLICT_MERGE.md). Two macOS draft/save sequences against an owned SSH/SFTP fixture completed with full-content readback; complete UI and cross-platform acceptance remain open in the [limited native record](docs/testing/records/2026-10-07-text-merge-patch-native.md).

Use [configuration backup and recovery](docs/product/CONFIGURATION_RECOVERY.md) when metadata is damaged or a rollback is needed. Recovery replaces metadata without replaying sessions, commands, transfers or external grants. Engineering and native acceptance of the current combination are tracked in the [integration record](docs/testing/records/2026-10-08-configuration-recovery-main-integration.md).

## AI assistance and external MCP

**To use AI inside KeelShell**, choose a profile and the context you want to share, then verify the destination. For a model API, review the full JSON body. For a local CLI, review its standard input, final line feed and launch settings. The fixed Codex instructions appear separately. The CLI builds its own network request and may add instructions, paths and metadata. Confirm each round before sending. Chat Completions, Responses and Anthropic Messages support streaming previews, [headers and proxies](docs/product/AI_REQUEST_OPTIONS.md), and [reasoning and sampling options](docs/product/AI_INFERENCE.md). You can read the reply as it arrives or cancel the request. Review opens only after KeelShell validates the complete reply. Each command stays bound to the original SSH target and requires your confirmation before execution.

[Codex CLI and Claude Code](docs/product/LOCAL_AGENTS.md) use explicit API credentials. Each request runs in an isolated login environment with CLI tools disabled. The working directory is isolated by default. You can also select and review an absolute path. Cancelling revokes review immediately. KeelShell reports local cleanup separately. Both CLIs passed [loopback and live gateway checks](docs/testing/records/2026-12-27-local-agent-acceptance.md) for replies and cancellation on macOS and Linux. The same record tracks native Windows execution and the scope of desktop testing for each platform.

Developers can [test the installed clients against a local fixture](docs/testing/INSTALLED_CLI.md) for normal replies, cancellation after the first text or before response headers, and authentication rejection. The fixture uses synthetic inputs and requires no personal login.

In the [Agent workflow](docs/product/REVIEWED_AGENT.md), you send each round, review each remote command, file read or existing-file replacement, and confirm the result before preparing the next round. Stopping the run or losing its original SSH session ends the workflow. An operation already sent can have an unknown outcome.

**Let external agents use KeelShell**

KeelShell provides an MCP server. Its stdio companion connects to the running desktop application. You select the SSH sessions, tools, terminal fragments and directories an agent may access. The panel shows your draft and active grants separately. After capturing another fragment, check the IDs to see which one the client can still read. The preview flags escaped text. A client with permission to read that fragment receives the original text.

Agents can read granted information or propose commands and complete replacements of existing UTF-8 files. During review, you can distinguish control characters from literal escape sequences and check how the original and replacement files end. Only the desktop user can approve a proposal. If the server does not advertise the required atomic rename capability, the panel tells you the replacement sent no writes. If the outcome is unknown, check the remote file independently. The [external MCP guide](docs/product/EXTERNAL_MCP.md) covers configuration and all eight tools.

The two entry points have separate configuration. SSH and AI credentials are temporary by default; explicit persistence uses a vault encrypted with a master password. Profile exports exclude local credentials and host-trust records. See [AI design plan](docs/product/DESIGN_AND_AGENT_PLAN.md) and the [connection library](docs/product/CONNECTION_LIBRARY.md).

<details>
<summary>View AI settings</summary>

![KeelShell provider settings, model discovery and connection testing](assets/screenshots/ai-settings-macos.jpg)

The screenshot uses a local mock service and contains no real provider credentials.

</details>

## Getting started

Install Rustup, Python 3.11+ and the [platform build dependencies](.github/actions/setup-build/action.yml). The project does not pin a Rust toolchain; use a currently supported version supplied by your development environment. Build both the application and its MCP companion.

```sh
git clone https://github.com/cyruss648/keelshell.git
cd keelshell
cargo build -p keelshell-app -p keelshell-mcp --locked
cargo run -p keelshell-app --locked
```

If you use [mise](https://mise.jdx.dev/), run a repository task such as `mise run check`.

1. Fill in **Quick connect** on the home screen with a host, port and username to start a one-time SSH session. Choose **Save as connection…** when you want to reuse it.
2. Verify the server fingerprint against a trusted source and authenticate. A changed saved fingerprint blocks the connection until reviewed.
3. Use the remote terminal and file panel. Linux/macOS hosts provide monitoring according to their available capabilities; configure an AI provider/model when needed.

Copy an existing OpenSSH configuration and use **Import SSH config** to review supported exact Host and jump-host entries. Import does not execute commands from the configuration.

## Platforms and releases

| Platform | Targets | Package layout |
| --- | --- | --- |
| macOS 15+ | Apple Silicon / Intel | ZIP containing the `.app` |
| Windows | ARM64 / x64 | ZIP containing GUI / MCP EXEs and resources |
| Linux | ARM64 / x64; Ubuntu 24.04 baseline | `.tar.gz` containing binaries and desktop resources |

The tag-triggered release workflow defines six build targets. Successful tagged builds publish packages and checksums to [GitHub Releases](https://github.com/cyruss648/keelshell/releases). Actual builds, desktop workflows and installed updates are recorded separately; a configured workflow does not establish acceptance.

**About / updates** reads the changelog, checks versions and verifies downloads. Background policy defaults to daily checks with downloads off; off/weekly cadence and optional downloads are saved explicitly. Installation and restart require confirmation; see [Update policy](docs/product/AUTOMATIC_UPDATES.md). Platform signing, notarization and native update installation remain open; see [Releasing](docs/RELEASING.md).

## Documentation and contributing

| Content | Start here |
| --- | --- |
| Implemented capabilities, limits and plans | [Capability ledger](docs/product/CAPABILITIES.md) · [Roadmap](docs/ROADMAP.md) |
| Workflows and design decisions | [Documentation](docs/README.md) · [Product design](docs/product/PRODUCT.md) · [ADRs](docs/adr/) |
| Repository structure, local development and checks | [Contributing](CONTRIBUTING.md) |
| Behavior tests and platform evidence | [Testing strategy](docs/testing/STRATEGY.md) · [Test index](docs/testing/README.md) |
| Local Ask failure observations and known limits | [Bounded diagnostic design](docs/adr/0102-local-ask-scratch-diagnostics.md) |
| CI capacity revision and validation status | [ADR 0103](docs/adr/0103-ci-storage-capacity.md) · [Capacity record](docs/testing/records/2026-11-05-ci-storage-capacity.md) |

Use [Issues](https://github.com/cyruss648/keelshell/issues) to report bugs, share feedback and propose improvements. Reproduction steps, anonymized profiles and platform details help diagnosis. Start with the contributing guide for code and documentation changes.

KeelShell is built on [Rust](https://www.rust-lang.org/), [GPUI Kit](https://gpui-kit.com/), [Alacritty](https://github.com/alacritty/alacritty), [russh](https://github.com/Eugeny/russh) and other open-source projects. Thanks to their contributors.
