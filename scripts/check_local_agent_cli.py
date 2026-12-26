#!/usr/bin/env python3
"""Test two explicitly supplied native CLIs against KeelShell's loopback fixture.

Run on the target OS with cached Cargo dependencies. Follow docs/testing/SHARED_TARGET.md
if the target directory changed source owners. No provider key or login is needed.
Both fixture binaries come from a single locked, offline Cargo build.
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
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
AI = ROOT / "crates" / "keelshell-ai"
TEST = "local_agent_cli"
LAUNCHER = "local_agent_directory_process"
AUTH_TEST = "fixture_rejects_missing_substituted_or_competing_authentication"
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
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                timeout=timeout, check=False)
    except subprocess.TimeoutExpired:
        raise CheckFailed(f"{label}_timeout") from None
    except OSError:
        raise CheckFailed(f"{label}_launch") from None
    if result.returncode:
        # Only emit names chosen from our own inventory. A test failure can
        # include non-UTF-8 output, paths, login markers or provider content.
        allowed = {"installed": INSTALLED, "auth": {AUTH_TEST}}.get(label, ())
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


def fixture_env(root, programs):
    home, temp = root / "home", root / "temp"
    home.mkdir()
    temp.mkdir()
    # Start with an allowlist. In particular KEELSHELL_OWNED_CLI_CASE would
    # bypass the Rust test's parent that provisions the synthetic login.
    env = {
        "HOME": str(home), "USERPROFILE": str(home), "TEMP": str(temp), "TMP": str(temp),
        "TMPDIR": str(temp), "KEELSHELL_CODEX_EXECUTABLE": str(programs["codex"]),
        "KEELSHELL_CLAUDE_EXECUTABLE": str(programs["claude"]),
        "KEELSHELL_DIRECTORY_LAUNCHER": str(programs[LAUNCHER]),
        "KEELSHELL_PROJECT_CANARY_EXECUTABLE": str(programs[LAUNCHER]),
        "KEELSHELL_CLI_FIXTURE_RECEIPT_DIR": str(root / "receipts"),
    }
    if os.name == "nt":
        env["SystemRoot"] = os.environ["SystemRoot"]
    return env


def check_inventory(output, expected):
    lines = [line for line in output.splitlines() if line]
    require(lines and lines[-1] == f"{len(expected)} tests, 0 benchmarks"
            and sorted(lines[:-1]) == sorted(f"{name}: test" for name in expected),
            "test_inventory_mismatch")


def cases(folder):
    # The Rust tests check wire details and assertions after writing observations.
    # A receipt alone can therefore never turn a failed test run into a pass.
    results = {}
    versions = {}
    require(folder.is_dir() and not folder.is_symlink() and len(list(folder.iterdir())) == 8,
            "missing_or_invalid_receipt")
    for kind in ("Codex", "ClaudeCode"):
        for mode in ("isolated", "selected"):
            for cancel in (False, True):
                name = f"{kind}-{mode}" + ("-cancel" if cancel else "")
                path = folder / f"{name}.json"
                require(path.is_file() and not path.is_symlink() and path.stat().st_size < 65536,
                        "missing_or_invalid_receipt")
                data = json.loads(path.read_bytes())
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
                        and data["text_matches_answer_prefix"] is True, "invalid_case")
                counts = {key: data[key] for key in ("text_bytes", "text_events")}
                require(all(type(n) is int and 0 < n <= 1024 * 1024 for n in counts.values()),
                        "invalid_text_counts")
                stages = data["observed_stages"]
                expected = REQUIRED_STAGES if cancel else REQUIRED_STAGES | {"ProtocolCompleted"}
                require(sorted(stages) == sorted(expected), "invalid_stages")
                result = "Err(Cancelled)" if cancel else "Ok(())"
                require(data["diagnostics"] == [f"ResultBeforeClose {{ result: {result} }}",
                                                "CloseResult { result: Ok(()) }"], "invalid_cleanup")
                requests = data["requests"]
                inference = [r for r in requests if r["inference"] is True]
                require(len(inference) == 1 and all(r["auth_valid"] is True for r in requests)
                        and inference[0]["credential_in_body"] is False, "invalid_authentication")
                request = inference[0]
                canaries = request["directory_canaries"]
                require(request["explicit_context_present"] is True
                        and request["explicit_ssh_selection_present"] is (mode == "selected")
                        and request["unreviewed_file_canary_present"] is False
                        and request["tools"] in (None, [])
                        and len(canaries) == 6 and all(marker is False for marker in canaries),
                        "unexpected_context_or_tools")
                if cancel:
                    require(inference[0]["cancel_after_text_event"] is True
                            and inference[0]["peer_disconnected_after_cancel"] is True,
                            "missing_cancel_evidence")
                results[name] = {**counts, "version": version, "stages": len(stages),
                                 "cancelled_and_disconnected": cancel,
                                 "authentication_verified": request["auth_valid"],
                                 "cleanup_verified": data["scratch_removed"],
                                 "receipt_sha256": digest(path)}
    return results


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

        check_inventory(harness("inventory", "--list"), INSTALLED | {AUTH_TEST})
        check_inventory(harness("ignored_inventory", "--ignored", "--list"), INSTALLED)
        default = harness("auth", "--test-threads=1")
        require("test result: ok. 1 passed; 0 failed; 8 ignored;" in default, "auth_count")
        installed = harness("installed", "--ignored", "--test-threads=1", timeout=600)
        require("test result: ok. 8 passed; 0 failed; 0 ignored;" in installed, "installed_count")
        receipts = cases(root / "receipts")
        require(not any((root / "temp").iterdir()) and not any((root / "home").iterdir()),
                "fixture_cleanup")
    require(source_digest() == source and all(digest(path) == hashes[name]
                                              for name, path in programs.items()), "inputs_changed")
    return {"status": "passed", "scope": "installed_cli_owned_loopback",
            "platform": sys.platform, "machine": platform.machine(), "source_sha256": source,
            "executables_sha256": hashes, "installed": receipts, "authentication_tests": 1}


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
