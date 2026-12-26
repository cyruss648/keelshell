# Capability ledger

## 2026-12-27 · Streaming replies and installed local agents

Chat Completions, Responses and Anthropic Messages passed live gateway checks
for ordinary JSON, strict server-sent events and six negative cases per protocol.
The assistant shows provisional text while keeping command and Agent actions
locked until it validates the complete reply.

On macOS arm64 and in a Linux aarch64 VM, Codex CLI 0.180.0 and Claude Code
2.1.358 completed real gateway requests and cancelled after the first text.
Controlled loopback tests separately verified login isolation, both directory
modes, peer disconnect and local cleanup. Windows x64 and ARM64 passed
cross-compilation and link checks. Native Windows execution, full desktop
coverage and external MCP client acceptance remain open.
See the [installation and gateway record](../testing/records/2026-12-27-local-agent-acceptance.md).

## 2026-11-17: external client templates and retained unknown outcomes

The external MCP panel now offers separate Codex CLI / Claude Code configuration
templates referencing temporary environment values. Templates contain no live
capability values; the sensitive current launch settings remain a separate
explicit clipboard action. Ordinary history cleanup preserves pending, running
and unknown actions. An exact-action desktop acknowledgement can release that
proposal's window-close hold after the user independently checks the remote
state, while retaining OutcomeUnknown, its immutable content and all separate
mutation/quarantine restrictions.

The revised MCP headless suite passed 37 tests, and the template library suite
passed 13. An independent Python TOML/JSON parser checked actual compiled
production output: 41 exact TOML cases, 40 exact JSON cases and one rejected
Claude literal-expansion path. Initial compilation and first-proposal geometry
failures remain recorded. A new non-author approved the frozen SOURCE + FUNCTION
scope with zero P0-P3 findings and independently executed 62 prebuilt tests.
The final gate passed 3,455 ordinary Rust tests and 15 rustdoc tests; Python main
ran 526 tests with three skips. All 96 ordinary inventories and binary digests
match, and the 777 engineering inputs remain unchanged. Source `f910e001` is
pushed with matching local/tracking/remote SHAs and exact Git-bound originals.
The first native attempt was locked with zero actions/screenshots; the subsequent
new normal package produced 11 real JPEG/AX pairs in one isolated empty-library
window, including each recommended theme in Chinese and English. The original
owned process exited zero and was reaped. Copy-template/current-launch/grant/
history buttons remained disabled without an active grant, so native copy success
and the unknown-action flow are not established. Installed-client loading and full vendor business workflows remain
open. See [client setup](EXTERNAL_MCP.md), [unknown history](MCP_ACTION_HISTORY.md)
and the [exact batch record](../testing/records/2026-11-17-mcp-client-history.md).
The new non-author visually inspected all 11 originals, approved only that visible
subset with zero P0-P3 findings, and was closed. Independent evidence checks
passed 347 cases plus 13 report-readback checks; no product or GUI was rerun.

## 2026-11-17: original transport lifetime for local forwarding

Local forwarding now rejects Closing/Closed connections before, during and after
bind, observes its original SSH state directly and releases its own listener and
streams without an app poller. A newly authenticated connection requires a new
explicit start; a retained old owner cannot take over or close its replacement.
Sixteen library regressions and six actual Darwin OpenSSH forwarding checks have
passed. The OpenSSH cases also cover local/remote sibling streams already active
before a stop and SOCKS stop. A first independent P2 exposed the weaker sibling
assertion; its report is retained, the tests are strengthened and a new non-author
has approved r2 with zero P0-P3 findings. Independent Python checks passed 45
cases; the 16 Rust cases were independently rerun from the parent's exact
precompiled binary, without an independent rebuild. The frozen r2 engineering
gate passed 3,435 ordinary Rust tests, 14 rustdoc tests and the 526-case main
Python run with three skips. All 95 ordinary suites match their exact compiled
inventories and binary digests remain unchanged. The initial test-helper Clippy
failure is retained. Source `cdf1e171f2f9b179f09db230f4739696d02fe80d` is
pushed with matching local, tracking and remote SHAs; 769 inputs and 478 archived
members match exact Git blobs. Quality `44020265369` is now completed/success
on Windows, Ubuntu and macOS: respectively 3,422 / 3,428 / 3,435 ordinary Rust
passes, zero failures and 14 rustdoc passes each. Both Windows monitor workflows
are completed/success; all seven raw ZIPs and 172 members are retained with four
matching artifact digests. The API isolated-SSH job remains skipped and neither
Windows artifact establishes native GUI acceptance. See the
[lifecycle record](../testing/records/2026-11-17-tunnel-transport-lifetime.md).
Windows real OpenSSH forwarding, native desktop and release acceptance remain open.
An independent non-author approved only these old CI originals after 13,543
offline checks. P0/P1/P2 were zero; one historical checksum-coverage P3 is
explicitly corrected by the complete outer manifest and explanation, with zero
open findings. The reviewer is closed; no local product tests or GUI were rerun.

## 2026-11-17: scoped native English toolbar observation

The normal macOS arm64 package at `5d2df2f` was run with a new isolated data
directory. All production Rust/Cargo files are unchanged through `660e90d6`.
Ten original AX/JPEG pairs cover one empty-library window, including English
Frost Light, Graphite Dark and Lavender Light. Right-side settings and language
controls are visible and consistent. A new non-author visually reviewed all
ten originals, approved only the observed subset with zero new P0-P3 findings,
and was closed. The original owned app exited zero and was reaped.
Compact geometry was not established; the old P2's connection/size remainder,
full native matrix, keyboard/IME and assistive technology remain open. See
[the native evidence](../testing/records/2026-11-17-native-toolbar-evidence/README.md).

## 2026-11-17: isolated real Windows OpenSSH acceptance gate

An opt-in native Rust integration test now uses the public SSH and monitor APIs
against an owned loopback OpenSSH server. The Python gate pins the generated
host identity, preserves the default shell, compares independent Win32 readings,
and requires original collector processes to finish naturally before server
cleanup. Private keys and client configuration stay outside uploaded evidence.

Two independent source reviewers approved the bounded change with zero confirmed
findings. The final local 765-input gate passed: ordinary Rust3407/0/60 ignored,
14 rustdoc; Python493 run with3 skipped. The new native SSH test is explicitly
ignored in that ordinary gate. The first real Windows run failed its census /
cleanup gate; that failure and the unknown first bad subcondition remain.
The four-file bounded-settle/argv0 repair was independently approved with 49
checks passing, then passed its final 765-input full gate: ordinary Rust3407/0/60
ignored,14 rustdoc; Python501 run/3 skipped. Repair source `660e90d6` was pushed.
Exact real OpenSSH runs43997403565 and43998970900 both completed successfully,
as did direct API43997403484. Exact Quality43997403533 passed on Windows,
macOS and Ubuntu: ordinary Rust3394/3407/3400 passed, zero failed,
58/60/61 ignored;14 rustdoc each; Python501 run with38/3/3 skipped.
macOS and Linux OpenSSH interoperability each passed18 tests.
A new non-author approved the two SSH/API original bundles with4018 offline
checks and zero P0-P3 findings, then was closed; this review excludes Quality.
The510-member [CI archive](../testing/records/2026-11-17-windows-openssh-monitor-evidence/ci-completion/README.md)
and765 exact Git inputs pass offline verification without test replay.
Native desktop and release acceptance remain open. See
[the batch record](../testing/records/2026-11-17-windows-openssh-monitor.md) and
[ADR0157](../adr/0157-windows-openssh-monitor-acceptance.md).

## 2026-11-17: remote Windows read-only monitoring

The session transport independently confirms the platform before routing fixed
Windows PowerShell 5.1 collectors. Resources, ready fixed-volume capacity,
process names and working sets, and account-visible TCP listeners / UDP
endpoints use strict, bounded JSON frames and independent capability caches.
CPU provider percentages remain distinct from Unix cumulative counters; absent
metrics stay unknown. The GPUI views preserve all three registered theme
families, both languages and cached pagination. MCP exposes only approved,
aged cached values and never initiates collection from a context read.

Windows routes do not authorize Linux probes, process inspection or termination.
Revocation is checked again after SSH channel admission, before sending exec.
The independent Windows lab inventories stable interfaces and volumes itself;
missing stable resources fail, while changing or incomplete identities remain
HOLD. Legal complete empty frames remain supported.

Focused Rust / GPUI checks, real Darwin OpenSSH 15/0/0 and Linux recovery 2/0/0
have passed within their documented scopes. The author lab suite ran111 tests,
with108 passed and3 skipped;
both non-author reviews approved their stated scope with zero remaining
P0-P3 findings. The final 758-input full gate passed: ordinary Rust 3407/0/59
ignored, app 1398/0/2, 14 rustdoc, Python 405 run / 2 skipped. Independent
compiled inventories match all 1400 app, 408 session and 10 routing results. The normal macOS arm64 package passed structure / minimum-system
inspection, without a GUI launch. Actual Windows API / capture replay, real
Windows OpenSSH, native desktop and release remain separate acceptance lanes.
The exact source `5d2df2f` was pushed and its Windows Server2025 AMD64 workflow
completed successfully: real collectors, independent Win32 comparison, five
original PowerShell object terminal proofs and authenticated capture replay.
Real Windows SSH was UNRUN/HOLD at that baseline; the later isolated gate is
tracked in the preceding section. Exact Quality43972364934 completed
successfully on Windows/macOS/Ubuntu: ordinary Rust3394/3407/3400 passed,
zero failed,57/59/60 ignored;14 rustdoc each. The Windows lab actually ran
111 tests:108 passed and3 skipped. A new non-author API-evidence review
approved102 offline assertions with zero P0-P3 findings and no test replay.
The raw artifact digest matches GitHub;91 archived CI members and758 exact
Git inputs passed the [offline verifier](../testing/records/2026-11-17-windows-read-only-monitor-evidence/ci-completion/README.md).
Native desktop and release acceptance remain open.
See [Windows monitoring](WINDOWS_MONITORING.md), [ADR 0156](../adr/0156-windows-read-only-monitor.md)
and the [exact test record](../testing/records/2026-11-17-windows-read-only-monitor.md).

## 2026-11-17: remote macOS UDP endpoints and socket pages

The port collector now reads TCP LISTEN and UDP sockets with an assigned local
port through the remote system lsof. Darwin UDP has no reported kernel state:
`BOUND` and `PEER` describe a bound address or specified peer, without claiming
handshakes, reachability or service health. Complete unbound `*:*` objects are
validated and omitted; malformed, partial or warning-bearing output still fails
closed. Connected TCP clients remain excluded, and no Darwin active probe or
process action is enabled.

All collected entries are reachable through cached twelve-row pages, with page
clamping after refresh. Protocol/state, endpoint and process use shared theme
tokens and bilingual full accessibility labels. Theme, language and page changes
do not perform SSH collection. The new 15 session and three app tests passed
focused checks; real Darwin OpenSSH passed 15/0/0, including six new UDP cases.
The final 729-input full gate passed with ordinary Rust 3325/0/58 ignored,
app 1375/0/2, 14 doctests, Python discovery 293/two skipped and a separate
30-test helper. The actual gate app's 1377-name inventory and session's
358-name inventory match execution, including all 18 new default tests.
Two independent nonauthor reviews approved with zero P0–P3; the functional
review independently ran 69/0/0 using private copies of parent prebuilt tests,
without independent compilation or shared target access.
Online dependency freshness remains unknown after bounded official-request
failures; manifests and lockfile are unchanged. Native desktop and release
acceptance remain open. Earlier TCP-only entries describe their historical batch.
See [ADR 0154](../adr/0154-darwin-udp-sockets.md) and the
[batch record](../testing/records/2026-11-17-darwin-udp-sockets.md).

## 2026-11-17: complete editor backup verification

Reviewed editor saves now keep the backup mutation scope through full checked
readback of the original raw bytes, known size, regular private mode, metadata,
EOF and readonly CLOSE. Target replacement starts only after that verification;
the original target review and complete post-publication target readback remain.
Failed backup verification has a separate non-retryable result and bilingual
status from failed readback after target publication. Drafts, the old baseline,
surviving backups and UNKNOWN isolation are retained.

Compact status messages expose full live text through a themed hoverable native
tooltip and accessibility label, with bounded scrolling and live language changes.
The 727-input batch passed its host full gate: ordinary Rust 3307/0/52 ignored,
app 1372/0/2, 14 doctests, Python discovery 293/two skipped and a separate
30-test archive helper. All 1374 app inventory names matched execution; the new
30 session and five app tests passed. Standard OpenSSH passed 18/0/0, separately
from its default ignored suite. Independent source and parent-prebuilt functional
follow-ups approved with no P0–P3; the latter independently ran 88/0/0 editor
tests without recompiling. Initial failures and REQUEST_CHANGES remain recorded.
Normal macOS GUI/MCP build and package structure passed; native desktop,
exact-source three-platform CI and release acceptance remain separate.
Historical backup-ACK limitations below describe their original scopes. See
[ADR 0153](../adr/0153-editor-backup-readback.md) and the
[batch record](../testing/records/2026-11-17-editor-backup-readback.md).

Source `f810f674c57b2c25dac5b987d77bf38656e3af56` was pushed and its exact
Git inputs and normal macOS package provenance verified. Its Windows CI found a
missing exhaustive match arm in a Windows-only test diagnostic helper, before
session inventory or the full gate could run. A one-line follow-up adds the fixed
variant label; all 726 other engineering inputs remain equal. The scoped host
gate passed with 343 session inventory names matching 339 passed/four ignored,
including all 30 new backup tests. A new independent static review approved the
one-line fix with no P0–P3 and zero independent compilation/test runs.
The follow-up was pushed as `a1a97b3b2ee0f0ccf91ea53ca96623aa8867fe8d` and
passed the actual Windows session backend preflight in Quality43934041540.
All three full quality jobs subsequently completed successfully: Windows,
macOS and Ubuntu ordinary Rust totals are 3294/0/50 ignored, 3307/0/52 and
3300/0/53; app totals are 1361/0/2, 1372/0/2 and 1373/0/2, with 14 doctests
each. Python ran 293 tests, skipping 34/two/two respectively.
The [27-member CI completion](../testing/records/2026-11-17-editor-backup-readback-evidence/ci-completion/README.md)
preserves exact logs and the 727-input Git binding without replaying tests.
The old run ended cancelled, retaining the Windows compile failure and cancelled
macOS/Ubuntu jobs. The earlier full host result is not relabelled as a new full run.

## 2026-11-17: remote macOS TCP listeners

The existing port control can read account-visible TCP LISTEN sockets using the
remote system's `/usr/sbin/lsof`, independently of Python resource collection.
IPv4, IPv6, wildcard and IPv4-mapped display forms are parsed with bounded,
strict fields and complete platform/status/end framing. Missing frames,
diagnostics and failed tools cannot become an available empty list.
UDP, active TCP probes, process identity checks and termination remain unavailable
on Darwin. Three themes and both languages share existing semantic controls.

The 724-input final batch passed its host full gate: ordinary Rust
3272/0/51 ignored, app 1367/0/2, 14 doctests and Python discovery 293/two skipped;
the separate archive helper ran 30 tests. All 1369 app inventory names matched
execution and all 26 new default names passed. Real Darwin OpenSSH passed 9/0/0;
Linux Podman capability recovery passed 2/0/0. Its source-SHA argument names the
base HEAD; a separate freeze/binary binding identifies the actual working diff.
Independent source and prebuilt functional reviews approved with no P0–P3.
Initial failures remain recorded. Normal macOS GUI/MCP build and package
structure checks passed; no desktop launch, installation or release is signed off.
See the [listener record](../testing/records/2026-11-17-darwin-tcp-listeners.md).

