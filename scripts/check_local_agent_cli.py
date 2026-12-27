#!/usr/bin/env python3
"""Test two explicitly supplied native CLIs against KeelShell's loopback fixture.

Run on the target OS with cached Cargo dependencies. Follow docs/testing/SHARED_TARGET.md
if the target directory changed source owners. No provider key or login is needed.
Both fixture binaries come from a single locked, offline Cargo build. Two
isolated cases also cancel after the POST but before any response bytes.
Two more cases each require a 401 from the owned fixture with no answer or retry.
Only the inference POST carries the fixture's reviewed input verdict.
"""

import argparse
from contextlib import nullcontext
import ctypes
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import stat
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
AI = ROOT / "crates" / "keelshell-ai"
TEST = "local_agent_cli"
LAUNCHER = "local_agent_directory_process"
AUTH_TEST = "fixture_rejects_missing_substituted_or_competing_authentication"
REVIEW_TESTS = {
    "fixture_binds_sole_user_input_to_reviewed_context",
    "fixture_rejects_spoofed_or_replayed_reviewed_input",
    "fixture_rejects_tools_in_every_inference_envelope",
}
FIXTURE_TESTS = REVIEW_TESTS | {AUTH_TEST}
WINDOWS_MACHINES = {"x64": 0x8664, "arm64": 0xAA64}
REQUIRED_STAGES = {"WorkspaceReady", "CheckingCli", "CliAdmitted", "ProcessStarted",
                   "InputDelivered", "ProtocolStarted", "Finalizing"}
INSTALLED = {
    f"installed_{adapter}_{case}"
    for adapter in ("codex", "claude")
    for case in (
        "ask_uses_no_tools_and_cleans_isolation",
        "cancels_in_flight_and_cleans_isolation",
        "selected_directory_excludes_project_context_hooks_mcp_and_tools",
        "selected_directory_cancels_in_flight_and_cleans_isolation",
    )
}
DENIAL_TESTS = {
    "Codex": "installed_codex_rejects_invalid_credentials",
    "ClaudeCode": "installed_claude_rejects_invalid_credentials",
}
IGNORED_TESTS = INSTALLED | set(DENIAL_TESTS.values())
EARLY_CANCEL = {
    f"installed_{adapter}_cancels_in_flight_and_cleans_isolation"
    for adapter in ("codex", "claude")
}
INFERENCE_ROUTES = {
    "Codex": ("/v1/responses", "gpt-6-sol"),
    "ClaudeCode": ("/v1/messages?beta=true", "claude-sonnet-4-6"),
}
RECEIPT_FIELDS = {
    "kind", "probe_version", "version", "frames", "error", "observed_stages", "diagnostics",
    "text_events", "text_bytes", "text_matches_answer_prefix", "complete_answer", "scratch_removed",
    "selected_directory", "project_hook_or_mcp_program_started", "inference_transport",
    "supplier_model_or_account_used", "synthetic_login_environment", "cancellation_requested", "requests",
}
HEAD_FIELDS = {"method", "path", "inference", "auth_valid"}
INFERENCE_FIELDS = HEAD_FIELDS | {
    "model", "tools", "credential_in_body", "explicit_context_present", "explicit_ssh_selection_present",
    "directory_canaries", "unreviewed_file_canary_present", "reviewed_input_valid",
}
CANCEL_FIELDS = {"cancel_after_text_event", "peer_disconnected_after_cancel"}
EARLY_FIELDS = {"request_complete", "response_bytes_sent", "disconnect_elapsed_us", "retry_observed"}


class CheckFailed(Exception):
    """Only fixed labels from this script are suitable for reporting."""


def require(condition, label):
    if not condition:
        raise CheckFailed(label)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def source_digest():
    inputs = [ROOT / "Cargo.toml", ROOT / "Cargo.lock", AI / "Cargo.toml",
              *sorted(AI.rglob("*.rs"))]
    records = [f"{digest(path)}  {path.relative_to(ROOT).as_posix()}\n" for path in inputs]
    return hashlib.sha256("".join(records).encode()).hexdigest()


