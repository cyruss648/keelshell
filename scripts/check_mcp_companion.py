#!/usr/bin/env python3
"""Exercise the production MCP executable with GPUI's isolated desktop and owned SSH peers.

Use Python 3.11+ after cargo fetch --locked. When reusing build artifacts across
source trees, follow docs/testing/SHARED_TARGET.md before running this check.
"""
import json
import os
from pathlib import Path
import sys
import tempfile

import check_local_agent_cli as cli

TEST = ("workspace::tests::mcp::companion_process::"
        "mcp_companion_process_connects_to_granted_loopback_ssh")
COMPANION = "keelshell-mcp"
APP = "keelshell-app"


def artifact(events, name):
    matches = []
    for line in events.splitlines():
        msg = json.loads(line)
        if msg.get("reason") != "compiler-artifact" or not msg.get("executable"):
            continue
        target = msg["target"]
        if target["name"] != name:
            continue
        crate = cli.ROOT / "crates" / name
        cli.require(target["kind"] == ["bin"] and msg["profile"]["test"] is (name == APP)
                    and Path(msg["manifest_path"]).resolve() == crate / "Cargo.toml"
                    and Path(target["src_path"]).resolve() == crate / "src" / "main.rs",
                    "unexpected_cargo_artifact")
        path = Path(msg["executable"])
        cli.require(path.is_absolute() and not path.is_symlink(), "invalid_binary_path")
        matches.append(path)
    cli.require(len(matches) == 1, "missing_or_duplicate_artifact")
    return matches[0]


def build(name):
    operation = ["test", "--no-run"] if name == APP else ["build"]
    result = cli.run("cargo", ["cargo", *operation, "--locked", "--offline",
                               "-p", name, "--bin", name, "--message-format=json"], timeout=1800)
    binary = cli.native(artifact(result, name), "invalid_binary")
    if sys.platform == "win32":
        cli.verify_pe(binary, cli.windows_architecture())
    return binary


def fixture_env(root, companion, digest):
    home, scratch = root / "home", root / "tmp"
    home.mkdir()
    scratch.mkdir()
    # Give the child an empty environment apart from the private directories and
    # verified build. The GPUI test creates a fresh capability in memory.
    env = {"HOME": str(home), "USERPROFILE": str(home),
           "TMPDIR": str(scratch), "TEMP": str(scratch), "TMP": str(scratch),
           "KEELSHELL_TEST_MCP_EXE": str(companion), "KEELSHELL_TEST_MCP_SHA256": digest}
    if sys.platform == "win32":
        env["SystemRoot"] = os.environ["SystemRoot"]
    return env


def verify():
    app, companion = build(APP), build(COMPANION)
    cli.require(app != companion, "identical_binaries")
    hashes = {APP: cli.digest(app), COMPANION: cli.digest(companion)}
    with tempfile.TemporaryDirectory(prefix="keelshell-mcp-check-") as scratch:
        root = Path(scratch).resolve()
        env = fixture_env(root, companion, hashes[COMPANION])
        command = [app, "--ignored", "--exact", TEST]
        listing = cli.run("inventory", [*command, "--list"], env=env, cwd=root)
        cli.require([line for line in listing.splitlines() if line] ==
                    [f"{TEST}: test", "1 test, 0 benchmarks"], "test_inventory_mismatch")
        output = cli.run("companion", [*command, "--test-threads=1"],
                         env=env | {"RUST_BACKTRACE": "1"}, cwd=root, timeout=180,
                         failure_source="mcp_companion_process.rs")
        cli.require(output.splitlines().count(f"test {TEST} ... ok") == 1 and
                    "test result: ok. 1 passed; 0 failed; 0 ignored;" in output, "unexpected_test_result")
        cli.require(not any((root / "tmp").iterdir()) and not any((root / "home").iterdir()),
                    "fixture_cleanup")
    cli.require(cli.digest(app) == hashes[APP] and cli.digest(companion) == hashes[COMPANION],
                "inputs_changed")
    return {"status": "passed", "scope": "gpui_companion_owned_loopback", "test": TEST,
            "platform": sys.platform, "executables_sha256": hashes}


if __name__ == "__main__":
    try:
        cli.require(len(sys.argv) == 1, "unexpected_arguments")
        print(json.dumps(verify(), sort_keys=True))
    except cli.CheckFailed as error:
        sys.exit(str(error))
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        sys.exit("companion_check_failed")