Exact source `bd198a8ef2578ea9b96e0a603cd705bb2eadca13` subsequently completed
Quality `43916079699` successfully on all three platforms. Windows/macOS/Ubuntu
ordinary Rust counts are 3259/0/49, 3272/0/51 and 3265/0/52; app counts are
1356/0/2, 1367/0/2 and 1368/0/2, with 14 doctests each. Python ran 293 tests
with 34/two/two skipped, and macOS/Ubuntu OpenSSH steps succeeded.
The [31-member terminal record](../testing/records/2026-11-17-darwin-tcp-listeners-evidence/ci-completion/README.md)
rederives the exact results and preserves original in-progress snapshots.
That sign-off does not cover the later editor working diff or native desktop.

## 2026-11-16: tunnel configuration reload and completed source CI

The tunnel panel has an explicit configuration reload action, with background
reads, preserved drafts and active owners, cross-panel busy admission and stale
completion protection. Source `6f28f5c424752a221746fbfb621e319c20ff38b9` is pushed.
Exact Quality `43901863960` completed successfully on Windows, macOS and Ubuntu;
their ordinary Rust passed/failed/ignored counts are 3233/0/46, 3246/0/48 and
3239/0/49, app counts are 1351/0/2, 1362/0/2 and 1363/0/2, with 14 doctests each.
Python ran 293 cases on each, skipping 34 on Windows and two on the others.
macOS/Ubuntu OpenSSH checks succeeded; that step was skipped on Windows.
The 25-member completion archive binds the exact 721 historical inputs without
replaying tests. CI app has declared/unique result equality, without an independent
`--list`. Native desktop and release scope remain open. See the
[reload record](../testing/records/2026-11-16-tunnel-configuration-reload.md)
and [CI completion](../testing/records/2026-11-16-tunnel-configuration-reload-evidence/ci-completion/README.md).

## 2026-11-16: process-fixture publication barrier and exact CI follow-up

Source `ee3ad7320e90f40c9d777c500543cc6e909d0484` is pushed with matching
local, tracking and remote SHAs. Only the Python process-test fixture changed;
the other 718 engineering inputs, all Rust and production behavior are unchanged.
Observers now require the writer's completed-publication marker before reading
the identity record; post-publication read errors still fail closed.
The focused suite ran 72 cases/two skipped; host discovery ran 293/two skipped.
Two controlled counterexamples failed as expected, and independent review
approved with no P0–P3 and a separate 72-case/two-skipped run. No unchanged full
Rust suites were repeated or relabelled as new-input full-gate acceptance.

Exact Quality `43880245383` completed with success on Windows, macOS and Ubuntu;
macOS/Ubuntu real OpenSSH checks also succeeded. Ordinary Rust passed/failed/ignored
counts are 3212/0/46, 3225/0/48 and 3218/0/49 respectively, with 14 doctests each.
App counts are 1330/0/2, 1341/0/2 and 1342/0/2. Python discovery ran 293 cases on
each platform, skipping 34 on Windows and two on each other platform.
All seven actual Windows tree controls retained original handles, identity-before-ACK,
exit7 and complete cleanup. The native nested Job barrier retained both original LIVE
objects across admission closure, rejected late process creation and settled with both
original objects TERMINAL, controller exit zero and drained pipes.
The exclusive-file case is covered by full discovery; no separate per-case verbose
receipt is claimed. The 36-member completion seal rederives all counts and binds the
exact source; no tests were replayed for that verification.
The prior `95813a7` run completed with the recorded Windows Python failure;
macOS/Ubuntu full gates and real OpenSSH succeeded, with ordinary Rust
3225/0/48 and 3218/0/49, plus 14 doctests each. CI app counts are declared runs
matched to unique results, not an independent compiled `--list` inventory.
The new arm64 macOS package passed structural checks only; native launch,
desktop checks, installation, signing and notarization are not signed off.
See the [fixture record](../testing/records/2026-11-16-windows-fixture-publication.md),
the [current completion](../testing/records/2026-11-16-windows-fixture-publication-evidence/ci-completion/README.md)
and [prior CI completion](../testing/records/2026-11-16-windows-zmodem-test-contract-evidence/ci-completion/README.md).

## 2026-11-16: Windows Zmodem rename test contract

Quality `43867112056` completed with failure at exact source
`01f6f6bd8272303fe049bc7b52976afefdb44c37`. Windows passed filesystem
70/0/0 and core archive 41/0/0, then session library finished 327/2/3.
All 332 compiled names matched execution; Zmodem accounted for 41/2/2
across 45 names. Both failures reported PermissionDenied/OS 5; the empty-parent
replacement/refusal case passed. The full Windows gate did not run.
macOS/Ubuntu complete gates and real OpenSSH passed, with app 1341/0/2
and 1342/0/2. Both core archive targets passed 41/0/0, including the new
metadata case. An r2 derived summary fixes an inline-header parsing error;
original logs and r1 summaries remain, with no test rerun.

The new tests-only candidate accurately checks blocked ancestor renames,
unchanged identities and valid original reviews, with two synchronized CI
names. Production code and the other 43 test blocks are unchanged.
Its host full gate passed 3225 ordinary Rust tests (48 ignored), 14 doctests,
290 Python discovery tests (one skipped), and the separate 30-test archive
helper. The app's 1343 compiled names matched 1341 passed/two ignored.
Independent static review approved with no P0–P3; its independent Windows
execution was zero. Exact source `95813a76f0ec9b59fd043cd982e33cdc01dd69f8`
then passed all 332 Windows session preflight names (329 passed/three ignored),
including both new cases and the retained empty-parent case. The 45 Zmodem names
finished 43/0/2. The complete gate stopped in a separate Python fixture's
identity-publication read (290 run/one failure/34 skipped), before full Rust tests.
Desktop acceptance is open. See the
[test-contract record](../testing/records/2026-11-16-windows-zmodem-test-contract.md)
and [fixture follow-up](../testing/records/2026-11-16-windows-fixture-publication.md).

## 2026-11-16: Windows archive root publication and ZIP metadata follow-up

Exact source `8527cf2` completed Quality `43854113236` with macOS/Ubuntu
success and real OpenSSH checks. Windows passed 70 filesystem cases; its early
archive backend actually ran 29 names, with 25 passed, three failed and one
ignored. Nested-tree failure was localized to publication with typed access
denied; the full Windows app gate did not run.

The next candidate releases only completed staging descendant observations
before the retained-root rename, then requires full identity, permissions,
metadata, inventory, digest and byte readback. Reviewed source/ancestor handles
and unknown-result guards remain. It explicitly does not guarantee continuous
staging descendant identity pinning across rename. Host session and archive
focused tests passed 301 cases with four ignored, matching all 305 inventory
names; independent static review approved the three-file scope with no P0–P3.
Exact source `f094de6ad2789d168f5a24bacb316c98b83608ac` later completed Quality
`43859165104`: Windows passed 70 filesystem cases and 29 archive backend cases
with one ignored, matching all 30 compiled archive names. Its app passed 1,330
cases with two ignored; all four prior extraction/continuation failures passed.
The subsequent core archive target failed one permission-reencoding assertion
(`0664` read back instead of required `0600`), so the remaining Windows session
gate did not run. macOS and Ubuntu passed their complete gates and real OpenSSH.
These results remain bound to that source; Windows desktop acceptance is open.
The ZIP follow-up explicitly uses Unix permission metadata on every creator OS
and adds raw-header/file/directory regressions and earlier Windows codec/session
checks. Its host scoped gate passed 342 cases with four ignored, matching 346
inventory names; two controlled DOS negative cases failed as expected before
exact restoration and recompilation. New Windows execution remains pending. See
[ADR 0148](../adr/0148-windows-archive-root-publication.md) and the
[root-publication record](../testing/records/2026-11-16-windows-archive-root-publication.md),
[ADR 0149](../adr/0149-portable-zip-permission-metadata.md) and the
[ZIP follow-up](../testing/records/2026-11-16-portable-zip-metadata.md).

## 2026-11-16: archive diagnostics and Windows preflight

Exact source `8c07d61009dba14f989dd0c00a2a370dc7a2d37b`, Quality `43848390542`,
finished with macOS and Ubuntu success, including real OpenSSH interoperability.
Their app results were 1,341/0/2 and 1,342/0/2. Windows passed all 70 filesystem
preflight cases but its app finished 1,326/4/2: extraction retained an unknown
mutation hold, and three reviewed continuations failed before progress. Their
causal relationship is unconfirmed; no complete Windows acceptance is claimed.

The next tests/CI-only batch runs the private archive backend before the full
Windows gate, checks two exact compiled names before execution, and adds fixed,
redacted build/publish and quarantine diagnostics. Host focused tests passed
13 app cases and one Unix publication case, with strict workspace Clippy and
matching inventories. Windows cross-checking stopped in a C dependency because
the host lacks the Windows SDK; native Windows execution remains pending.
Safety, review and isolation behavior did not change. Native macOS toolbar
observation remains blocked by the locked desktop. See the
[batch record](../testing/records/2026-11-16-windows-archive-preflight.md).

## 2026-11-16: Windows directory scan preflight

Source `4d72e1e592bdd6194f6eadca3a6a760192b5fe82` was pushed and its local,
tracking and remote SHAs matched. Windows job `133148170879`, Quality
`43822369487`, actually executed all 67 expected platform tests: 63 passed,
4 failed, none ignored. The three new independent-cursor tests passed; 12 of
the 16 previous failures recovered. The four remaining directory-publication
tests failed at the short source lease's `ReOpenFile` with access denied.
The Windows full gate and app archive regressions did not run.

The separate short directory-lease candidate and its new handle-binding tests
are tracked in the [rename record](../testing/records/2026-11-16-windows-directory-rename.md).
Cross Clippy and host tests passed after the narrowly documented test lint fix;
static reviews preserve their original input scope. Kit 0.10 and three render-stack
fixes are included in the r6 combined candidate. Its final full gate passed:
3,223 ordinary Rust tests, 14 doctests and 290 Python tests (one skipped);
48 ordinary Rust cases remain ignored. App results are 1,340/0/2, with all 1,342
executed names matching the fresh inventory. The final independent static review
approved the r6 increment and composition with zero P0-P3 findings and verified
the parent gate receipts; it executed no independent build or tests. The 237-member
archive passed current-source binding; new Windows execution remains pending. This updates platform
execution evidence without establishing Windows desktop, app transfer or
complete product acceptance. Earlier NOT_RUN entries retain their original
source and signing-time scope.

## 2026-11-16: scoped composer-to-list focus follow-up

The later macOS Frost light Chinese check, using an owned SSH/SFTP fixture with
one file in each list, completed both forward Tab and reverse Shift+Tab from
the composer to both list roots. Raw screenshots establish the focus outline;
all 167 navigation AX values were independently compared as complete bytes.
The successful 67-step subset preserved its full 149-byte draft. Initial
larger-list attempts remain incomplete. AX setValue established the exact draft,
so this does not establish IME input, VoiceOver, raw PTY zero-output auditing,
other themes, sizes or platforms. The scoped nonauthor evidence review approved
with zero open P0–P3; it did not replay the UI.

