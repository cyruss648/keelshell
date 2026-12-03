# Prior39d CI evidence capsule — Quality pending

This capsule binds saved CI evidence to engineering source
`39d9041f350e30788b39121959d2ae7f7efea043`, push attempt 1.
Halley's completed independent review is
**APPROVE_LIMITED_WITH_REVIEW_CORRECTIONS_QUALITY_PENDING**:
9,731 saved assertions and eight controls passed; P0/P1/P2=0, P3=2.
The reviewer is closed. Current feature source, its full gate, native acceptance,
installation, release and complete product acceptance are outside this capsule.

The latest **saved** Quality observation is **2026-11-17 09:48:08.823250 UTC**:
run `44053769445` was `in_progress`, conclusion null. Ubuntu and macOS job
metadata were completed/success; Windows remained in progress.
Windows and macOS Quality test counts are **UNVERIFIED**. No final Quality run
log ZIP or final artifact inventory is present. This is a bounded historical
snapshot, not a claim about the run's present state.

| Available exact-source evidence | Recorded result |
| --- | --- |
| Ubuntu Quality subset | 96 ordinary Rust groups: 3,462 passed, 0 failed, 69 ignored; 15 rustdoc passed in six groups |
| Ubuntu Python main | 526 run, 3 skipped, 0 failed; quiet output lacks complete per-name identities |
| Ubuntu real OpenSSH / forwarding | 18 / 6 passed |
| Windows API `44053769378` | completed/success; Python 111 run, 3 skipped; one Rust capture replay passed |
| Windows SSH `44053769444` | completed/success; Python 96 run, 1 skipped; one real SSH Rust case passed |

The two P3 findings remain explicit. The first polling interval was
**77.744172 seconds**, exceeding 60 seconds; the original deadline was retained.
Two collector-derived Ubuntu group headers are wrong. Use the canonical
`review/inventories/ubuntu-rust.json` inside the archive: declaration line 3475
belongs to `archive_pax` (40 rows), and declaration line 5359 belongs to
`transfer_idle_eof_independent` (eight rows). All 3,546 names, statuses, row
line numbers and totals agree with the collector. Its originals are unchanged.

Windows SSH seal **HOLD / terminal_proven=false** is retained. The 20 non-master
originals naturally exited 0×14, 255×5 and 1×1. The master exited **125 during
cleanup**, with natural terminal false. Cleanup PASS does not establish an
all-natural exit0. API isolated SSH remains **skipped**, API direct SSH and
native GUI remain **UNRUN**, and the owned-sshd outer observed exit remains null.

`originals.tar.gz` and `manifest.json` are the parent's immutable deterministic
seal: **349 regular members, 22,099,265 logical bytes, 11,124,546 archive bytes**.
Archive SHA-256:

```text
a166a371bcecc34d4fe0f971b68b54e6fe1a4fcd78355a7ac26aab8de82b1e43
```

It contains collector originals and Halley's final supplement, including
`review/decision.json`, `review/report.md`, `review/independent-assertions.json`,
the corrected inventories and saved verifier receipts. Historical preliminary
reports and failures remain historical; the final decision supersedes their
pending-review text and preliminary group attribution. Five raw ZIPs contain
118 file members. All CRCs, lengths and hashes verify. The three available
artifact ZIPs match official size, exact source/run identity and SHA-256;
run-log ZIP hashes are local hashes, without an official server digest.

One file is deliberately excluded:
`collector/source/777-git-blobs.batch`, **19,357,605 bytes**, SHA-256
`601b324a0fc1c1534c56b3ee4a0285ce779f9b8e02aa3e616264c9c80f77b56e`.
This redundant stream includes complete old Git source bodies, including
private-key marker literals from already-public `crates/keelshell-ai/src/redact.rs`.
Its metadata, original receipt, exact request order and all 777 source bindings
remain. The collector's original 249-entry checksum set was fully verified
before exclusion; this archive retains **248 of those bodies**, plus its
checksum file. The reviewer retains all 99 checksum-covered bodies, plus its
checksum file. Do not claim all 249 collector bodies are archived.

Run the standalone standard-library verifier from the repository root:

```sh
python3 -B docs/testing/records/2026-11-17-mcp-review-scroll-evidence/ci-completion/verify.py
python3 -B docs/testing/records/2026-11-17-mcp-review-scroll-evidence/ci-completion/verify.py --bind-source
# After the parent commits every capsule file, replace FULL_40_CHARACTER_SHA:
python3 -B docs/testing/records/2026-11-17-mcp-review-scroll-evidence/ci-completion/verify.py --bind-source --commit FULL_40_CHARACTER_SHA
```

Default verification reads both archives and ZIPs in memory, checks every
retained member/hash, saved assertions/controls, commit/tree membership proof,
canonical names and result counts. It neither extracts nor executes archived
helpers. It distinguishes saved review assertions from its new capsule checks.
Without `--bind-source`, the excluded body has metadata/tree membership proof
only. `--bind-source` uses bounded read-only `git cat-file --batch` against
the exact old commit, rechecks all 777 bodies and reconstructs the excluded
stdout stream in memory to verify its exact byte hash. It never prints or
persists source bodies and never substitutes current dirty source.
The input aggregate is
`5b5c1d2887d21ecf7e721d212e81f9f64acfe574b6ba32689dd9c6ad0cbb1e12`.

The root is derived as `BASE.parents[4]`. `--commit` accepts only a full
40-character SHA and compares every current capsule file and the complete
committed capsule file set. It makes no current-feature claim. The verifier
writes nothing; JSON goes to stdout. Saved pass proof and its actual bounded
process receipt accompany this README when supplied. The parent's first seal
failure and second seal success remain in
`work/mcp-scroll-ci-seal-20261117/seal-r1/` and `seal-r2/`; this work does not
rewrite or replay either seal.