def windows_architecture():
    require(sys.platform == "win32", "requires_windows")
    # Windows may run a foreign Python binary transparently. Only claim a
    # native run when the process and host architecture agree.
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.GetCurrentProcess.restype = ctypes.c_void_p
    process, machine = ctypes.c_ushort(), ctypes.c_ushort()
    inspect = kernel.IsWow64Process2
    inspect.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_ushort), ctypes.POINTER(ctypes.c_ushort)]
    require(inspect(kernel.GetCurrentProcess(), ctypes.byref(process), ctypes.byref(machine))
            and process.value == 0, "requires_native_python")
    for arch, value in WINDOWS_MACHINES.items():
        if value == machine.value:
            return arch
    raise CheckFailed("unsupported_windows_architecture")


def verify_pe(path, arch):
    with path.open("rb") as stream:
        header = stream.read(64)
        offset = int.from_bytes(header[60:], "little")
        require(header[:2] == b"MZ" and 64 <= offset <= 65536, "invalid_pe")
        stream.seek(offset)
        require(stream.read(4) == b"PE\x00\x00"
                and int.from_bytes(stream.read(2), "little") == WINDOWS_MACHINES[arch],
                "wrong_pe_architecture")


def native(path, label):
    require(path.is_absolute() and path.is_file() and os.access(path, os.X_OK), label)
    path = path.resolve(strict=True)
    with path.open("rb") as stream:
        magic = stream.read(4)
    if sys.platform == "win32":
        require(path.suffix.lower() == ".exe" and magic.startswith(b"MZ"), label)
    elif sys.platform == "darwin":
        require(magic in (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf"), label)
    else:
        require(sys.platform.startswith("linux") and magic == b"\x7fELF", label)
    return path


def run(label, command, *, timeout=30, cwd=ROOT, env=None, failure_source=None):
    # Neither Rust panic messages nor arbitrary compiler output belong in a receipt.
    try:
        result = subprocess.run(command, env=env, cwd=cwd, stdin=subprocess.DEVNULL,
                                stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE if label == "authentication_denial" else subprocess.DEVNULL,
                                timeout=timeout, check=False)
    except subprocess.TimeoutExpired:
        raise CheckFailed(f"{label}_timeout") from None
    except OSError:
        raise CheckFailed(f"{label}_launch") from None
    if result.returncode:
        # Only emit names chosen from our own inventory. A test failure can
        # include non-UTF-8 output, paths, login markers or provider content.
        allowed = {"installed": INSTALLED, "auth": FIXTURE_TESTS,
                   "early_cancellation": EARLY_CANCEL}.get(label, ())
        if label == "authentication_denial":
            allowed = [name for name in DENIAL_TESTS.values() if name in command]
        lines = result.stdout.splitlines() if allowed else []
        # A nested libtest can interleave messages with the outer test name.
        # Its final failures list still has one indented name per line.
        listed = set()
        in_list = False
        for line in lines:
            if in_list and line.startswith(b"    "):
                listed.add(line[4:])
            else:
                in_list = line == b"failures:"
        failed = [name for name in sorted(allowed)
                  if name.encode() in listed or f"test {name} ... FAILED".encode() in lines]
        if failure_source is not None:
            # A timeout inside GPUI's wait_for hides the caller. Return only
            # the first bounded source line number, never a path or panic text.
            pattern = rb"(?:^|[/\\])" + re.escape(failure_source.encode()) + rb":([1-9][0-9]{0,3}):[0-9]+\b"
            site = re.search(pattern, result.stdout, re.MULTILINE)
            if site:
                failed.append("line_" + site[1].decode("ascii"))
        raise CheckFailed("_".join([f"{label}_exit_{result.returncode}", *failed]))
    if label == "authentication_denial":
        require(result.stderr == b"", "authentication_denial_stderr")
    return result.stdout.decode("utf-8")


def artifacts(output):
    found = {}
    for line in output.splitlines():
        event = json.loads(line)
        if event.get("reason") != "compiler-artifact" or not event.get("executable"):
            continue
        target = event["target"]
        name = target["name"]
        if name not in (TEST, LAUNCHER):
            continue
        require(name not in found and target["kind"] == ["test"] and event["profile"]["test"] is True
                and Path(event["manifest_path"]).resolve() == AI / "Cargo.toml"
                and Path(target["src_path"]).resolve() == AI / "tests" / f"{name}.rs",
                "ambiguous_cargo_artifact")
        found[name] = Path(event["executable"])
    require(set(found) == {TEST, LAUNCHER} and found[TEST] != found[LAUNCHER],
            "missing_cargo_artifact")
    return found


def fixture_env(root, programs, *, before_headers=False, denial=None):
    home, temp = root / "home", root / "temp"
    home.mkdir()
    temp.mkdir()
    # Start with an allowlist. In particular KEELSHELL_OWNED_CLI_CASE would
    # bypass the Rust test's parent that provisions the synthetic login.
    env = {
        "HOME": str(home), "USERPROFILE": str(home), "TEMP": str(temp), "TMP": str(temp),
        "TMPDIR": str(temp),
    }
    if denial is not None:
        require(not before_headers and denial in DENIAL_TESTS, "invalid_denial_suite")
        adapter = "codex" if denial == "Codex" else "claude"
        env[f"KEELSHELL_{adapter.upper()}_EXECUTABLE"] = str(programs[adapter])
        (root / "receipts").mkdir()
        env["KEELSHELL_CLI_FIXTURE_DENIAL_DIR"] = str(root / "receipts")
    else:
        env["KEELSHELL_CODEX_EXECUTABLE"] = str(programs["codex"])
        env["KEELSHELL_CLAUDE_EXECUTABLE"] = str(programs["claude"])
        if before_headers:
            env["KEELSHELL_CLI_FIXTURE_EARLY_RECEIPT_DIR"] = str(root / "receipts")
        else:
            env["KEELSHELL_CLI_FIXTURE_RECEIPT_DIR"] = str(root / "receipts")
            env["KEELSHELL_DIRECTORY_LAUNCHER"] = str(programs[LAUNCHER])
            env["KEELSHELL_PROJECT_CANARY_EXECUTABLE"] = str(programs[LAUNCHER])
    if os.name == "nt":
        env["SystemRoot"] = os.environ["SystemRoot"]
    return env


def check_inventory(output, expected):
    lines = [line for line in output.splitlines() if line]
    require(lines and lines[-1] == f"{len(expected)} tests, 0 benchmarks"
            and sorted(lines[:-1]) == sorted(f"{name}: test" for name in expected),
            "test_inventory_mismatch")


def inference_receipt(data, *, cancel, early):
    """Require the Rust fixture's review of the actual inference body, including nested input."""
    fields = INFERENCE_FIELDS
    if cancel:
        fields = fields | CANCEL_FIELDS
    if early:
        fields = fields | EARLY_FIELDS
    requests = data["requests"]
    require(isinstance(requests, list), "invalid_requests")
    request = None
    for index, row in enumerate(requests):
        require(isinstance(row, dict) and row.get("auth_valid") is True, "invalid_authentication")
        if row.get("inference") is False:
            require(data["kind"] == "ClaudeCode" and index == 0 and row.keys() == HEAD_FIELDS
                    and row["method"] == "HEAD" and row["path"] == "/api/hello",
                    "invalid_health_probe")
            continue
        require(request is None and row.get("inference") is True and row.keys() == fields,
                "invalid_inference_receipt")
        request = row
    path, model = INFERENCE_ROUTES[data["kind"]]
    require(request is not None and request["method"] == "POST" and request["path"] == path
            and request["model"] == model, "invalid_inference_request")
    require(request["credential_in_body"] is False, "invalid_authentication")
    require(request["reviewed_input_valid"] is True, "unreviewed_inference_input")
    return request


def early_evidence(data, request):
    # No requests are allowed after this POST, even during process cleanup.
    require(data["requests"][-1] is request and request["request_complete"] is True
            and request["retry_observed"] is False, "unexpected_early_request")
    elapsed = request["disconnect_elapsed_us"]
    sent = request["response_bytes_sent"]
    require(type(sent) is int and sent == 0
            and type(elapsed) is int and 0 <= elapsed <= 5_000_000,
            "invalid_early_disconnect")
    return {"inference_requests": 1, "request_complete": True,
            "cancel_before_response_headers": True, "response_bytes_sent": sent,
            "protocol_started": "ProtocolStarted" in data["observed_stages"],
            "protocol_completed": False, "error": "Cancelled", "retry_observed": False,
            "disconnect_elapsed_us": elapsed}


def receipt_fields(pairs):
    fields = dict(pairs)
    require(len(fields) == len(pairs), "duplicate_receipt_field")
    return fields


def cases(folder, *, installed=None):
    """Check the original eight cases, or bind early cancellation to those versions."""
    # The Rust tests check wire details and assertions after writing observations.
    # A receipt alone can therefore never turn a failed test run into a pass.
    results = {}
    early = installed is not None
    versions = ({kind: installed[f"{kind}-isolated-cancel"]["version"] for kind in INFERENCE_ROUTES}
                if early else {})
    fields = RECEIPT_FIELDS | {"cancel_before_response_headers"} if early else RECEIPT_FIELDS
    modes = ("isolated",) if early else ("isolated", "selected")
    cancellations = (True,) if early else (False, True)
    require(folder.is_dir() and not folder.is_symlink()
            and len(list(folder.iterdir())) == (2 if early else 8),
            "missing_or_invalid_receipt")
    for kind in INFERENCE_ROUTES:
        for mode in modes:
            for cancel in cancellations:
                suffix = "-before-headers" if early else ("-cancel" if cancel else "")
                name = f"{kind}-{mode}{suffix}"
                path = folder / f"{name}.json"
                require(path.is_file() and not path.is_symlink() and path.stat().st_nlink == 1
                        and path.stat().st_size < 65536,
                        "missing_or_invalid_receipt")
                raw = path.read_bytes()
                data = json.loads(raw, object_pairs_hook=receipt_fields)
                require(isinstance(data, dict) and data.keys() == fields, "invalid_receipt_fields")
                frames = data["frames"]
                require(frames is None if cancel else type(frames) is int and frames > 0, "invalid_frames")
                version = data["probe_version"]
                require(re.fullmatch(r"[0-9]{1,10}(?:\.[0-9]{1,10}){2}", version)
                        and versions.setdefault(kind, version) == version, "inconsistent_version")
                require(data["kind"] == kind and data["selected_directory"] is (mode == "selected")
                        and data["cancellation_requested"] is cancel
                        and data["complete_answer"] is (not cancel)
                        and data["error"] == ("Cancelled" if cancel else None)
                        and data["version"] == (None if cancel else version)
                        and data["inference_transport"] == "owned loopback SSE fixture"
                        and data["synthetic_login_environment"] is True
                        and data["supplier_model_or_account_used"] is False
                        and data["project_hook_or_mcp_program_started"] is False
                        and data["scratch_removed"] is True
                        and data.get("cancel_before_response_headers", False) is early
                        and data["text_matches_answer_prefix"] is (not early), "invalid_case")
                counts = {key: data[key] for key in ("text_bytes", "text_events")}
                require(all(type(n) is int and (n == 0 if early else 0 < n <= 1024 * 1024)
                            for n in counts.values()),
                        "invalid_text_counts")
                stages = data["observed_stages"]
                expected = REQUIRED_STAGES if cancel else REQUIRED_STAGES | {"ProtocolCompleted"}
                # Some CLIs emit protocol metadata before the first response.
                if early and "ProtocolStarted" not in stages:
                    expected = expected - {"ProtocolStarted"}
                require(isinstance(stages, list) and sorted(stages) == sorted(expected), "invalid_stages")
                result = "Err(Cancelled)" if cancel else "Ok(())"
                require(data["diagnostics"] == [f"ResultBeforeClose {{ result: {result} }}",
                                                "CloseResult { result: Ok(()) }"], "invalid_cleanup")
                request = inference_receipt(data, cancel=cancel, early=early)
                canaries = request["directory_canaries"]
                require(request["explicit_context_present"] is True
                        and request["explicit_ssh_selection_present"] is (mode == "selected")
                        and request["unreviewed_file_canary_present"] is False
                        and request["tools"] in (None, [])
                        and isinstance(canaries, list) and len(canaries) == 6
                        and all(marker is False for marker in canaries),
                        "unexpected_context_or_tools")
                if cancel:
                    require(request["cancel_after_text_event"] is (not early)
                            and request["peer_disconnected_after_cancel"] is True,
                            "missing_cancel_evidence")
                results[name] = {**counts, "version": version, "stages": len(stages),
                                 "cancelled_and_disconnected": cancel,
                                 "authentication_verified": request["auth_valid"],
                                 "reviewed_input_valid": request["reviewed_input_valid"],
                                 "cleanup_verified": data["scratch_removed"],
                                 "receipt_sha256": hashlib.sha256(raw).hexdigest()}
                if early:
                    results[name].update(early_evidence(data, request))
    return results


def passed_summary(line, passed, ignored=0):
    filtered = len(IGNORED_TESTS) + len(FIXTURE_TESTS) - passed - ignored
    return re.fullmatch(
        rf"test result: ok\. {passed} passed; 0 failed; {ignored} ignored; 0 measured; "
        rf"{filtered} filtered out; finished in [0-9]+(?:\.[0-9]+)?s", line)


def check_fixture_result(output):
    # A substituted or ignored review test must not be credited to this run.
    lines = [line.strip() for line in output.splitlines() if line.strip()]
    expected = len(FIXTURE_TESTS) + len(IGNORED_TESTS)
    require(len(lines) == expected + 2 and lines[0] == f"running {expected} tests"
            and passed_summary(lines[-1], len(FIXTURE_TESTS), len(IGNORED_TESTS)), "fixture_count")
    passed, ignored = set(FIXTURE_TESTS), set(IGNORED_TESTS)
    for line in lines[1:-1]:
        result = re.fullmatch(r"test (\S+) \.\.\. (ok|ignored(?:, .+)?)", line)
        require(result, "fixture_result")
        remaining = passed if result[2] == "ok" else ignored
        require(result[1] in remaining, "fixture_result")
        remaining.remove(result[1])
    require(not passed and not ignored, "fixture_result")


def check_installed_result(output, *, before_headers=False, denial=None):
    # With a receipt directory the child writes its JSON only to disk.
    # Each single-threaded parent emits its own "ok" after the child libtest.
    lines = [line for line in output.replace("\r\n", "\n").split("\n") if line]
    if denial is not None:
        require(not before_headers and denial in DENIAL_TESTS, "invalid_denial_suite")
        error = "authentication_denial_count"
        remaining = {DENIAL_TESTS[denial]}
    else:
        error = "early_cancellation_count" if before_headers else "installed_count"
        remaining = set(EARLY_CANCEL if before_headers else INSTALLED)
    count = len(remaining)
    start_line = "running 1 test" if count == 1 else f"running {count} tests"
    require(len(lines) == 2 + 5 * count and lines[0] == start_line
            and passed_summary(lines[-1], count), error)
    for offset in range(1, len(lines) - 1, 5):
        header, start, child, result, end = lines[offset:offset + 5]
        name = re.fullmatch(r"test (\S+) \.\.\. ?", header)
        require(name and name[1] in remaining and start == "running 1 test"
                and child == f"test {name[1]} ... ok" and passed_summary(result, 1) and end == "ok", error)
        remaining.remove(name[1])
    require(not remaining, error)


def checked_denial(data, kind, version):
    """Reconstruct a finite 401 receipt. Never expose a vendor string on failure."""
    require(type(data) is dict and type(data.get("observed")) is dict
            and kind in DENIAL_TESTS, "invalid_denial_fields")
    observed = data["observed"]
    probes, started = observed.get("health_probes"), observed.get("protocol_started")
    require(type(probes) is int and probes in ((0, 1) if kind == "ClaudeCode" else (0,))
            and type(started) is bool, "invalid_denial_observation")
    require(type(version) is str and re.fullmatch(r"[0-9]{1,10}(?:\.[0-9]{1,10}){2}", version)
            and data.get("probe_version") == version, "inconsistent_version")
    expected = {"posts": 1, "health_probes": probes, "explicit_auth": True, "reviewed_input": True,
                "status_401_written": True, "additional_connection": False, "classification": "InferenceFailed",
                "cancellation_requested": False, "text_absent": True, "protocol_started": started,
                "protocol_completed": False, "stages_valid": True, "result_and_close_confirmed": True,
                "scratch_empty": True}
    # Equality alone treats 0 and 1 as booleans and accepts floats as counts.
    require(observed.keys() == expected.keys() and all(
        type(observed[k]) is type(value) and observed[k] == value for k, value in expected.items()
    ), "invalid_denial_observation")
    receipt = {"kind": kind, "probe_version": version, "synthetic_login_unchanged": True,
               "temporary_empty": True, "outer_root_removed": True, "observed": expected}
    require(data.keys() == receipt.keys() and data["kind"] == kind
            and data["synthetic_login_unchanged"] is True and data["temporary_empty"] is True
            and data["outer_root_removed"] is True, "invalid_denial_fields")
    return receipt


def denial_entry(path, *, directory):
    # A Windows junction may be a directory without being a symbolic link.
    info = path.lstat()
    require((stat.S_ISDIR(info.st_mode) if directory else stat.S_ISREG(info.st_mode))
            and not (getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT),
            "invalid_denial_entry")
    return info


def denial_layout(root, previous=None):
    folders = (root, root / "home", root / "temp", root / "receipts")
    identity = []
    for index, folder in enumerate(folders):
        current = denial_entry(folder, directory=True)
        if previous is not None:
            require(os.path.samestat(previous[index], current), "replaced_denial_directory")
        identity.append(current)
    require({item.name for item in root.iterdir()} == {"home", "temp", "receipts"}
            and not any(folders[1].iterdir()) and not any(folders[2].iterdir())
            and (previous is not None or not any(folders[3].iterdir())), "denial_fixture_cleanup")
    return identity


def denial_case(kind, programs, version, scratch_parent):
    """Run just this adapter in a fresh outer directory with no other fixture selector."""
    with tempfile.TemporaryDirectory(prefix="ks-deny-", dir=scratch_parent) as scratch:
        root = Path(scratch).resolve(strict=True)
        env = fixture_env(root, programs, denial=kind)
        before = denial_layout(root)
        output = run("authentication_denial",
                     [programs[TEST], "--ignored", "--exact", DENIAL_TESTS[kind], "--test-threads=1"],
                     cwd=root, env=env, timeout=90)
        check_installed_result(output, denial=kind)
        denial_layout(root, before)
        path = root / "receipts" / f"{kind}-isolated-denied.json"
        require([p.name for p in path.parent.iterdir()] == [path.name], "invalid_denial_receipt")
        info = denial_entry(path, directory=False)
        require(info.st_nlink == 1 and 0 < info.st_size < 65536, "invalid_denial_receipt")
        with path.open("rb") as file:
            require(os.path.samestat(info, os.fstat(file.fileno())), "invalid_denial_receipt")
            raw = file.read(65536)
        after = denial_entry(path, directory=False)
        require(os.path.samestat(info, after) and after.st_nlink == 1
                and len(raw) == info.st_size == after.st_size, "invalid_denial_receipt")
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=receipt_fields)
        receipt = checked_denial(data, kind, version)
    require(not os.path.lexists(root), "denial_fixture_cleanup")
    receipt["receipt_sha256"] = hashlib.sha256(raw).hexdigest()
    return receipt


def check_receipt_hashes(installed, early, denials):
    """Bind all twelve results to distinct original files, including both denials."""
    rows = [*installed.values(), *early.values(), *denials]
    hashes = [row.get("receipt_sha256") for row in rows]
    require((len(installed), len(early), len(denials)) == (8, 2, 2)
            and all(type(h) is str and re.fullmatch(r"[a-f0-9]{64}", h) for h in hashes)
            and len(set(hashes)) == 12, "invalid_receipt_sha256")


def verify(codex, claude, *, scratch_parent=None):
    programs = {"codex": native(codex, "invalid_codex"), "claude": native(claude, "invalid_claude")}
    require(programs["codex"] != programs["claude"], "identical_cli_paths")
    source = source_digest()
    output = run("cargo", ["cargo", "test", "--locked", "--offline", "--no-run", "-p",
                           "keelshell-ai", "--test", TEST, "--test", LAUNCHER,
                           "--message-format=json"], timeout=1800)
    for name, path in artifacts(output).items():
        programs[name] = native(path, "invalid_test_executable")
    if sys.platform == "win32":
        arch = windows_architecture()
        for path in programs.values():
            verify_pe(path, arch)
    hashes = {name: digest(path) for name, path in programs.items()}
    with tempfile.TemporaryDirectory(prefix="ks-cli-", dir=scratch_parent) as scratch:
        root = Path(scratch).resolve()
        env = fixture_env(root, programs)

        def harness(label, *args, timeout=30):
            return run(label, [programs[TEST], *args], cwd=root, env=env, timeout=timeout)

        check_inventory(harness("inventory", "--list"), IGNORED_TESTS | FIXTURE_TESTS)
        check_inventory(harness("ignored_inventory", "--ignored", "--list"), IGNORED_TESTS)
        check_fixture_result(harness("auth", "--test-threads=1"))
        installed = harness("installed", "--ignored", "--exact", *sorted(INSTALLED),
                            "--test-threads=1", timeout=600)
        check_installed_result(installed)
        receipts = cases(root / "receipts")
        require(not any((root / "temp").iterdir()) and not any((root / "home").iterdir()),
                "fixture_cleanup")
    with tempfile.TemporaryDirectory(prefix="ks-early-", dir=scratch_parent) as scratch:
        root = Path(scratch).resolve()
        env = fixture_env(root, programs, before_headers=True)
        output = run("early_cancellation",
                     [programs[TEST], "--ignored", "--exact", *sorted(EARLY_CANCEL),
                      "--test-threads=1"], cwd=root, env=env, timeout=180)
        check_installed_result(output, before_headers=True)
        early = cases(root / "receipts", installed=receipts)
        require({path.name for path in root.iterdir()} == {"home", "temp", "receipts"}
                and all(not (root / name).is_symlink() and not any((root / name).iterdir())
                        for name in ("temp", "home")), "early_fixture_cleanup")
    denials = [denial_case(kind, programs, receipts[f"{kind}-isolated"]["version"], scratch_parent)
               for kind in DENIAL_TESTS]
    check_receipt_hashes(receipts, early, denials)
    require(source_digest() == source and all(digest(path) == hashes[name]
                                              for name, path in programs.items()), "inputs_changed")
    return {"status": "passed", "scope": "installed_cli_owned_loopback",
            "platform": sys.platform, "machine": platform.machine(), "source_sha256": source,
            "executables_sha256": hashes, "installed": receipts, "authentication_tests": 1,
            "reviewed_input_tests": len(REVIEW_TESTS),
            "early_cancellation_tests": len(early), "early_cancellation": early,
            "authentication_denial_tests": len(denials), "authentication_denials": denials}


class Parser(argparse.ArgumentParser):
    def error(self, message):
        # Invalid arguments can contain secrets supplied by mistake.
        super().error("invalid arguments; see --help")


def main(argv=None):
    parser = Parser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--codex", type=Path, required=True, help="Absolute native Codex executable")
    parser.add_argument("--claude", type=Path, required=True, help="Absolute native Claude Code executable")
    parser.add_argument("--json-report", type=Path, help="Write a new JSON file without overwriting")
    options = parser.parse_args(argv)
    return write_report(options.json_report, lambda: verify(options.codex, options.claude))


def write_report(destination, operation):
    """Reserve the requested path before running and suppress raw process or input errors."""
    try:
        file = destination.open("x", encoding="utf-8") if destination else nullcontext()
        with file as output:
            try:
                report = operation()
            except CheckFailed as error:
                report = {"status": "failed", "error": str(error)}
            except (OSError, ValueError, KeyError, AttributeError, TypeError, RuntimeError):
                report = {"status": "failed", "error": "invalid_inputs_or_receipt"}
            summary = json.dumps(report, indent=2)
            if output:
                output.write(summary + "\n")
        print(summary)
        return 0 if report["status"] == "passed" else 1
    except OSError:
        print("Cannot create or write a new report.", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