This supplements the original reverse-Tab hold below without changing its
historical result. See the
[focus record](../testing/records/2026-11-16-archive-diagnostics-and-native-focus.md#原生焦点补验)
and [keyboard guide](FILE_BROWSER_KEYBOARD.md).

## 2026-11-16: focused file-list keyboard and status semantics

Local and remote lists have separate focus, scrolling and stable path cursors.
Arrow/Shift/Page/Home/End/Space/Escape and platform select-all follow the visible
order; selections above 32 entries are rejected atomically. Enter opens a remote
entry or uses a native local source path. Parent and refresh use the loaded
directory. Remote F2/name Enter and Delete propose complete existing reviews;
only the separate confirmation control can mutate remote files.
Painted callbacks bind session, connection, listing metadata, sorting and hidden
preferences. Other controls retain their native keys. Lists expose selection
roles, instructions and full bilingual operation/location text.

This batch uses the shared theme registry and semantic tokens. Its final
717-input gate passed 3210 ordinary Rust tests, 14 doctests, formatting, strict
Clippy, dependency policy and controller checks. Independent source review
closed the missing Tab-stop defect; prebuilt execution is disclosed separately.
Scoped macOS Frost observations include browsing, separate rename/delete
confirmation with complete fixture readback, local paths and forward Tab.
Reverse native Tab remains HOLD; other themes/platforms, IME, VoiceOver and the
complete matrix remain open. The [batch record](../testing/records/2026-11-16-file-browser-keyboard.md)
preserves failures and distinguishes the gate, reviews and native observations.

## 2026-11-16: focused editor keyboard and final-character review

The visible draft area and its controls offer macOS Cmd+S/Cmd+F or
Windows/Linux Ctrl+S/Ctrl+F. Save expands the existing complete review and
requires separate confirmation; repeats and Enter do not approve it. Find
reveals the draft and focuses the sole local search. Other inputs and terminal
keys keep their own routes. Busy, pending, suspended, unmounted and stale
identity boundaries remain conservative.

UTF-16 reviews describe final LF/CR characters after lossless decoding, without
confusing code-unit bytes with line breaks. All 11 new named regressions and
the 300-case file suite passed. Independent source review and a separate
Python fixture-only narrow review approved their scopes. The final full gate
passed 3168 ordinary Rust tests with 48 ignored, 14 doctests, Python 284 run /
1 skipped, helper Python 25/25, formatting, strict Clippy, x.y policy and three
controller groups. All 715 engineering inputs stayed unchanged after the gate.
The separate scoped native review approved the observed Frost sequences only.
Exact results and retained failures are tracked in the
[batch record](../testing/records/2026-11-16-editor-keyboard-native.md).
Frost macOS observations include two reviewed saves with complete target and
original-backup readback. Early native failures and Graphite HOLD remain;
full desktop, IME/accessibility and the whole product are not signed complete.

## 2026-11-16: remote macOS monitoring and Linux capability recovery

Remote Darwin sampling now reports CPU, total and actually free memory pages,
uptime, load and interface counters, with optional filesystem and read-only
process observations. Unsupported estimates and mutations remain unavailable.
Linux tool failures are isolated, negatively cached and explicitly rechecked.
The separate completed engineering, real SSH and controlled Linux scopes are
recorded in the [monitor batch](../testing/records/2026-11-16-host-monitor.md);
they do not establish native desktop acceptance on every platform.

## 2026-11-15: explicit legacy editor encodings

The remote file header offers Unicode auto, GBK, GB18030, Big5, Shift_JIS and
Windows-1252 in a native Kit popover. The transient selection affects the next
explicit open and leaves the current draft and save format intact. Dirty reread
approval and asynchronous reads bind the exact document, choice and actual SSH
connection. Legacy decoding must reproduce every original byte; saving rejects
unmappable and silent best-fit mappings before review or mutation. Unicode
BOM/EOL handling, original raw backups, authorization, quarantine and complete
target readback remain. No encoding is guessed and MCP keeps its 64 KiB bound.

The final 612-input gate passed 3077 ordinary Rust tests with 37 ignored,
14 doctests, Python 187 run / 1 skipped, formatting, strict Clippy, dependency
policy and three AI controller groups. All 84 new default names passed; six
reused fixture cases in another target are not new product behaviors.
Real disposable localhost OpenSSH passed 17/17 with owned cleanup, and normal
arm64 GUI/MCP builds passed. Two independent original scope reviews found no
open P0-P3; the two-file archive ancestor-race fix has a supplemental scoped
approval with independent Python red/green verification and zero open P0-P3.
Rust review execution used verified parent-built binaries without independent
recompilation. Native desktops on all platforms, IME/accessibility and the
complete product remain open. See the
[format guide](REMOTE_TEXT_FORMAT.md),
[decision](../adr/0140-explicit-legacy-editor-encodings.md) and
[batch record](../testing/records/2026-11-15-legacy-editor-encodings.md).

## 2026-11-15: Windows local file backends and native Linux backend tests

Status: `AUTHOR_GATE_PASS / NON_AUTHOR_SOURCE_APPROVED / WINDOWS_NATIVE_NOT_RUN`.
Windows Zmodem source review/save and archive source review/extraction now use
component-relative synchronous handles, observed object identities, private
creation DACLs, retained capabilities and no-replace publication. File selection
and extraction controls are enabled. UNC/device paths, reparse points, multiple
hard links and unsupported filesystem capabilities are rejected.
Local reservations and namespace checks share the same conservative Unicode
alias policy. Blocking mutation obligations persist until their result is
actually observed; cancelled handoffs retain unknown classification and the
archive's close hold.

The final 588+14 input gate passed 2958 ordinary Rust tests with 35 ignored,
14 doctests, and Python 187 run / 1 skipped. All 23 new default Rust cases were
matched by name. Formatting, strict Clippy, x.y policy and the three AI controller
groups passed. Windows cross Clippy and four AMD64 test PE links passed; these
are not native execution. Native Windows filesystem and desktop checks remain
NOT_RUN. Normal macOS GUI/MCP binaries built; no new window acceptance is claimed.
The exact final Linux arm64 snapshot passed 252 selected local backend/codec
tests with no failures or ignores; source, ELF, named results and owned cleanup
were independently verified. Platform, runner and session scoped reviews
approved with zero open P0–P3 findings, closing six P2 findings. Six focused
session/app cases were independently executed using verified parent-built
binaries, without independent compilation. The three shared worker
tests are not part of the Linux selection and are accounted for in host results.

This supersedes the historical disabled Windows controls described by earlier
batch entries below without changing their original evidence. See the
[local backend record](../testing/records/2026-11-15-windows-local-backend.md),
[decision](../adr/0138-windows-handle-local-files.md),
[Zmodem guide](ZMODEM.md) and [archive guide](ARCHIVE_TRANSFERS.md).
Strict peer HOLD/PARTIAL, full native desktops, IME/accessibility, FILE-05/M4,
the complete product and release acceptance remain open.

## 2026-11-15: bounded Zmodem receive cleanup

Status: `AUTHOR_GATE_PASS / NON_AUTHOR_SOURCE_APPROVED / DIRECT_PTY_ACCEPTANCE_OPEN`.
Receive cleanup reports a distinct unconfirmed-handshake result when actual OO
is missing after a valid ZFIN and confirmed output of the exact final response.
The three-second wait may end earlier on an ordered successful shell exit.
Strict Finished still requires actual OO. Ordinary terminal tail, verified
per-file receipts, older unknown results, quarantine and precise input handoff
remain owned; old queued input is never replayed. Failed/cancelled cleanup
delivers retained ordinary tail through the actual UI receiver within the
existing cleanup budget, or reports an explicit delivery error.

The final r5 gate exited 0 in 646.751 seconds: 2935 ordinary Rust tests passed
with 35 ignored, 14 doctests passed, and Python ran 148 tests with one skipped.
Formatting, strict workspace Clippy, x.y dependency policy and all three AI
controller groups passed. All 59 new default Rust cases were matched by name
to successful results; seven new Python methods are included in full discovery.
All 571 engineering inputs and 12 scripts matched after the gate. Three scoped
nonauthor approvals closed six P2 findings with no open P0–P3. Rust reviewers
used verified parent-built binaries without independently recompiling; original
HOLD reports, failures and signing-time conditions remain preserved.

The normal arm64 GUI/MCP build passed with identical final production inputs.
The macOS independent peer passed 8/8 on unchanged core/session/root inputs.
Linux r3 passed its missing-OO same-shell continuation case while two original
strict handshake cases failed; Linux r4 failed during public package setup
before protocol execution. Strict interoperability remains HOLD/PARTIAL.
Owned containers, processes and temporary keys have cleanup receipts. Windows
safe publication, Linux Rust local-backend execution, native desktops, IME,
accessibility and release acceptance remain open. See the
[guide](ZMODEM.md), [decision](../adr/0137-bounded-zmodem-farewell.md) and
[test record](../testing/records/2026-11-15-bounded-zmodem-farewell.md).

## 2026-11-15: reviewed Zmodem on the existing SSH PTY

Status: `AUTHOR_GATE_PASS / NON_AUTHOR_SOURCE_APPROVED / DIRECT_PTY_ACCEPTANCE_OPEN`.
Candidate source review: `APPROVE`; direct-PTY interoperability acceptance:
`HOLD/PARTIAL`. The bounded protocol, source/destination reviews, per-file safe
publication and native review share the current authenticated SSH PTY. Ordinary
input is excluded during the lease and queued old input is never replayed.
Each received file needs its own new destination and confirmation. Verified
local saves remain available as the latest 32 complete path/size/digest receipts,
independently of subsequent offers or batch handshake completion.

New nonauthor reviews closed four P2 findings and one P3 with no open P0–P3.
They used verified parent-built test artifacts without independent rebuilding.
The final r3 engineering gate exited 0 in 613.125 seconds: 2876 ordinary Rust
tests passed with 34 ignored, 14 doctests passed, and Python ran 141 tests with
one skipped. Formatting, strict workspace Clippy, dependency policy and the three
controller groups passed. All 129 new default cases were individually matched
to the executed inventory and are included in those totals. All 570 engineering
inputs and 12 scripts still match the final freeze. The parent verified the
completed gate after the reviews; the original reports retain their signing-time
gate conditions. The normal arm64 GUI/MCP build also passed.
Current direct-PTY results remain 6/7 on macOS and 5/7 then 4/7 on Debian:
some verified downloads lack the final OO despite a clean peer exit.
The strict completion criteria remain intact. A complete Linux fixture cycle
passed 17 archive/ACL probes, independent reference transfer and 7 application
cases with a temporary pipe relay, followed by verified owned cleanup.
Relay results do not establish direct-TTY, Linux Rust local-backend or native
desktop acceptance. Windows file selection is disabled pending its safe backend.
See the [guide](ZMODEM.md), [decision](../adr/0136-reviewed-pty-zmodem.md) and
[test record](../testing/records/2026-11-15-reviewed-pty-zmodem.md).

## 2026-11-15: reviewed server-side archive packing

Status: `AUTHOR_GATE_PASS / NON_AUTHOR_REVIEW_APPROVED`. This batch implements actual
server-side ZIP/tar.gz packing of sibling remote selections. A reviewed read-only
command first inspects the complete source tree. A separate full review of its
members, digests, command and standard input precedes compression and publication
to a new sibling target. No next operation runs automatically.

The final gate passed 2747 ordinary Rust tests, 14 doctests and Python
131 run / 1 skipped, including all 72 new default cases. Formatting, strict
workspace Clippy, dependency policy and all three controller groups passed.
The r5 freeze includes 553 Rust/Cargo/Python inputs and 10 gate scripts.
Real localhost OpenSSH passed 15 cases; the normal GUI/MCP build passed with
identical production inputs. The inherited-ACL and Unix-only fixture cfg findings
are fixed and independently closed. Both final reviewers approved with zero open
P0–P3; their focused executions used verified parent-built artifacts, without
independent recompilation. These checks do not establish native platform acceptance.
Evidence, retained failures and remaining boundaries are tracked in the
[integration record](../testing/records/2026-11-15-server-archive-integration.md).
See the [guide](SERVER_ARCHIVES.md) and
[decision](../adr/0135-reviewed-server-archive-packing.md).

## 2026-11-15: archive tool observations and bounded PAX compatibility

Status: `AUTHOR_GATE_PASS / NON_AUTHOR_REVIEW_APPROVED`. The file panel adds an explicit
review of the current SSH host and complete fixed command before one PATH
inspection of tar, gzip, zip, unzip, python3, rz and sz. The named tools are not
executed. Found, missing and unverified resolutions remain distinct; finding
an absolute path proves no version, feature or interoperability. Each inspection
uses a fresh owned channel and a ten-second envelope, bounded combined output
and strict complete records. Actual connection identity binds review and reply.
Failed refreshes retire old successes; observations remain in memory and never
grant authority to another operation.

The tar.gz decoder additionally admits bounded ordinary PAX metadata. Effective
path/size values retain original and overridden safety checks; owner/time values
are validated then discarded. Vendor, sparse, link and encoding extensions,
duplicate keys, deletions and ambiguous extension chains remain unsupported.
This is a conservative subset: Python Unicode `?` fallback paths remain rejected
under the portable-path policy even when the PAX path itself is valid.
See the [inspection guide](ARCHIVE_TOOL_INSPECTION.md),
[archive guide](ARCHIVE_TRANSFERS.md) and
[PAX decision](../adr/0134-bounded-pax-archive-metadata.md).

The final combined gate passed 2675 ordinary Rust tests, 14 doctests and Python
131 run / 1 skipped, with formatting, strict workspace all-targets Clippy,
dependency policy and all three AI controller groups passing. All 74 new default
cases were present and passed: 40 PAX, 12 protocol parser, 16 SSH inspection and
6 actual GPUI controller tests. These are included in the ordinary total.
The PAX review found one P2 involving truncated raw TAR sizes; actual failing
regressions confirmed it, complete size validation fixed it, and the independent
delta review closed it. Both final reviewers approved with zero open P0–P3.
They independently executed verified parent-built binaries, without rebuilding.
Real localhost OpenSSH passed 14 cases; the normal GUI/MCP build also passed,
with identical production inputs across the final test-only literal correction.
See the [integration record](../testing/records/2026-11-15-archive-tools-pax-integration.md)
for frozen inputs, original reports and retained failures. Server-side packing,
version/feature verification, Zmodem, relay, Windows extraction and full
native/platform acceptance remain open.

## 2026-11-15: reviewed client-side archive transfers

The file panel prepares ZIP/tar.gz uploads from up to 32 selected local files or
folders, and downloads one remote archive for extraction into a new local
directory. Preparation reads and validates the complete bounded archive; every
source, destination, member, type and byte count appears in the review.
Confirmation revalidates the source. Session, browser, selection, format or draft
changes invalidate approval. Compression, filesystem work and SFTP stay off the
UI thread.

Remote uploads use exclusive private staging, standard SFTP rename and complete
readback. Extraction uses private staging and atomic no-replace directory
publication on macOS/Linux. Existing targets are preserved. Windows extraction
is explicitly disabled pending a safe publication and permissions backend;
packed uploads remain available. Unknown writes and unverified staging retain
quarantine without automatic replay. Archive work does not enter the persisted
transfer recovery journal.

The codec rejects unsafe or nonportable paths, duplicate or case-alias members,
links, special entries, corrupt streams and oversized input. It admits
single-disk ZIP32 stored/deflate and regular TAR members with bounded GNU long
names. That frozen batch did not admit PAX; the increment above tracks its strict
subset. ZIP64 and multidisk ZIP remain unsupported; archived executable
bits, ownership and special modes are not restored. Limits are 64 MiB encoded,
128 MiB expanded, 2048 members, 32 levels, 4096 bytes per path and 48 KiB of
accumulated member names.

The controls use the Frost, Graphite and Lavender registry, semantic Palette and
component tokens, with bilingual accessible labels and a complete scrolling
review above fixed confirmation actions. The final author gate passed 2601
ordinary Rust tests, 14 doctests and Python 131 run / 1 skipped. Independent source
review closed two P2 findings with zero open P0–P3 findings and independently ran
all 9 archive app regressions using a verified parent-built binary. The final
gate and review use the same 532 frozen inputs and 10 gate scripts. Actual
localhost OpenSSH interoperability passed 13 cases. Complete provenance and the
prebuilt-review limitation are tracked in the
[test record](../testing/records/2026-11-15-reviewed-archive-transfer.md).
Native archive interactions on macOS/Windows/Linux, IME/accessibility and release
acceptance remain open. Server-side packing, version/feature verification, Zmodem and relay
acceleration remain separate work; this slice does not complete FILE-05.
See the [guide](ARCHIVE_TRANSFERS.md) and
[ADR 0132](../adr/0132-reviewed-client-archive-transfer.md).

## 2026-11-15: ordered persisted recovery review inbox

The current integration batch adds bounded multi-selection, a visible selection
count, a review queue in the current list order, and explicit batch discard.
Each next recovery independently claims and revalidates its persisted record,
then uses the existing current-host/connection binding and
`Inspect → Review → Confirm` flow. Queue selection alone never connects,
inspects the next target, or authorizes a transfer.

Batch discard requires an explicit review of the selected record snapshots.
The background worker claims and checks each snapshot before removing local
metadata; Busy, changed records and errors retain unprocessed items, and unknown
results reload the actual store. Cancellation and stale callbacks revoke pending
review state while confirmed transfers retain their original ownership.
The controls share the Frost, Graphite and Lavender registry and semantic tokens,
with bilingual labels and accessible compact layouts.

Independent review of `5cdbc96` found one P2: a rejected worker start dropped the
current queue item. The fix consumes review state only after a worker starts;
actual GPUI single-/multi-record regressions prove ordered requeue, claim release
and freshly reviewed explicit retries without automatically starting later items.
The final author gate passed 2533 ordinary Rust tests, 14 doctests and
Python 131 run / 1 skipped. A new independent delta review approved the frozen
candidate, with 29 actual queue tests passing and zero P0–P3 findings. It
independently rebuilt the 1186-test inventory, including all 10 batch regressions.
The frozen inputs are bound to local source commit
`e94f31e49897ac981f4c3d20d22bc39f0cfba3bb`.
The pre-fix source also passed 11 checks against an isolated real localhost
OpenSSH server, and its normal macOS executable created a visible window in an
isolated launch smoke; those receipts are not reissued for the final app fix.
Container interoperability and live latest-version checks were network-blocked;
native recovery interactions, other desktop platforms and release acceptance
remain open.
See [ADR 0131](../adr/0131-persisted-transfer-recovery-batch-review.md) and the
[integration record](../testing/records/2026-11-15-transfer-recovery-batch-integration.md).

## 2026-11-14: persisted transfer recovery journal

File and directory transfers now keep a separate, bounded local recovery journal
for work that started and ended unfinished, failed, cancelled, or with an unknown
remote outcome. The journal stores only the direction, local and remote paths,
file/directory type, bounded progress, reviewed existing bytes, timestamps, and an
optional saved connection identity. It does not store SSH sessions, SFTP handles,
workers, sockets, review tokens, credentials, private keys, commands, secrets,
proxy authentication, or traffic.

After restart, the file panel loads the journal as an observation. A user must
inspect the record, reconnect through the normal host-key and authentication flow,
confirm the current host when a legacy or quick-connect record has no saved
connection binding, and complete a new read-only review before confirming a fresh
continuation. A saved connection mismatch is rejected before any remote read.
Successful reviewed recovery removes its record; explicit Discard removes only
the local record. No journal action reconnects, starts a transfer, or replays a
previous worker.

The journal is stored in a separate owner-only file with a lock, bounded JSON
schema, temporary-file flush, atomic replacement and parent-directory
synchronization. All filesystem work runs in a background worker. The Frost,
Graphite and Lavender recovery card uses the existing registry, Palette and
component tokens, so adding another theme extends the registry and tokens without
adding recovery business branches.

The implementation and full local engineering gate are bound to
`52f861e3130749715ea20824efa1f1b1619f1e3b`. Each reviewed recovery record holds
an OS file lock claim across windows and processes; claimed updates and removal
verify the record and journal owner. A claim is released on cancellation, queue
startup failure, worker startup failure, suspension, navigation revocation or
replacement of an older review. Unbound legacy or quick-connect records require
current SSH host confirmation before any read-only remote inspection, and the
inspection refreshes persisted reviewed progress. The gate passed 2526 ordinary Rust
tests / 23 ignored, 14 doctests, and Python 131 run / 1 skipped; strict formatting,
Clippy, dependency policy and all three AI controllers passed. Native macOS,
Windows and Linux desktop behavior, real customer SSH, Podman long flows, full
IME/accessibility, signing, installation and release acceptance remain separate
boundaries. See [ADR 0130](../adr/0130-persisted-transfer-recovery-journal.md) and
the [test record](../testing/records/2026-11-14-transfer-recovery-journal.md).

## 2026-11-08: workspace window switcher

The native multi-window foundation now has an in-workspace switcher. The top toolbar
shows the number of windows in the current shared configuration group; its popover lists
each window's stable local order, session count, and active host or the Quick connect
empty state. Selecting a row activates that real native window handle and closes the
popover. It does not move SSH sessions, terminal drafts, file edits, AI reviews, remote
panels, or workers between windows.

The New window action reuses the existing configuration gate, maintenance checks and
eight-window limit. The switcher uses the registry-driven semantic palette, component and
chrome tokens, and shared view logic for Frost, Graphite and Lavender. Visible labels and
accessibility labels are bilingual; English accessibility punctuation is localized.
Focused GPUI regressions cover empty and active windows, activation, all three theme
families, both languages and a held configuration write. Native macOS multi-window,
Windows/Linux desktop, multi-display geometry, IME and VoiceOver remain separate
acceptance boundaries. See [ADR 0123](../adr/0123-workspace-window-switcher.md) and the
[test record](../testing/records/2026-11-08-workspace-window-switcher.md).

## 2026-12-02: window close review surface

Window close, application quit and reviewed update installation now expose their exact
intent and scope before authority revocation. The review shows each participating
window's stable sequence, active host context, owned SSH session count and file draft
count. Unknown cleanup preserves the owner and original intent, shows a human-check
state, and requires an explicit acknowledgement before a fresh review is generated.
The existing snapshot, stale-ticket, bounded cleanup, sibling isolation and no-automatic-
retry rules remain the authorization boundary. Focused GPUI coverage and affected-package
Clippy pass for this candidate. Full engineering gates, independent review, native
multi-window behavior, cross-platform desktop input, real SSH/Podman flows and release
acceptance remain open. See [ADR 0164](../adr/0164-window-close-review-surface.md) and
the [test record](../testing/records/2026-12-02-window-close-review.md).

## 2026-11-07: session, connection library and AI assistant surface candidate

The connection library now exposes its active scope, result count, search summary and
selection count, with separate empty states for the library, favorites, recent items,
trash, folders and zero-result searches. The session strip exposes bilingual
accessibility semantics, a session count and bounded previous/next navigation; the
platform shortcuts are Command-Option-Left/Right on macOS and Control-Alt-Left/Right
on Windows/Linux. The AI assistant now presents a six-stage Capture, Question, Preview,
Send, Review and Save knowledge rail, with explicit context capture, exact request
preview, human-confirmed send, reviewed reply targets, command review and local
knowledge gates. A normal reply reveals its review region in the content viewport
without changing the response or authorization state. Frost, Graphite and Lavender
continue to share token-driven rendering, and adding a theme only extends the registry
and semantic tokens. The knowledge save action stays in a fixed assistant footer, and
Agent question editing reveals the question after the stopped layout is measured. The
exact source and full engineering gate for this candidate are locally validated;
independent review and native desktop evidence remain open. See the [AI assistant
workflow](AI_ASSISTANT_WORKFLOW.md), [ADR 0117](../adr/0117-session-navigation-and-assistant-workflow-surface.md)
and [test record](../testing/records/2026-11-07-session-library-ai-ui-polish.md).

## 2026-11-07: independent workspace windows and editor reachability candidate

The app now has a real native GPUI Kit path for opening an empty second workspace.
Each window owns its sessions, terminal input, drafts, AI reviews, remote panels and
transport workers. A process-local `AppWindows` registry shares only the committed
configuration service, update service and a revision/epoch gate. Configuration writes
are serialized through an explicit lease; sibling windows retain their live SSH and
drafts but stale configuration reviews are invalidated until an explicit reload.
Window close uses an exact review snapshot, revokes only that window's authority, and
joins only its owned workers with a bounded deadline. Unknown cleanup retains the owner
and blocks automatic retry. Eight running windows are admitted.

The remote inline editor keeps its review actions in a fixed action area while the
document, complete versions and merge details retain independent scroll regions.
Manual merge input has a bounded minimum height so it remains reachable in the 900×580
workspace. Targeted GPUI tests cover window isolation, shared writes, loopback SSH
cleanup, worker ownership and editor viewport reachability.

This is an implementation candidate with targeted source validation and a passing
full engineering gate: 2,397 ordinary workspace tests / 23 ignored, 11 rustdoc
checks, Python 131 run / 1 skipped, strict workspace Clippy and all three AI
controllers passed. Independent review, native multi-window behavior and complete
editor adoption/save acceptance remain open. See [ADR 0114](../adr/0114-independent-workspace-windows.md)
and the [test record](../testing/records/2026-11-07-multiwindow-editor-layout.md).

## 2026-11-06: combined text format and reviewed traceroute candidate

The reviewed editor r3 and traceroute r3 sources are now combined in the
development branch: 543 engineering inputs and 21 source paths. The shared core
exports retain both features. Freshly compiled inventories contain all 25 editor
and 17 traceroute additions. The final combined gate passed 2355 ordinary tests /
23 ignored, 14 rustdoc tests and 131 Python checks / one skipped. Scoped non-author
reviews approved combined source and the new macOS package. That package has
38 native AX/JPEG capture groups covering BOM/CRLF cancel/save and real SSH UI
UDP IPv4/IPv6 one-hop loopback replies. Native-r1 approves those observed cases;
one footer-action P2 remains open and full native acceptance stays on HOLD.
Inline editor footer actions need a layout fix; native merge adoption/saving,
late-save and consecutive no-break saving were not completed.
See the [native record](../testing/records/2026-11-06-editor-traceroute-native.md).
Traceroute requires an explicit UDP/ICMP
method, IPv4/IPv6 family, bounded hops/probes/wait and a complete review. It admits
only the fixed remote Linux traceroute 2.1.5 contract; stars and missing rows
remain unknown. See the [combined record](../testing/records/2026-11-06-editor-traceroute-integration.md).

## 2026-11-06: UTF-8 format preservation candidate

The isolated editor r3 candidate separates one leading UTF-8 BOM from editable
text and preserves a uniform LF/CRLF save policy. Dirty state, full review,
limits and complete target readback use the same exact outbound bytes. A newer
draft keeps its paired format; a no-break intermediate save retains the open
document's insertion policy. Newly inserted leading U+FEFF survives merge adoption.

Three independent P2 findings are closed in the reviewed delta. The 538-input
isolated full gate passed 2338 ordinary tests / 23 ignored, 14 rustdoc tests and
131 Python checks / one skipped; all 25 added tests actually ran. This candidate
was imported with matching 538 input hashes and subsequently combined with
traceroute into 543 inputs; combined validation, a new package and native
observation remain separate.
Backup-write ACK, publication ACK and complete target readback remain separate:
production does not independently reread backup contents. See the
[format guide](REMOTE_TEXT_FORMAT.md),
[ADR 0111](../adr/0111-utf8-editor-format-envelope.md) and
[test record](../testing/records/2026-11-06-editor-format.md).

## 2026-11-06: monitoring capabilities and local knowledge categories

The current integration separates core Linux resources, filesystem capacity,
processes and listening sockets into typed capability observations with explicit
rechecking. A failed optional tool preserves valid core measurements. Confirmed
negative observations remain in the authenticated connection's cache and retain
their actual check time; an expired delivery cannot leave the UI permanently
disagreeing with that cache. Rendering, theme changes and paused polling add no
automatic remote work.

Saved knowledge has an optional local category, full-library counts and text
intersection filtering. An independent bounded category viewport preserves the
library and review controls. Setting, changing or clearing a category requires a
complete review and one background save; cancellation writes nothing. Categories
participate in current-object checks that revoke old reviews, while the model
context projection and its byte budget omit category metadata.

Both source slices have new non-author approval with no open source findings.
After rejecting an incomplete cached test run, the fresh 536-input gate passed
2313 ordinary tests with 23 ignored, 14 rustdoc tests and 131 Python checks with
one skipped. The rebuilt package and macOS static inspection passed;
the same package has completed a second scoped macOS run with real Linux SSH
sampling and B0–B5 category readback. The first failed attempt remains HOLD;
the second run has independent scoped approval in native-r2, with no new findings.
Private raw state was removed by owned cleanup; disk conclusions use capture-time
provenance and durable exports. These stages do not
establish other desktop platforms, installation or complete native finish. See the [monitoring guide](MONITOR_CAPABILITIES.md),
[category guide](KNOWLEDGE_CATEGORIES.md) and
[acceptance record](../testing/records/2026-11-06-monitor-knowledge-categories.md)
for the current boundary.

## 2026-11-06: resource history and knowledge batch management

CPU and memory share a five-minute, 60-position in-memory history for the current
authenticated Linux SSH session. Real sample times determine horizontal positions.
Initial CPU counters have no rate; unknowns are not zeros. Pauses, errors,
restarts and invalid counters/times break the series. A new segment establishes
its own CPU baseline. Painting adds no sampling commands or frequency.
See [resource trends](HOST_RESOURCE_TRENDS.md).

Knowledge management has independent deletion checkboxes, a 32-entry bound and
full reviews including filtered-out selections. A unique review, complete
original entries, selection revision and configuration snapshot bind one atomic
candidate and one persistence operation. Cancel writes nothing. Saving revokes
affected Ask attachments and pending requests synchronously; queued events or
late replies cannot restore consent. Conflict/Unknown require reload and a new
review. See [batch management](KNOWLEDGE_BULK_MANAGEMENT.md).

The source slices have separate non-author approval with no open findings,
including the repaired pause-status P3 and independently labeled review metadata.
The combined 530-input gate passes 2,276 ordinary Rust tests / 23 ignored,
14 rustdocs and 130 Python tests / one skipped; 1,002 app tests are included in
the ordinary count. Formatting, strict Clippy, dependency policy and additional
controllers pass. Build, package and gate inputs match; the new macOS development
package is `14cb801e…`. Native sampling, disk readback, immutable delivery and
exact new-commit CI remain separate in the
[integration record](../testing/records/2026-11-06-resource-knowledge-integration.md).

## 2026-11-06: reviewed ICMP and pane surfaces

The current candidate adds an explicit preview/confirm ICMP operation from the
authenticated SSH host. It admits only Linux iputils 20240117 at fixed system
paths, uses at most four attempts, bounded remote/SSH time and output, and owns
its version/resolver/ping children. Quiet utility counters mean reported
attempts/replies/unanswered attempts; they establish neither successful sends
nor exclusively network loss. See [the ICMP contract](ICMP_DIAGNOSTICS.md).
A bounded OpenSSH CLI carrying the exact production Python command has now
passed real Linux IPv4/IPv6 loopback probes, four counted attempts and replies
per target, with owned cleanup. This signs the Python/iputils probe layer only;
Rust transport/parser, review UI, real error/cancellation cases, external routing
and native platform acceptance remain open.

Diagnostic consent now follows an uninterrupted active pane/tab selection.
Switching away and back invalidates the prior review and held reply; selecting
the same tab or closing an inactive tab retains current consent. Fresh preview
is possible without discarding the SSH connection. Any ICMP error without a
validated supervisor report retires diagnostic authority even for a stale
completion. General session authority for other owners keeps its existing
semantics. [ADR 0106](../adr/0106-diagnostic-selection-consent.md) describes the
boundary.

Disconnected restored panes use the semantic canvas and state spacing rather
than a terminal gutter. Frost, Graphite and Lavender share this component rule.
The protocol subset and its follow-up pointer/search checks passed on their
respective frozen inputs. Updated zip/rmcp dependencies retain x.y requirements.
The first full-gate attempt stopped at one test-only Clippy `expect_used`;
the second stopped at the remote-only guard's classification of an external
test fixture. Explicit leading inner cfg handling and its positive/negative
checks pass. Independent review also found a pointer-focus timing gap, now
covered by capture-phase selection and two raw-event tests without intermediate
draws; removing the handler makes the same regression fail as expected, and
the fixed source was restored exactly. The remaining search-occlusion and
Tab/Shift-Tab/Escape entry gap has a synchronous owner notification, a completed
Tab-action observer and three actual-event regressions. Same-owner search
retains consent and search focus; old peer reviews cannot execute.
A further review found that reverse Tab could enter search buttons directly
and Space could activate navigation without that observer. A distinct
non-tab-stop search focus scope and synchronous navigation-owner publication
now cover those paths. Six search regressions pass; removing either defense
makes its regression fail. Independent selection-r5 review approves this
bounded fix with no open findings.
The revised development build and fifth full gate pass on the same unchanged
525 inputs: 2,242 ordinary Rust tests, 14 rustdocs and 130 Python tests pass;
23 Rust tests and one Python test remain ignored/skipped. Formatting, strict
Clippy, dependency policy and additional controllers pass. Independent
combined-r2 review approves the frozen source, gate and package attribution
with no open findings. Official freshness was checked again for all 104 requirements.

The new macOS package f9b5ac99 has one offline native run with 24 workbench
AX/JPEG pairs covering three families, two appearances, two languages and
both unsaved/missing states; another 12 settings pairs establish the selections.
The app and supervisor exited zero and the private runtime was cleaned within
its original 600-second limit. This validates the observed disconnected canvas
subset at one geometry; it does not establish authenticated ICMP, input/IME,
compact windows, accessibility technology or other desktop platforms.
Independent surfaces-native-r1 review approves only this macOS canvas mapping.
The revised package a5261fab has not been run natively; the earlier captures
retain their exact package attribution.
See [the integration record](../testing/records/2026-11-06-reviewed-diagnostics-integration.md)
and [the canvas record](../testing/records/2026-11-06-pane-surfaces.md).

## 2026-11-05: single-window startup restoration and input readiness

Production startup installs the saved active window's pane topology and ratios,
stable pane/tab identities, tab order and selection as inactive native views.
Disconnected saved profiles, unsaved placeholders and missing/trashed profiles
have distinct states. Explicit Connect resolves the current profile and enters
fresh authentication and per-hop host-key checks; startup grants no runtime
authority. Other saved window metadata remains intact. OS frame positioning and
multiple native windows remain open. See [the layout contract](WORKSPACE_LAYOUT.md),
[ADR 0104](../adr/0104-single-window-startup-restore.md) and
[the restoration record](../testing/records/2026-11-05-workspace-startup-restore.md).
The source slice has 61 distinct focused checks ultimately passing; two initial
failures and their fixes are preserved. The final 520-input combined full gate
exited zero and was reaped: 2,221 ordinary Rust passed / 23 ignored, 14 rustdoc
checks, and 131 Python tests run / one skipped; app tests passed 963 / two ignored.
Formatting, strict Clippy, dependency policy and additional process controls pass.
Frozen source and focused evidence have separate non-author approval.

The matching `99cd7f69` development package produced six native AX/JPEG pairs in
one bounded offline two-launch run. After explicit save, the second launch retained
Chinese, the 67% split and selected missing-profile tab. The exact expected layout
from the synthetic seed and observed edits matches both saved layout digests;
stable identities, references, tab order and other saved-window metadata remain.
Only hashes and summaries of post-exit state were retained before private cleanup.
Both applications and the outer exec exited zero and were reaped within the
original 600-second TTL. Connect was never invoked; no zero-network audit,
fresh-authentication native result, OS frame or multi-window acceptance is claimed.
The new `final-combined-r1` review approves the combined source, gate and package
binding; `restore-native-r1` approves scoped restoration evidence as
PARTIAL_OBSERVED. Both have no open P0/P1/P2/P3 findings. Final documentation,
immutable delivery and new-commit CI have separate receipts.

File-layout tests now require one running appearance per held real WRITE and
observed session-pause forwarding before releasing it. Four focused groups pass
9 tests, including rendered text/composition checks and deterministic negative
controls. The parent independently counted 176 unique layout combinations and
16 transfer lifecycles. Non-author source/targeted review approves that scope.
The first combined gate stopped on three test-only Clippy findings; minimal
lint fixes are covered by the passing final combined gate, with the original failure retained.
The historical Linux failure's exact cause remains UNKNOWN.

An independently reviewed localhost fixture produced 22 native AX/JPEG pairs
for the older `33be2e68` package and its 515 inputs. In this run, a visible `x`
sent no bytes until a separate Return; that added one byte, followed by fresh
Return/Right controls of one/three bytes. Unicode `typeText` had no observed
result and remains unverified. Tree Home/Down/End and activation changed the
observed selection with zero PTY/exec increments, bracketed by separate positive
controls. This is a scoped observation, not full input/IME acceptance, a cause
for old failures, or acceptance of the new restoration package. See
[the input record](../testing/records/2026-11-05-terminal-text-input.md).

Main commit `dcf7438` independently passed Quality `42032294580 / attempt 1`
on macOS, Linux and Windows; each passed all 74 candidate tests. Linux/macOS
each passed 11 OpenSSH checks with verified artifact digests. The sole observer
and all 85 children exited and were reaped within the original deadline.
This CI result signs that exact older commit.

## 2026-11-05: workspace integration in progress

The integration branch combines native panes `9db9cbc`, Ask diagnostics `3d84767`
and capacity revision `72a19ea`. The source merge has no conflicts; status-document
conflicts are resolved by preserving each slice's provenance and limits.
The local combined full gate exited zero and was reaped: 2,191 ordinary Rust passed /
23 ignored, 14 rustdoc checks, and 131 Python tests run / one skipped. Independent
combined review and exact combined CI are still pending. The two pushed feature runs, `42009970970` and `42009720436`,
remain separate observations. Ten frozen navigation source files were subsequently
imported with a clean three-way patch; seven retain the exact navigation bytes,
while workspace, modal scope and view combine both UI changes and need fresh review.
All 515 engineering inputs match before and after the gate. Navigation's original package and partial native
evidence remain separate. See the [integration record](../testing/records/2026-11-05-workspace-integration.md).
The slice snapshots below retain their original status; later delivery readbacks
supersede historical pending or uncommitted labels without rewriting old failures.

## 2026-11-05 (Asia/Shanghai): CI storage capacity — uncommitted revision

Diagnostic commit `3d8476716ab80f0cec8b8c731a8cde0bcd7601a3` was pushed to
the feature branch, not merged into main. Quality `41994734898 / attempt 1`
succeeded on macOS, failed with ENOSPC on Linux, and failed in Windows Python
preparation before Cargo. Linux log lines 744/957 record 70 MB free and
`OwnedExecutableWrite / StorageFull / errno 28`; the older run `41967541069`
still has an UNKNOWN cause. The original commit's Windows-only retry succeeded;
attempt 2 remains a failure. Linux/macOS have identical start/end times, steps and
raw logs to attempt 1 and are inherited results despite new IDs and `run_attempt=2`.

Six subsequent files add explicit closure between serial fixtures, a check that
the preceding root is gone, zero debug info for non-workspace dependencies in
dev/test, a new cache generation, and numeric capacity observations around gate
commands. Existing assertions and
deadlines remain. The same lifetime helper failed before closure and passed after
it (exit 101 → 0); both runs preceded the profile change. Fresh dependency checks
passed. The new-profile `ci-capacity/full-gate-r1` exited zero and was reaped:
2,126 ordinary Rust passed / 23 ignored, 14 rustdoc checks, and 131 Python tests
run / one skipped, including the three capacity tests. All 506 engineering inputs
match. Local workspace/focused fixture executables measured 10,078,320 / 9,921,664
bytes, separately; these are not whole-target or remote capacity measurements.
Nash approved the six-file source scope, then issued **APPROVE_SCOPED_COMBINED**
in `combined-r1.md`, with no open P0/P1/P2/P3 findings and the document P3 closed.
Immutable commit binding and exact new-commit CI remain **PENDING**.

See [ADR 0103](../adr/0103-ci-storage-capacity.md) and the
[capacity record](../testing/records/2026-11-05-ci-storage-capacity.md).
Native navigation/pane acceptance follows its own frozen inputs and receipts;
this capacity slice does not inherit that acceptance or overwrite earlier failures.

## 2026-11-05: optional local Ask diagnostics — pushed feature commit

Each explicitly observed Ask may attach its own diagnostics producer. The queue
and shared total budget are both bounded to sixteen facts; draining does not
replenish the budget. Facts contain static operation/error classifications and
available numeric OS error codes, without paths, credentials or request/response
text. The original Ask outcome, timeout, approval and cleanup precedence remain
unchanged. No new UI, telemetry or automatic retry is introduced.

Initial unit and real-process checks passed. Disconnecting the producer makes
the same actual missing-scratch receipt test fail while preserving ScratchFailed;
the source was restored and verified. The complete local gate exited zero and
was reaped: 2,126 ordinary Rust passed / 23 ignored, 14 rustdoc checks and
128 Python tests run / one skipped. All nineteen new unit tests passed and all
500 engineering inputs match. A new non-author source review approves the scoped
change with no P0/P1/P2/P3 findings. The subsequent document/evidence review also
approves its bounded scope with no open findings. Commit binding was subsequently
approved; delivery and the failing platform CI are recorded above. These approvals
do not cover the later capacity revision. The historical Linux failure's cause
remains UNKNOWN.
See the [diagnostic record](../testing/records/2026-11-05-local-ask-scratch-diagnostics.md)
and [ADR 0102](../adr/0102-local-ask-scratch-diagnostics.md).
This candidate does not contain the separately frozen native panes or connection tree.

## 2026-11-05: native pane integration candidate

A separate candidate wires the bounded layout into live session ownership, nested
horizontal/vertical splits, draggable and keyboard-adjustable ratios, per-leaf tabs,
merge without session loss, compact/focused display and explicit metadata saving.
Reconnection preserves layout identity while retiring the old runtime authority.
Source checks, new non-author review and native acceptance are tracked separately in
the [native pane record](../testing/records/2026-11-05-native-pane-layout.md).
The first package passed its complete local gate and source review, with scoped
macOS four-channel, keyboard, theme/language, focus/merge/close and save evidence.
Short-drag and retained-tool fixes pass 52 focused tests, the complete revised gate
(2,158 ordinary Rust / 23 ignored, including app 919 / two ignored; 11 rustdoc;
128 Python run / one skipped) and
independent scoped source review with no open P0/P1/P2/P3 findings.
The repaired `5ce34862…` package first encountered `Mac locked` in run `904d404d…`;
that failed attempt had no UI interaction or SSH connection and retains its own cleanup
record. A later independent run, `acceb50f1da74d12bf027efec66166a4`, started at
09:12:02 UTC and produced 35 original AX/JPEG pairs, all 2880×1866. It observed
four A/fixture shell channels, preserved collapsed Files / selected Commands / Tunnels,
pointer changes on both axes, keyboard changes on all three dividers with wrong-axis
controls, selected theme/language combinations, focus/restore, merge/tab selection,
explicit closure of only the fourth session, and two saved-layout readbacks.
The six live audits preserve shell identities through merging and show the original
three after closure; no `shell_closed` event was recorded. Raw PTY input remained zero
until an explicit `x` without Enter added one byte to the first shell. Monitoring exec
probes were separately counted and refused; the fixture also refuses SFTP, so these
observations do not establish file, command-execution or tunnel business acceptance.

The saved JSON uses `layout`; four-pane ratios are 6347/5718/5000 bps, with retained
tab UUIDs and connection references preserved in the single-pane save. Its active tab
is `original_tabs[1]` from the original traversal; the first terminal was selected later
for the control and the layout was not saved again. Later draft equality includes two
trailing spaces deliberately inserted by Tab during capture 13, rather than equality
to the initial draft. Capture 09 used half-sized coordinates without changing a ratio;
12/13 remained in the draft, and 27/28 did not shrink the window. These attempts and
the first package's failures are preserved.

The app and supervisor exited zero and were reaped, including exec session 35928.
Owned runtime resources were cleaned at 09:26:46 UTC and the owned image at 09:28:09 UTC;
the shared base was retained. The 09:35:23 UTC verification binds all 503 gate/build/current
inputs and the original captures; 41 assets are inventoried separately.
**The fresh independent `combined-r5` review is APPROVE_SCOPED_COMBINED with
zero open P0/P1/P2/P3 findings; Hallmark finish is ship for the inspected subset.**
Its final 10:04:21 UTC readback binds 35 capture pairs, seven audits, saved state,
cleanup evidence, 503 engineering inputs, 41 assets and 11 frozen documents.
`source-r3` only approves its source/controlled scope, and `handoff-r4` only approves
the older handoff snapshot, not the new r2 native evidence. Compact OS geometry,
the full theme × appearance × language × size matrix, IME, VoiceOver and Windows/Linux
desktop remain OPEN. Multiple windows and startup restoration remain unimplemented.
Commit, push and exact CI outcomes require their own readback; the separate navigation candidate's
499 inputs and r2a package remain frozen and cannot share this acceptance.

## 2026-11-05: integrated pane layout metadata

The integrated core slice adds a bounded horizontal/vertical pane graph, stable identities,
transactional split/close/selection/ratio changes, and optional StateStore layout
metadata. Only geometry, selections and saved profile references are retained;
missing profiles are represented only as inactive metadata at this layer. Native nested
panes and drag handles have the separate candidate's scoped evidence above; multiwindow
behavior and startup restoration remain unimplemented.
Engineering and independent-review results are tracked in the
[layout record](../testing/records/2026-11-05-pane-layout-model.md).
The complete local gate exited zero and was reaped: 2,107 ordinary Rust passed /
23 ignored, 11 rustdoc checks (one compile-only), and 128 Python tests run / one
skipped. The 46 new tests passed, and all 499 gate/post-gate inputs match.
A new non-author source/function review and final document/evidence review approved
the scoped core change with no P0/P1/P2/P3 findings. Exact commit binding, delivery
and CI are tracked separately in `work/pane-layout-20261105/delivery-readback.json`.
This branch does not include the separate uncommitted connection-tree candidate.

## 2026-11-05: explicit saved knowledge in Ask — integration candidate

Saved records can be individually attached to Ask, inspected with their historical
source/date/outcome, and included in the exact API or local-inference request review.
Selection is ephemeral, limited to eight records / 32 KiB; Ask retains its 16 KiB
input budget, and requests with saved knowledge refuse any truncation.
Changed, deleted, edited or explicitly reloaded records invalidate approval.
Historical sources never establish a live SSH target or execute their contents.

The first independent review held the candidate on P1 AKC-SR-001: JSON escaping
could hide an inactive credential from literal redaction before local stdin delivery.
The revised candidate applies the existing nested credential guard before every
prepared preview, preserving stored originals and returning `CredentialInContext`
when a recoverable known value remains. Author evidence records 221 ordinary tests
passed / one ignored, an unchanged 84-case negative/pass regression, six pre-spawn
rejections and two real safe stdin deliveries to owned test processes.
Those processes are not vendor CLIs. Independent re-review closes AKC-SR-001 for
the frozen v2 source, with no open P0/P1/P2 findings and the original HOLD preserved.
Combined validation passed 2,056 ordinary Rust / 23 ignored (app 863 / two ignored),
10 rustdoc checks and 128 Python tests run / one skipped; all 494 gate/build inputs match.
The new macOS package verifies explicit selection and actual owned-loopback delivery
of synthetic historical records, exact decoded provenance, removal invalidation and
no restored reply after clearing an in-flight selection. Language, theme and panel
visibility changes retain the chosen record and draft without another request.
This covers Frost light English/Chinese, Graphite dark Chinese and Lavender light
Chinese at the captured default size. Native full-preview byte extraction, narrow
geometry, vendor providers/CLIs and the complete platform matrix remain unverified.
The first final evidence review requests two P2 corrections: stale capability
statements and middle-dot-joined preview metadata. Documentation and three display
strings are corrected. The second full gate passes with the same counts; all 494
inputs match the new `c48ae4c7…` package and post-capture source. Fresh Frost-light
English/Chinese captures verify the three metadata lines and ordinary status sentence;
one explicit loopback send retains both original records. Both owned processes exited
and were reaped. Bounded independent re-review approves the scoped change with
no open P0/P1/P2 findings; both P2 items are resolved, and Hallmark ships the inspected
r2 subset. The first package's evidence
remains bound to its own binary.
Delivery binding is separate.
See the [guide](AI_KNOWLEDGE_CONTEXT.md), [ADR](../adr/0098-explicit-saved-knowledge-context.md)
and [record](../testing/records/2026-11-05-ai-knowledge-context.md).

## 2026-11-05: independent file scrolling axes

The current candidate restricts the local row list and both nested remote
scrollers to their input axes. Identical behavioral tests fail before the fix
and pass afterward: vertical input preserves remote columns and horizontal
input preserves local/remote row positions. Explicit horizontal remote
scrolling passes controlled event tests. Eight related wheel tests and a fresh independent
source review pass. The full gate passed 2,037 ordinary Rust / 23 ignored
(app 849 / 2 ignored), 10 rustdoc checks and 128 Python tests / one skipped.
The new macOS package shares all 490 recorded gate/build inputs and verifies
the actual 34-byte upload contents. Lavender dark English native captures show
reversible vertical browsing without column drift at 900×900 and an inferred
900×581 client area, with a clickable last row in the shorter window.
Horizontal automation attempts showed no visible displacement; received event
fields and native horizontal behavior remain unknown. Exact 900×580 geometry,
physical devices and the complete native matrix remain open. Final independent
evidence review approves this scope with P0/P1/P2=0. Commit
`146e3c10f4a86d4211f7186cc621c3ebead4a5de` is merged and pushed; all 490 committed
inputs match the gate. Its exact Quality run `41921359337` succeeded on macOS,
Linux and Windows. Source CI does not close the native limitations above.
See the [axis record](../testing/records/2026-11-05-file-scroll-axes.md).
The saved-knowledge integration above has its own package, gate and acceptance record.

## 2026-11-05: file workbench and renderer stack reduction

The native file pane defaults to browsing, with retained, mutually exclusive file/transfer
settings, visible batch and queue entries, and compact editable paths during review.
Production and layout fixtures share the same height budget. The three registered theme
families use the same semantic component styling.

The final local gate passed 2,036 ordinary Rust tests / 23 ignored, 10 rustdoc checks,
and 128 Python tests run / one skipped, with formatting, strict Clippy and dependency policy.
All 490 recorded build/gate inputs match. The final macOS package covers selected appearances
across all three families, retained drafts, English 900×900 review/cancellation, verified
upload/download contents and real queue counts. Earlier six-appearance captures remain
separate. Non-inlined Workspace helpers reduced the measured debug entry frame from
1,101,856 to 62,208 bytes without increasing CI stack limits.

Two production-Workspace tests pass pixel/line scrolling after a real upload at 900×900
and 900×580. A later native run of the unchanged final package at 900×900 demonstrates
reversible row and column movement after upload: `down` at the top did not move,
`up` moved both axes, and another `down` returned. The received event fields,
physical-device direction, multi-axis interaction and unique cause of earlier attempts remain unknown.
Final native 900×580 geometry, the complete appearance/language/size matrix and native
Windows/Linux acceptance remain open.
Feature commit `5d676b97683af3e5060c448fe9f5f61d81bf38b9` is merged and pushed.
Its exact Quality run `41907439739` passed macOS, Linux and Windows; app counts are
848, 848 and 839 passed respectively, with two ignored on each platform.
All three logs contain passing results for both prior failed scenarios and both new
post-upload wheel tests. Controlled OpenSSH interoperability passed on macOS/Linux;
the workflow does not run that step on Windows. This closes source-CI acceptance for
that commit, not desktop or release acceptance.
See the [file guide](FILES_WORKSPACE.md) and [evidence record](../testing/records/2026-11-05-native-file-workbench.md).

## 2026-11-05: native workspace navigation

The workspace now separates global actions from the session strip, provides a saved-connection
and host-information rail, and uses compact completion controls with a retained multiline command.
The three theme families continue to share the same layout. Narrow-window AI/sidebar cooperation
preserves entities and drafts; activating a saved row resolves its UUID and current route/trust binding.
A modal returning to navigation hidden by resizing receives inert workspace focus instead of terminal
focus. Tool and sidebar selections expose accessible toggle states.

The final local gate passed 2,026 ordinary Rust tests (23 ignored), 10 rustdoc checks (one compile-only),
128 Python tests with one skip, strict formatting/Clippy and dependency policy. The initial independent
review's two P2 findings have identical-test negative/passing controls and a clean source re-review.
Native evidence distinguishes the first package's six theme/appearance captures at 1440×900 and limited
Lavender 900×580 paths from the fixed package's 900×900 focus/AX checks and 1440×900 capture.
Four wrong-application captures are explicitly excluded. Full native platform acceptance, the final
theme/language/size matrix, navigation keyboard-tree interaction and the complete Files redesign remain
open. See the [workspace guide](NATIVE_WORKBENCH.md) and [exact verification record](../testing/records/2026-11-05-native-workbench.md).

## 2026-11-04: theme families and reviewed management

The current implementation provides native Frost, Graphite and Lavender families, each with independent System/Light/Dark appearance. A registry supplies picker metadata, component tokens and terminal defaults; persisted unknown IDs survive fallback. Normal theme changes preserve sessions and drafts. Saving still advances the configuration revision, so an old configuration-bound review may need to be prepared again. See [theme preferences](THEME_PREFERENCES.md) and [actual verification](../testing/records/2026-11-04-native-themes.md).

Local knowledge search/reviewed editing/deletion and named tunnel management passed the combined local gate and independent source reviews. The gate passed 2,007 ordinary Rust tests (23 ignored), 10 rustdoc checks (one compile-only) and strict formatting/Clippy. After a Python-only dependency-checker repair, all 120 Python tests ran with one platform skip, and 104 official registry freshness checks passed again. Limited macOS native theme switching, restart persistence and bilingual knowledge input labels were observed. Full native platform/product acceptance, real remote-cancel timeout coverage and the wider HTML workspace layout remain incomplete.

Updated 2026-11-05. Implementation and acceptance are recorded separately. The target remains the [remote SSH requirements](../research/remote-ssh-requirements.md); partial rows retain their remaining requirements. Current engineering and source-CI status is maintained in [HANDOFF](../HANDOFF.md), with original failures preserved in the linked test records. The baseline already includes bounded FILE-04 language highlighting, NET-01 traffic counters and reviewed named-rule execution, and AI-04 capture review with single-entry persistence. The latest work extends the native workspace alongside theme families, local knowledge management and named-rule management. Commit CI and native/platform acceptance retain the explicit boundaries above. The viewport/KDF/observer/test-lifecycle history below is historical evidence and does not replace current-tree verification.

Reviewed in-app [Agent](REVIEWED_AGENT.md) epoch3 and the [MCP session-lifetime fix](MCP_SESSION_LIFETIME.md) passed separate fresh non-author scoped reviews and were precisely imported into the main working copy. The application manually sends every model round and separately reviews each SSH command/file action. Stop, captured-session loss and configuration/context invalidation retire backend authority before queued UI cleanup. The [combined record](../testing/records/2026-10-07-reviewed-ai-mcp-main-integration.md) tracks its own engineering/package checks, exact-commit CI and still-open native boundaries; earlier candidate or b54 evidence does not validate the new combination. A third-party MCP client is outside the requested scope.

Exact b54 has two limited macOS native merge/patch draft-and-save results with complete owned-fixture SFTP readback and independent evidence review. The [native record](../testing/records/2026-10-07-text-merge-patch-native.md) retains the short save viewport, offscreen AX input and unproven keyboard/VoiceOver/full visual matrix. Its [Quality record](../testing/records/2026-10-07-text-main-platform-ci.md) is macOS/Windows success and Linux first-directory-Ask eight-second timeout, root cause unknown. It is not the earlier sync failure.

KeelShell provides an **MCP server for external agents**. Its eight fixed tools bridge explicitly granted desktop SSH/SFTP capabilities; command and existing-file changes require human review in KeelShell. In-app API and local CLI Ask use a separate inference path. The current [external MCP guide](EXTERNAL_MCP.md) distinguishes the earlier seven-tool Claude Code acceptance, the eight-tool owned-client file workflow, and the still-open Codex business workflow and vendor eighth-tool checks. The [file proposal record](../testing/records/2026-10-05-mcp-file-proposals.md) and [native file-review matrix](../testing/records/2026-10-05-mcp-file-review-native-matrix.md) retain their exact scope.

Historical 2026-10-06 checkpoint: the exact public `24a19b954b2634c3f54d9554e5ce9b04a0062e9b` source passed Quality on macOS, Linux and Windows; the [CI record](../testing/records/2026-10-06-local-agent-environment-ci.md) distinguishes source tests and packaging checks from desktop acceptance. Explicit local key environment references and probe admission are included. Reviewed target parameter mappings, transfer idle/EOF repairs and disk observations are integrated in the working copy. The combined-main gate passed 1394 ordinary tests, eight doctests and six Python tests, with separate 11-test OpenSSH and 57-test packaging checks. Native target-parameter and disk acceptance remain open. A later controlled macOS two-upload scene verified simultaneous Running, two fully visible Completed rows, separate full task paths, acknowledged pause/continue, queue reachability, two exact 4 MiB remote contents and independently rechecked owned cleanup. Other transfer modes, minimum-window and other-platform acceptance remain open; see the [native record](../testing/records/2026-10-06-parallel-transfers-native-v5.md). This uncommitted combination does not inherit public CI. See the [combined record](../testing/records/2026-10-06-remote-workspace-main-integration.md).

API request options F, including custom headers and explicit proxies, are integrated following independent review and native macOS checks; earlier C/D/E failures are retained in the [integration record](../testing/records/2026-10-05-ai-request-options-main-integration.md). Connection-library organization, manual dependency workflows, compact file layouts and modal input isolation are also integrated; their tests and native boundaries remain in the corresponding rows below.

Local Ask progress and the two independently reviewed test-only supplements are pushed in `cfac02eab96d1791660bfafeb9bda9552c7f4cfe`; all 260 committed compiler inputs equal the final local gate. That gate passed 1171 ordinary tests, eight doctests, six scripts and both controllers. New MAC15 builds, 57 packaging tests and standard macOS inspection passed. The new actual Codex/owned-SSE Chinese Light window exercised cancellation, a new request and manual suggestion transfer/discard; minimum size and the full native matrix remain open. Exact [Quality37367209582](https://github.com/cyruss648/keelshell/actions/runs/37367209582) attempt1 failed overall: Linux passed, Windows completed ordinary/doc tests but exceeded the extra small-stack controller's total deadline, and macOS acquired no runner. Historical failures retain unknown causes. See the [native partial record](../testing/records/2026-10-06-local-ask-progress-native.md), [CI record](../testing/records/2026-10-06-local-ask-progress-ci.md) and [main integration record](../testing/records/2026-10-06-local-ask-main-integration.md).

| Area | Implemented in this workspace | Evidence / remaining acceptance |
|---|---|---|
| Connection library | Create/edit/copy/favorite SSH profiles, nested folder editing and moves, searchable tags, last 50 successful connections, restorable trash and search; explicit selection with reviewed bulk folder moves, tag add/remove/replace, uniform favorites, trash, restoration, last-batch undo and exact permanent cleanup; password prompt, key path, agent auth; validated JSON import/export UI and APIs; bounded clipboard OpenSSH import for exact Host/HostName/Port/User/IdentityFile/ProxyJump entries and explicitly supplied global Include content, accepting whitespace or `key=value` directives; candidate profiles, routes, source locations and skipped semantics are shown in a confirmation review before saving; the no-session workspace also offers an explicit one-time SSH quick-connect draft; optional encrypted SSH credential save, per-use unlock and explicit unlink | Core persistence/profile tests, direct-route tests, OpenSSH parser and route-import tests, GPUI import/export/review/cancellation, quick-connect and vault-flow tests, actual loopback password authentication and native macOS save/unlock acceptance. Quick connect does not write the connection library or recent list, cannot save credentials, and does not create a reconnect binding; “Save as connection” only opens the persistent editor until its Save action is confirmed. Encrypted credentials are bound to the profile and destination; copying/importing profiles clears local references. OpenSSH import never reads files or executes ProxyCommand; it is not a complete OpenSSH evaluator. Host-scoped Include and credential recovery remain open; bulk operations validate the complete candidate and save once, including hidden selected profiles and jump-dependency checks. Metadata changes retain established SSH sessions, vault entries and host trust. Independent full core and 24 connection-library GPUI tests passed, with additional minimum-window and exact 2 MiB layout probes; native macOS exact two-profile tag approval/readback also passed, while the remaining bulk native paths are tracked separately in the [bulk organization record](../testing/records/2026-10-05-connection-library-bulk.md); rotation and unused-entry cleanup are implemented in the maintenance panel. Folder/tree import includes empty directories; recent history is cleared when a profile destination changes. Core migration and transactional-tree tests, GPUI save/focus regressions and native macOS folder/move/trash/restore/recent flows are recorded in the [organization integration record](../testing/records/2026-10-03-library-socks-integration.md), [OpenSSH import record](../testing/records/2026-10-03-openssh-import.md), and [quick-connect record](../testing/records/2026-10-04-quick-connect.md). |
| Remote terminal | SSH-only transport, ANSI/VT grid, UTF-8/CJK, alternate screen, bounded scrollback, plain-text search with previous/next controls, selection, paste, keyboard/mouse reporting and IME composition contract. Local PTY backend removed. | Emulator tests cover literal punctuation, scrollback and direction cycling; GPUI overlay tests cover the real terminal input path. Native macOS loopback SSH/SFTP is verified. OS candidate-window IME and Windows/Linux desktop acceptance remain open. |
| Workspace | Native GPUI Kit compact workspace with persisted Frost/Graphite/Lavender families and independent System/Light/Dark appearance (System default), semantic colors, Chinese default/English, saved active-window inactive restoration or empty startup, SSH tabs/split, owned transport shutdown, per-session remote panels; separate session strip and saved-connection/host rail, explicit AX tool/sidebar selection, compact command actions and single-row completion controls, file tools with a bounded vertical viewport and a reserved real file row; candidates temporarily fold and later restore the same file panel; live-language rendering for translated tooltip callsites | Native rendering and deterministic GPUI tests; independent review added full destination accessibility labels, compact connection cards with wrapping actions and a constrained AI sidebar, covered by 110 workspace tests; see the [independent review](../testing/records/2026-10-04-independent-workspace-audit.md). Theme migration, conflict/notification behavior, retained entities/drafts and bilingual 900×580 toolbar have tests; exact macOS Dark/Light/System and restart evidence is in the [theme record](../testing/records/2026-10-04-system-themes.md). File controls/footer and workflow actions now fit the measured minimum layouts, and an already-visible converted tooltip retranslates without pointer movement. Fresh independent checks passed 21 file tests with 176 production-theme scenes and 29 workflow tests with 16 layout combinations; fixed approvals and real first rows are verified through renderer geometry and wheel/mouse events. The root completed five remaining static tooltip callsites and independently verified unchanged-pointer EN→ZH→EN plus mutual review exclusion and retained SSH ownership. The native 37px complete Workspace/Files defect prompted the compact fix; its 32 real Files scenes measure terminals at 89.5–284.5px, and 16 full 144px candidate-list scenes measure 100.5–403.5px with wheel access to the final candidate. These are GPUI/TCP measurements; fresh independent review and the new native macOS eight-scene minimum-window matrix passed. The native screenshots give approximate manual terminal heights of 89px for English with AI and 121px for other matrix scenes; the candidate scene is about 100px. Explicit native SFTP completion, last-candidate wheel access and Files restoration passed. Only one echo fixture was connected; monitoring correctly reported rejected exec. Actual OS notification, the full native visual matrix, Windows/Linux native themes and background modal accessibility isolation remain open. See the [file record](../testing/records/2026-10-05-files-responsive-tooltips.md) and [integration record](../testing/records/2026-10-05-workspace-workflows-integration.md). Search stays scoped to the active SSH tab and its retained emulator buffer. The separate native pane candidate now has scoped repaired-package macOS evidence for nested/resizable panes, three keyboard dividers, retained tool selection, focus/merge/close and metadata saving; fresh non-author combined review has passed and Hallmark finish signs only that inspected native subset. Single-window inactive startup restoration is now integrated with the passing 520-input combined gate and fresh non-author source review. Six matching-package AX/JPEG pairs show Chinese, a 67% split and missing-tab selection retained after explicit save and restart; scoped evidence is independently approved as PARTIAL_OBSERVED. Multiple native windows, OS frame positioning, compact OS geometry and the complete native matrix remain OPEN. See the [native pane record](../testing/records/2026-11-05-native-pane-layout.md) and [restoration record](../testing/records/2026-11-05-workspace-startup-restore.md). |
| SSH | Password, private key and agent; explicit server-driven keyboard-interactive/MFA prompts with per-challenge bilingual UI; pinned SHA256 host identity; rejected unknown/changed identity; up to four saved jump hosts with per-hop identity/authentication and route-bound credentials, optional anonymous or username/password SOCKS5 and HTTP CONNECT upstream proxies for each hop, PTY, resize, bounded exec, and bounded exponential retry for transient connection failures | Actual russh loopback integrations, including failure and duplex backpressure cases, plus policy/classification/cancellation tests for retry and GPUI challenge/answer/cancel coverage. Keyboard-interactive answers are zeroized, one-shot, route-bound, never persisted, and cancellation fails closed. External MFA-provider acceptance and native Windows/Linux visual acceptance remain open. Identity, authentication, validation and explicit policy failures are never retried. Proxy passwords remain ephemeral; proxy metadata participates in route identity, credential binding and host trust. Proxy protocol, lifecycle and native verification are tracked in the [upstream proxy record](../testing/records/2026-10-03-upstream-proxies.md). Saved jump routes, cancellation, scoped trust, import dependencies and native macOS loopback acceptance are recorded in the [jump integration record](../testing/records/2026-10-03-jump-integration.md). |
| Remote files | SFTP listing, navigation, read/editor, bounded UTF-8 unified diff preview between the read baseline and the current draft, mkdir, rename, remove, reviewed POSIX permission changes, upload/download of files and reviewed recursive directory trees, and a bounded session-bound transfer queue with chunk progress, cancellation and independently owned parallel jobs; Files offers 1–4 workers with a default of 2; bounded local/remote metadata snapshots and a read-only directory comparison card are available in the file panel; at least 64px is reserved for the header and real first data row, while tools/editor/comparison/transfer cards scroll and full-review Confirm/Cancel stay outside that viewport | Fresh independent re-review passed all 21 file tests, 176 scenes across eleven actual workflow states and a strengthened copied-source probe for fixed approval position, draft retention and a real 28px row. The 176 scenes use production FilesPanel/AssistantPanel with workspace budgets. The compact fix separately passed 32 complete Workspace scenes with real TCP/SFTP Files and 16 actual candidate-list scenes; these are separate from the new actual macOS minimum-window matrix and read-only completion checks, which passed. This native round did not repeat file writes/transfers; complete native keyboard/IME and other-platform acceptance remain pending in the [integration record](../testing/records/2026-10-05-workspace-workflows-integration.md). Protocol tests use real TCP SSH/SFTP, including queue progress, queued cancellation, download content checks and bounded recursive snapshot limits. Upload cancellation can leave a partial remote file; downloads use a new local destination and retain partial output. Ordinary directory plans bind to the original SSH connection and recheck the source; empty folders are retained, static symlinks and unsafe names are refused, and all destinations are new. Limits and protocol evidence are in the [directory record](../testing/records/2026-10-03-recursive-transfer.md) and [comparison record](../testing/records/2026-10-04-directory-compare.md). The diff and directory comparison are local, bounded and read-only: they do not execute a command, send draft content to a service, or apply a patch; missing metadata is `Uncertain`; the card shows summary counts and at most 100 rows. Parallel scheduling is integrated; the [controlled macOS two-upload scene](../testing/records/2026-10-06-parallel-transfers-native-v5.md) verified simultaneous Running, two fully visible Completed tasks, separate paths and queue reachability. Other transfer modes, minimum-window and other-platform native acceptance remain open. FILE-04 now includes the bounded filename-based GPUI Kit editor highlighter for Rust, Python, JSON/JSONC, TOML, YAML/YML and Bash/Shell; unknown, ambiguous and SQL names remain plain text. The full local engineering gate for this slice passes, while syntax-color pixels, IME, VoiceOver, drag/drop, Windows/Linux desktop and other native acceptance remain open; see the [language record](../testing/records/2026-10-23-editor-language-highlighting.md) and [native drag/drop attempt](../testing/records/2026-10-23-file-drop-native-macos.md). Reviewed three-way text conflict merging and strict single-file patch drafts have been imported into the main working copy after independent candidate review; combined main checks and a fresh macOS package structure check passed, while native acceptance remains pending, as recorded in the [text integration record](../testing/records/2026-10-07-reviewed-text-main-integration.md). The [text guide](TEXT_CONFLICT_MERGE.md) documents captured baseline matching, individual conflict choices, byte-preserving drafts and separate complete save approval; the core layer provides a bounded SHA-256 digest and review-token plan; the file panel now collects content and executes explicitly reviewed bidirectional directory merges, preserving destination-only entries, rechecking both whole snapshots before writes and each source/target before atomic file replacement and hash readback. Limits are 64 MiB/file, 256 MiB/both sides and 128 KiB review text; static links, unsafe names and type/case conflicts fail closed. This is not a tree transaction or remote compare-and-swap; see the [merge execution record](../testing/records/2026-10-04-directory-sync-execution.md). reviewed chmod is limited to explicit POSIX mode bits, revalidates the target and parent directories before `SETSTAT`, reads the mode back after acknowledgement, and refuses symbolic links. Pause and explicit resumption are described below. |
| Session reconnection | Manual reconnection in the original tab; optional bounded automatic recovery for transport loss or keepalive timeout, rebuilding the full route. Fresh session identity, retained bounded history, explicit authentication continuation, reviewed command rebinding and previous tool-panel snapshots | Default manual. Normal shell exit, explicit disconnect, unknown failures and local close never automatically reconnect. No command, file operation, process signal or tunnel is replayed. Dirty previous snapshots require consent tied to the exact draft. Controlled protocol/GPUI/macOS evidence and final CI are tracked in the [reconnection record](../testing/records/2026-10-03-reconnection.md); this does not restore remote processes or prove all native platforms. |
| Transfer control and resumption | File and directory transfers support requested/acknowledged pause, continue on the original SSH session, and cancellation. Explicit file/directory resumption verifies source and existing destination content, presents a read-only plan for review, and revalidates before appending. A failed transfer in the same active session can produce a new read-only recovery proposal; the user must review and confirm it before any write. After reconnecting or restarting, users can select the source and partial destination again and approve a new plan | Real SSH/SFTP protocol and GPUI behavior tests cover progress, pause acknowledgements, cancellation, session isolation and content conflicts. Recovery tests prove that only failed, current-session transfer operations can produce a proposal; list/plan operations, completed/cancelled operations, busy/pending panels and stale session tokens are rejected. A paused task retains its worker slot and path reservations; independent jobs can continue within the concurrency limit, while conflicting jobs retain their order. Mismatched content is refused; cancellation or failure can leave partial output. Four real OpenSSH 10.3 interoperability tests passed locally on macOS, including file/directory resumption, acknowledged pause and replaced-file rejection. The macOS/Linux CI steps passed; Windows directory-download path handling was corrected after the first CI exposed an incomplete drive-prefix lookup; all three platforms passed Quality on fix commit `7f95c46`. Windows does not run this OpenSSH script. Parallel scheduling passed the combined-main gate and the controlled macOS two-upload/pause/continue scene. Native cancellation/isolation-risk checks, other transfer modes and other platforms remain open. Automatic queue restoration and unattended resumption remain open. See the [transfer verification record](../testing/records/2026-10-03-sftp-resume.md) and [recovery proposal record](../testing/records/2026-10-04-transfer-recovery.md). |
| File conflict safety | Editor checks previously read content and uses atomic replacement, preserving the old target until commit. Ordinary queued single-file uploads stream to exclusive same-directory temporary files before atomic publication; ordinary directory transfers exclusively create new files and directories. Explicit resumption appends only after validating the existing prefix, with source/target checks repeated during execution | Cancelling an ordinary atomic upload can leave a temporary file when cleanup is unconfirmed; directory and explicit resumption jobs can retain partial output. Editor content checks followed by rename are not remote compare-and-swap. Network failure can make final outcome unknown and can leave an identifiable temporary file. Ownership/ACL/special bits are not preserved. |
| Monitoring | Linux CPU/memory/load/uptime/disk capacity/network counters, per-device disk throughput and request timing, in-flight I/O observations, paginated process list, identity-checked SIGTERM review, on-demand listening TCP/UDP socket diagnostics, and explicit remote TCP connect probes | Missing, malformed or reset disk samples are shown as unavailable; device and boot identities constrain rate calculations. Independent parser, SSH loopback and controlled GPUI checks passed for disk observations, with separate genuine Linux kernel samples; the combined-main gate passed while native disk-monitor acceptance remains open. See the [disk monitoring guide](DISK_IO_MONITORING.md). Socket tests cover fixed `nc -z` probes, endpoint validation and platform/command failures. A successful probe only confirms a TCP handshake from the remote Linux host; application health, UDP and other OS adapters remain open. |
| Tunnels | Actual local and remote TCP forwarding plus loopback-only SOCKS5 CONNECT for IPv4, IPv6 and remote-resolved domains, visible listener URI, per-row stop and aggregate status, runtime send/receive byte totals, owned stop/disconnect cleanup; saved-connection named rules can be explicitly reviewed and started through the same executor; non-sensitive runtime snapshots support explicit restart inspection and fresh reviewed recovery | Real TCP/SSH forwarding and SOCKS protocol/resource tests, including cumulative direction-aware payload counters and a GPUI proxy byte-echo row check. Each active or stopped row displays runtime bytes from the listener side toward the other tunnel side and bytes back; remote forwarding waits for established relay tasks when closing, and SOCKS negotiation bytes are excluded. Normal stop keeps the shared SSH session; exceptional channel-cleanup timeout disconnects it, with bounded same-socket shutdown fallback. Named rules have StateStore persistence, active-connection filtering, deletion guards, state/rule/connection-bound review plans, split/reconnect binding propagation, explicit preview/confirmation and rule ID on the runtime row. Reviewed create/edit/delete UI and rule-specific stop review are implemented. Stop review binds the original runtime owner and exact worker set independently of metadata; unconfirmed cleanup retains deletion protection until confirmed cleanup or original transport closure. Workspace uncertainty propagates to new panels and clears only after authoritative reload/recovery. Runtime snapshots persist only non-sensitive rule/route/auth-target fingerprints, listener observations and cleanup state; recovery rechecks the current rule, connection, route and authentication target, then requires Inspect, Review start and Confirm and start fresh. It never reuses an old session, socket, worker, listener, traffic counter or command. The November 5 repaired package has fresh controlled macOS native evidence with owned Podman/OpenSSH for local/remote/dynamic transfer, cumulative payload counters, cancelled stop review and confirmed active-stream stop with port closure. Stop review and stopped rows retain the allocated listener and its location; dynamic rules have no empty destination, and approval feedback uses a historical receipt. Bilingual field and runtime AX observations are separately recorded, with complete language and assistive-technology matrices still open; each package retains its own evidence. The complete reconnect/management matrix and Windows/Linux native acceptance remain open. See the [management guide](NAMED_TUNNEL_RULE_MANAGEMENT.md), [source record](../testing/records/2026-11-04-net-01-rule-management.md), [runtime recovery record](../testing/records/2026-11-14-named-tunnel-runtime-recovery.md) and [native record](../testing/records/2026-11-05-net-native-acceptance.md). See the [SOCKS record](../testing/records/2026-10-03-dynamic-socks.md), [NET-01 record](../testing/records/2026-10-23-net-01-traffic-accounting.md), [named-rule record](../testing/records/2026-10-23-net-01-named-tunnel-rules.md) and [NET/AI review record](../testing/records/2026-10-23-net-ai-independent-review.md). |
| Commands | Multiline review input; offline snippet create/edit/search/confirmed deletion with stable IDs, descriptions and CSV tags; bounded per-session in-memory history; up to eight background local history/snippet suggestions with keyboard navigation, IME isolation and immutable target/input/source checks | Input admission means queued, not remotely executed. Explicitly saved snippets use local plaintext storage; history and unsent drafts are not persisted. Domain/storage and real GPUI tests cover conflicts, exact multiline bytes, stale candidates and target isolation. Explicit remote PATH and literal-path completion now provides UTF-8 caret replacement with an explicit directory, safe quoting, cancellation and session/cursor isolation; see the [completion record](../testing/records/2026-10-03-remote-completion.md). Opt-in parameterized snippets and independently reviewed batch exec are tracked separately below. Interactive aliases/functions, programmable completion, command-history persistence, recurring schedules and persistent execution recovery remain open. Manual dependency workflows and explicitly reviewed finite schedules are implemented separately below; restarting never restores or replays them. See [design](../adr/0010-command-snippets-and-local-suggestions.md) and the [integration record](../testing/records/2026-10-03-command-snippets.md). |
| Parameterized snippets | Explicit `{{name}}` mode, inferred ordered fields, literal POSIX quoting, explicit empty values, full read-only preview and final source/input/target checks. Expanded commands skip session history by default; supplied values are not stored in the snippet | 20 domain/storage and 4 real `/bin/sh` tests, 9 editor and 6 parameter-panel GPUI tests passed. Actual small viewport, scrolling, bilingual drafts, readonly input, cancellation and review rejection are covered. Quoting is not a sandbox for `eval`, `sh -c` or application option semantics. Final integrated gate, native acceptance and this increment’s CI remain pending in the [verification record](../testing/records/2026-10-03-parameterized-snippets-batch-exec.md). |
| Batch commands | Explicit selection of 1–32 already authenticated SSH sessions; immutable command/target review, restricted per-target metadata markers (`{{name}}`, `{{host}}`, `{{port}}`, `{{user}}`, `{{endpoint}}`), explicit named values for each selected target, 1–8 concurrency, 1–300 second per-target deadlines, independent exec channels, per-target bounded stdout/stderr and exit/rejection/not-started/unknown outcomes; stop-pending-on-failure and cancellation; bounded persistent audit summaries | 14 real TCP SSH batch tests and the workspace integration test for distinct rendered targets passed. Templates are compiled locally, reject unknown markers and unsupported quoted contexts, render only non-sensitive saved-route or one-time-session metadata, and show the final command for every target before confirmation. The integration test proves no request before confirmation, distinct commands at two loopback peers, and empty interactive terminal histories. Jobs do not inherit PTY cwd or temporary shell environment, inject terminal input, automatically reconnect or retry. Cancellation cannot establish remote termination; exceptional channel cleanup may close the shared connection. Results stay in the current workspace. For ordinary batches, the completion ledger stores a digest of the source plus rendered target bindings, saved profile IDs when available, counts and policy flags; custom-parameter batches suppress the entire persisted audit, including derived digests, and retain values and rendered commands only in memory; it retains at most 500 validated records and does not store command text, output, endpoint or credentials. Final gate/native/CI status is tracked in the [batch record](../testing/records/2026-10-03-parameterized-snippets-batch-exec.md), [batch/diff record](../testing/records/2026-10-04-batch-audit-diff.md), and [per-target template record](../testing/records/2026-10-04-reviewed-batch-templates.md). Per-target custom values use the existing literal quoting grammar and immutable review bound to the original authenticated connection; limits and exact evidence are in the [target parameter guide](TARGET_PARAMETERS.md) and [root integration record](../testing/records/2026-10-06-target-parameters-main-integration.md). Manual dependency workflows use a separate panel and transient receipts, described below. |
| Dependency workflows | Manual GPUI editor for 1–128 transient tasks, up to 32 already authenticated captured SSH targets and 32 direct prerequisites per task; complete source/rendered command, destination/route, prerequisite and option review, with explicit parameter values shared by tasks using the same target; concurrency 1–8, deadlines 1–300 seconds and failure policy; per-task states and bounded stdout/stderr, hide/reopen and explicit cancellation | Human confirmation validates the complete review and exact captured connection before execution. Only complete successful exits release dependents; failed/unknown/skipped prerequisites block downstream admission, with optional continuation of independent branches. A replacement connection to the same endpoint cannot inherit approval. Fresh layout-fix re-review independently passed all 29 app workflow tests, formatting, x.y policy and strict workspace/all-targets Clippy; its actual mouse-event cases cover sixteen size/theme/language/AI combinations and held-run hide/reopen/cancel without replay or PTY injection. The earlier original-freeze review separately passed 27 app workflow, 12 session workflow and nine system OpenSSH tests, plus a copied-source 128-task/32-target input/terminal-receipt probe; those results are not reused as acceptance of the later fix. Executable tasks, commands and outputs stay in the current workspace. Separately, bounded persistent read-only task history stores only fixed outcomes, UUIDs and times, including finite-schedule occurrences; it excludes commands, output, endpoints, parameters and recovery authority. Restart does not restore or replay a task, and profile sync excludes this device-local history. Cancellation does not prove remote termination. Native macOS reviewed and executed a two-task dependent fixture plan, collecting success 0 and failure 7 with Chinese and escaped-control output; this does not prove native failed-prerequisite blocking or maximum scale. Custom parameter mappings use the exact workflow target union and remain transient. Their fresh independent source, GPUI, TCP and OpenSSH checks, root focused tests and combined-main gate passed; native target-parameter acceptance remains open. Explicitly reviewed finite scheduling and bounded read-only task-result history are integrated; their exact scopes and remaining native/CI acceptance are in the [history guide](WORKFLOW_HISTORY.md) and [task integration record](../testing/records/2026-10-06-task-audit-main-integration.md). Automatic retry/reconnect/replay, persistent execution recovery, recurring scheduling and complete native acceptance remain open. See the [guide](DEPENDENCY_WORKFLOWS.md), [UI record](../testing/records/2026-10-05-dependency-workflow-ui.md) and [integration record](../testing/records/2026-10-05-workspace-workflows-integration.md). |
| AI | Compatible Chat Completions, explicit Responses and Anthropic Messages providers; selected/visible context, redaction and byte budget, exact protocol-specific JSON preview, manual send; response text and reviewed shell proposals | Named profiles, default selection, presets, cancellable discovery/probe/chat, revision-safe settings, ephemeral keys and explicit encrypted save/unlock/unlink are integrated. Anthropic uses `/messages`, `x-api-key`, `anthropic-version: 2023-06-01`, bounded `/models` cursor discovery and text-only assistant parsing; thinking/tool blocks never become actions. Changed endpoints/protocol suffixes clear old keys and references; vault operations never initiate network requests. Traceable diagnostic plans extract bounded closed shell blocks only after an explicit action, bind every step to the selected context/session, and return it to the existing command review path; see [ADR 0018](../adr/0018-ai-diagnostic-plans.md), [Responses ADR](../adr/0029-ai-responses-transport.md) and [Anthropic ADR](../adr/0030-anthropic-messages-transport.md). Local core, loopback HTTP and GPUI tests passed. Optional output-token limits and declared context-window admission now bind to exact protocol JSON, with conservative local byte estimates and cancellation/revision isolation; see the [token record](../testing/records/2026-10-04-ai-token-limits.md). Custom headers and explicit HTTP(S)/SOCKS5 proxies are integrated; ephemeral, environment-reference and encrypted-vault values are bound to exact request review with whole-draft secret protection. See the [API request-options guide](AI_REQUEST_OPTIONS.md) and [integration record](../testing/records/2026-10-05-ai-request-options-main-integration.md). Protocol-specific non-default reasoning/sampling controls and exact request review are integrated; see the [inference guide](AI_INFERENCE.md). The finite [reviewed Agent](REVIEWED_AGENT.md) inference/action/result loop is integrated: every model request and SSH/SFTP action requires separate human review, with captured-session and configuration/context revocation. The AI-04 core slice now provides explicit-selection source bindings, bounded redacted knowledge/timeline/runbook previews and local search; the GPUI app provides a local preview with immutable capture metadata, default unknown review state, explicit completed/failed confirmation buttons and Markdown preview. Unknown and incomplete results retain only safe status markers, source metadata is rejected before selection, and domain outputs have no generic deserialization path. Single reviewed session captures now persist through the StateStore with source/session binding, stale conflict protection, controlled wire loading and unknown-write handling. Conflict and unknown states provide an explicit background reload/reconcile action that clears the old review and requires a fresh preview; it never replays the old save. Local search, entry editing and deletion now use explicit snapshot-bound review and serialized StateStore persistence, with stale controls and reload revocation covered by tests. See the [knowledge library guide](AI_KNOWLEDGE_LIBRARY.md) and [current record](../testing/records/2026-11-04-ai-knowledge-library.md). Saved knowledge can be explicitly attached to Ask with full request review, current-record validation and revocation; controlled macOS loopback delivery preserves the original historical records. See the [knowledge context guide](AI_KNOWLEDGE_CONTEXT.md) and [current evidence](../testing/records/2026-11-05-ai-knowledge-context.md). The knowledge-context feature is bound to main commit `7625ed3`; its exact Quality run `41933498562` succeeded. Real vendor delivery, bulk organization and the complete native platform matrix remain open. New Agent native workflows, supplier-cloud/account acceptance and the complete platform matrix remain open. External existing-file proposals use the separate reviewed MCP path described above. |
| Data storage | Versioned strict schema, secret-free metadata, atomic local write, permissions checks, optimistic revision/lock protection; separate Argon2id + XChaCha20-Poly1305 credential vault with whole-manifest authentication, profile/role-bound entries and authenticated snapshot conflict checks | Core tests include empty-vault authentication, tampering, symlink/permission failures, stale writers and transactional size limits. SSH and AI save/unlock are integrated. Authenticated inspection, master-password rotation and confirmed unused-entry deletion are covered by real file and GPUI tests; see the [maintenance record](../testing/records/2026-10-03-vault-maintenance.md). Unix files are owner-only; Windows inherits the user-directory ACL. Valid historical vault replay after restart is not detected. Encrypted profile sync through an explicitly selected shared/mounted directory is integrated with authenticated ciphertext, reviewed conflicts and tombstones; its excluded data and native boundaries are recorded below. Backup rotation/recovery, schema-upgrade rollback and automatic multi-process merge remain open. Saved-reference checks and vault writes are separate operations; concurrent external drafts are outside the transaction boundary. |
| Platforms/delivery | Public [GitHub repository](https://github.com/cyruss648/keelshell), six native runner targets for macOS/Windows/Linux on x64/ARM64, x.y direct dependencies and locked resolved versions; white-background ICNS/ICO/hicolor assets, package validation, tag-triggered release pipeline and in-app release discovery/download verification | The six-target Release matrix passed its quality/build/package/archive gates on build commit `7293458`; the latest directory comparison fix passed [Quality 37181528476](https://github.com/cyruss648/keelshell/actions/runs/37181528476) on macOS 26, Ubuntu 24.04 and Windows 2025. The in-app panel verifies release assets and SHA-256 in a private temporary directory; an explicit install action now hands the verified manifest to a bounded cross-platform helper with rollback and restart. Persisted Daily/Disabled/Weekly checks, a delayed startup, bounded failure backoff and optional background verified downloads are implemented; download defaults off, while installation always needs explicit confirmation. Painted actions are bound to the displayed release, stage or request identity. The final combined engineering gate and limited macOS update-setting/SSH interaction passed; actual release-payload download and installed-directory update acceptance remain open. See the [update policy](AUTOMATIC_UPDATES.md) and [combination record](../testing/records/2026-10-08-update-toolbar-main-combination.md). Native Windows/Linux GUI acceptance, signing/notarization, permissions and installed-directory update acceptance remain open. Signing requires a compatible package/receipt trust contract before signed artifacts can enter the updater. |
| Client-side archive transfers | Reviewed ZIP/tar.gz packed uploads and downloaded extraction with complete manifests, source revalidation, bounded codecs including a strict PAX subset, and preservation of existing targets; macOS/Linux atomic no-replace extraction and Windows handle-bound source review, private staging and no-replace publication with enabled controls | The [archive guide](ARCHIVE_TRANSFERS.md), [client record](../testing/records/2026-11-15-reviewed-archive-transfer.md), [PAX record](../testing/records/2026-11-15-archive-tools-pax-integration.md) and [local backend record](../testing/records/2026-11-15-windows-local-backend.md) track implemented scope and engineering/source approvals. Windows platform/session strict cross Clippy and four AMD64 PE32+ test links passed; Windows native filesystem/GUI execution remains NOT_RUN (0). The final Linux arm64 selection passed 252 local backend/codec tests with no failures or ignores; it does not establish GUI, x64 or independent peer acceptance. Full native interactions, IME/accessibility and release acceptance remain open. |
| Advanced remote workflows | Bounded Linux socket/TCP probes plus explicitly reviewed remote system DNS, verified TLS/certificate and HTTP(S) HEAD status/timing diagnostics through captured SSH; reviewed server PATH observations, two-stage reviewed server ZIP/tar.gz packing with full readback, and bounded reviewed Zmodem on the existing SSH PTY with per-file save receipts and a distinct missing-OO result | The integrated protocol path uses POSIX/Python 3.8+ with a supervised eight-second worker and a ten-second SSH envelope, validated credential-free inputs, cancellation and route/session revocation. Actual owned SSH/TLS/HTTP/DNS tests and a limited nonauthor review passed, and the combined-main engineering gate passed; exact new CI and native acceptance retain their separate boundaries in the [main integration record](../testing/records/2026-10-07-remote-protocol-main-integration.md), [original protocol record](../testing/records/2026-10-06-remote-protocol-diagnostics.md) and [guide](REMOTE_PROTOCOL_DIAGNOSTICS.md). The [server packing record](../testing/records/2026-11-15-server-archive-integration.md) and [bounded Zmodem record](../testing/records/2026-11-15-bounded-zmodem-farewell.md) bind their engineering gates and scoped nonauthor approvals. Direct PTY strict OO interoperability remains HOLD/PARTIAL; a missing-farewell result is not strict Finished. PATH observations do not authorize the separate [version and stream checks](ARCHIVE_TOOL_INSPECTION.md#versions-and-stream-checks). That increment passed its engineering gate, 16 real OpenSSH tests, Linux arm64 helper/Python checks and scoped nonauthor reviews; its native desktop acceptance remains NOT_RUN. See the [tool validation record](../testing/records/2026-11-15-archive-tool-validation.md). Wider remote Linux permissions and older Python runtimes, UDP, remote Windows adapters, wider/custom authenticated protocol requests, full native interactions, user relay and repeatable performance gains remain open. Encrypted profile sync has separate acceptance below. |

## Implementation and remaining acceptance

Three registry-driven theme families, independent light/dark/system preferences, the navigation rail, separate session strip and browse-first Files layout are implemented with the scoped native evidence above; full native geometry and scrolling acceptance remain open. The independent `keelshell-mcp` stdio companion connects authenticated desktop IPC to real SSH/SFTP handles, cached monitor samples and desktop review. Eight fixed tools remain disabled without an explicit grant; existing-file replacements require independent desktop review. Source independent review and the earlier integrated963 ordinary+8doc gate passed. Earlier native macOS checks used an owned stdio client and isolated SSH/SFTP service to verify selected text, files, forbidden requests, approval/rejection, running revocation and disabled restart; installed Claude Code's earlier seven-tool authorized workflow passed its separate independent review. Actual Codex MCP, vendor calls to the new file-change tool, final release packaging and Windows/Linux native acceptance remain open; see the [authorized client record](../testing/records/2026-10-05-claude-authorized-mcp.md), [bridge record](../testing/records/2026-10-04-mcp-desktop-bridge.md) and [guide](EXTERNAL_MCP.md).

Codex CLI and Claude Code Ask profiles, capability checks, exact stdin review, cancellation and backend/path-bound encrypted credentials are integrated. Releases are not restricted by version number; each CLI must report a strict three-component numeric version and pass effective capability, isolation and protocol checks. The local CLI gate passed929 ordinary+8doc and47 packaging tests; new independent core/app and process reviews passed. Native macOS windows exercised both installed CLIs against owned loopback SSE, complete answers, manual suggestion transfer, cancellation and restart key loss. See the [record](../testing/records/2026-10-04-local-agent-ui.md). These are explicit API-key Ask adapters without subscription/OAuth reuse or CLI tools; editable time/output/answer budgets are integrated with the [limits record](../testing/records/2026-10-05-local-agent-limits.md). Bounded lifecycle facts passed the main gate and the partial new macOS check described above; they contain neither supplier text nor executable steps. Explicit key environment references are integrated and passed source CI; reference metadata contains the variable name, while the value is read only after a user action and remains ephemeral. Explicit user-selected absolute working directories are integrated with directory-identity checks, fixed bootstrap and pre-send review; default execution still uses an empty isolated directory. The reviewed Agent loop is implemented in KeelShell while supplier CLI tools remain disabled. Reusing a CLI subscription/login identity is not implemented: current calls use explicitly supplied API credentials, and an effective pre-session isolation proof is still required before enabling a login mode. Arbitrary environment/config/hooks/tools forwarding is not enabled. Supplier/account acceptance and Windows/Linux native CLI/GUI remain open; see the [working-directory guide](LOCAL_AGENT_WORKING_DIRECTORY.md) and [Agent guide](REVIEWED_AGENT.md). A general client for other MCP servers is explicitly outside this scope. Requirements, ordering, proof boundaries and references are in the [design and agent plan](DESIGN_AND_AGENT_PLAN.md) and [design library](../design/README.md). Local version/help probes prove installed binaries only, not account or model access. The Codex0.175.0 startup-wire compatibility is limited to the [2026-12-10 native record](../testing/records/2026-12-10-macos-codex-0175.md); it sends no tools and uses a controlled loopback inference service.

## Evidence rules

The initial local-agent source CI passed on macOS/Linux but its Windows self-hosted process controller failed with `STATUS_STACK_OVERFLOW`. The pipe buffers now use direct heap allocation, with future-size limits and an additional complete-controller run on an explicit 2 MiB stack. Commit `be9590f2` passed its Windows native CI, including both complete controllers,914 ordinary+8doc; the integrated local gate passed964 ordinary+8doc. The same workflow failed on Linux due to a separate existing MCP error-response timeout, also reproduced once in40 local probes, so its overall result remains failed. See the [stack regression record](../testing/records/2026-10-04-local-agent-windows-stack.md); this does not establish Windows supplier CLI or native GUI acceptance.

- A successful SFTP call proves the protocol acknowledgement observed; it does not establish durability after remote power loss. “Paused” is shown only after the transfer worker acknowledges the pause and any in-flight writes have been acknowledged. Resumption verifies content but does not provide exclusive control against an external writer.
- OpenSSH interoperability uses a separate disposable localhost server with generated keys and strict host pinning. The four transfer tests have existing macOS/Linux CI evidence in the [transfer verification record](../testing/records/2026-10-03-sftp-resume.md). A fifth completion test passed locally with all four transfer tests; its own CI evidence is tracked in the [completion record](../testing/records/2026-10-03-remote-completion.md). This does not establish Windows OpenSSH compatibility or native desktop acceptance.
- The GUI fixture is a disposable, loopback-only SSH/SFTP server. Its echo terminal does not execute OS commands. It cannot establish arbitrary production-server compatibility.
- The AI can return suggestions only. Terminal output and file contents never grant it permission. Editing the provider, prompt, key or captured session invalidates the reviewed request and stale results.
- Local macOS evidence does not imply Windows/Linux native success. Platform-specific gaps remain tracked until run on those platforms.


2026-10-06 later native scope: the combined main implementation passed a
controlled macOS two-target parameter batch and same-target dependency workflow
with four exact exit-zero server receipts and verified prerequisite ordering.
Real production SSH collectors yielded 136 post-precheck Linux VM samples;
per-device selection and explicit refresh while paused were observed. Result
state survived Chinese/English and System/Light/Dark changes in a limited small
window. This is separate from full native platform, minimum-window, accessibility
and timed pause acceptance. See the [limited native record](../testing/records/2026-10-06-target-parameters-disk-native.md).


### 加密配置同步：已整合实现与剩余验收

SYNC-02：显式选择共享/挂载目录，双客户端读取并逐项审核后发布认证密文。离线冲突、删除墓碑、版本回放拒绝、待发布恢复和二次确认解除关联已实现；不含云账户、认证/vault/私钥路径/主机信任/AI/历史。目录需提供全局文件锁与原子替换，最终一致缓存不能等价验收。作者源码门禁、最终双语 UI 验证、保存队列反例/修复与 macOS 标准包结构检查已通过；新的非作者源码复核修复路线认证引用、文件夹映射与删除时间，独立完整1,276普通/8doc/6Python、严格检查及新macOS结构检查通过，见[独立记录](../testing/records/2026-10-06-profile-sync-independent-review.md)。已与逐目标参数、有限定时和设备本地任务结果审计整合到主线，组合工程检查通过；真实跨机器挂载目录、最终一致文件同步器和完整三平台原生仍待完成。详见[产品设计](PROFILE_SYNC.md)、[原候选记录](../testing/records/2026-10-06-profile-sync.md)和[主树整合记录](../testing/records/2026-10-06-sync-schedule-main-integration.md)。历史平台失败及其未知根因保留在各自记录，不以主线实现或本机通过关闭。

## Background update policy and session toolbar — 2026-10-08

The main implementation adds saved daily/off/weekly checks, a 60-second startup delay, bounded failure backoff, manual priority, optional background verified downloads and ongoing checks while a package is ready. Cancelling an active replacement request preserves the earlier verified package; discarding it is an explicitly labelled idle-Ready action. Captured release/stage/request identities prevent stale painted controls from authorizing replacements. Session tabs have bounded titles, fixed close controls, horizontal scrolling, explicit navigation and compact toolbar icons. The final 800-input gate passed 1,731 ordinary Rust tests, 10 rustdoc tests, six Python tests, strict checks and both complete 626-phase controllers; 22 ignored tests were not run. The matching standard macOS package and limited wide-window settings/SSH/draft-preservation flows have separate evidence. Actual native minimum-window, signing/notarization, downloaded release installation/rollback, Windows/Linux desktop and whole-app quit bounds during long extraction remain open. See the [policy guide](AUTOMATIC_UPDATES.md), [candidate history](../testing/records/2026-10-08-automatic-update-policy.md) and [combination record](../testing/records/2026-10-08-update-toolbar-main-combination.md).
