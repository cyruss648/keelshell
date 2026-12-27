#!/usr/bin/env python3
"""Exercise settings admission with the workspace's own native CLI test child.

Run after cargo fetch --locked. This check does not require either vendor CLI.
Follow docs/testing/SHARED_TARGET.md when switching worktrees.
"""
import json
import os
from pathlib import Path
import re
import sys
import tempfile

import check_local_agent_cli as cli
import check_mcp_companion as desktop


CHILD = "local_agent_process"
PREFIX = "ai_settings::local_environment::"
CASES = (
    ("independent_tests", "independent_cli_probe_must_reject_observed_secret_metadata_before_any_job", False),
    ("probe_admission_tests", "probe_admission_legal_dual_cli_runs_only_owned_native_capability_probes", True),
    ("reviewer_v2_tests", "reviewer_v2_empty_model_and_hidden_incomplete_draft_allow_owned_capability_probe", True),
)


def child_artifact(events):
    matches = []
    for line in events.splitlines():
        msg = json.loads(line)
        if msg.get("reason") != "compiler-artifact" or not msg.get("executable"):
            continue
        target = msg["target"]
        if target["name"] != CHILD:
            continue
        path = Path(msg["executable"])
        cli.require(target["kind"] == ["test"] and msg["profile"]["test"] is True
                    and Path(msg["manifest_path"]).resolve() == cli.AI / "Cargo.toml"
                    and Path(target["src_path"]).resolve() == cli.AI / "tests" / f"{CHILD}.rs"
                    and path.is_absolute() and not path.is_symlink(), "invalid_probe_child")
        matches.append(path)
    cli.require(len(matches) == 1, "missing_or_duplicate_probe_child")
    return matches[0]


def run_case(app, child, module, case, ignored):
    name = f"{PREFIX}{module}::{case}"
    with tempfile.TemporaryDirectory(prefix="keelshell-probe-") as temp:
        root = Path(temp).resolve()
        home, scratch = root / "home", root / "tmp"
        home.mkdir()
        scratch.mkdir()
        env = {"HOME": str(home), "USERPROFILE": str(home), "CFFIXED_USER_HOME": str(home),
               "TMPDIR": str(scratch), "TEMP": str(scratch), "TMP": str(scratch),
               "KEELSHELL_REVIEW_PROBE_FIXTURE": str(child)}
        if sys.platform == "win32":
            env["SystemRoot"] = os.environ["SystemRoot"]
        command = [app, "--exact", name]
        if ignored:
            command.append("--ignored")
        listing = cli.run("probe_inventory", [*command, "--list"], env=env, cwd=root)
        cli.require([line for line in listing.splitlines() if line] ==
                    [f"{name}: test", "1 test, 0 benchmarks"], "probe_inventory_mismatch")
        output = cli.run("probe", [*command, "--test-threads=1"], env=env, cwd=root,
                         timeout=120, failure_source=f"{module}.rs")
        lines = [line for line in output.splitlines() if line]
        cli.require(len(lines) == 3 and lines[:2] == ["running 1 test", f"test {name} ... ok"]
                    and re.fullmatch(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; "
                                     r"\d+ filtered out; finished in \d+\.\d+s", lines[2]),
                    "unexpected_probe_result")
        cli.require(set(root.iterdir()) == {home, scratch} and
                    all(not path.is_symlink() and path.is_dir() and not any(path.iterdir())
                        for path in (home, scratch)), "probe_fixture_cleanup")
    return name


def verify():
    events = cli.run("cargo", ["cargo", "test", "--offline", "--locked", "--no-run",
                               "--message-format=json", "-p", "keelshell-ai", "--test", CHILD,
                               "-p", desktop.APP, "--bin", desktop.APP], timeout=1800)
    app = cli.native(desktop.artifact(events, desktop.APP), "invalid_probe_app")
    child = cli.native(child_artifact(events), "invalid_probe_child")
    cli.require(not app.samefile(child), "identical_probe_binaries")
    if sys.platform == "win32":
        for binary in (app, child):
            cli.verify_pe(binary, cli.windows_architecture())
    hashes = {desktop.APP: cli.digest(app), CHILD: cli.digest(child)}
    names = [run_case(app, child, *case) for case in CASES]
    cli.require(hashes == {desktop.APP: cli.digest(app), CHILD: cli.digest(child)}, "probe_inputs_changed")
    return {"status": "passed", "scope": "gpui_owned_probe_fixtures", "platform": sys.platform,
            "tests": names, "executables_sha256": hashes}


if __name__ == "__main__":
    try:
        cli.require(len(sys.argv) == 1, "probe_unexpected_argument")
        print(json.dumps(verify(), sort_keys=True))
    except cli.CheckFailed as error:
        sys.exit(str(error))
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        sys.exit("probe_fixture_check_failed")
