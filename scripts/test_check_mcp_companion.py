"""Fail closed when the owned companion or ignored GPUI test cannot be identified."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import check_mcp_companion as check


def event(name):
    crate = check.cli.ROOT / "crates" / name
    return {"reason": "compiler-artifact", "profile": {"test": name == check.APP},
            "manifest_path": str(crate / "Cargo.toml"),
            "executable": str(check.cli.ROOT / "target" / name),
            "target": {"name": name, "kind": ["bin"], "src_path": str(crate / "src/main.rs")}}


class CompanionCheckTests(unittest.TestCase):
    def test_executable_must_come_from_expected_binary_source_and_profile(self):
        for name in (check.APP, check.COMPANION):
            data = json.dumps(event(name))
            self.assertEqual(check.artifact(data, name), Path(event(name)["executable"]))
            for bad in ("", data + "\n" + data, json.dumps(event(name) | {"executable": "bin"}),
                        json.dumps(event(name) | {"profile": {"test": name != check.APP}}),
                        json.dumps(event(name) | {"manifest_path": "Cargo.toml"}),
                        json.dumps(event(name) | {"target": event(name)["target"] | {"kind": ["test"]}}),
                        json.dumps(event(name) | {"target": event(name)["target"] | {"src_path": "src/main.rs"}})):
                with self.subTest(name=name, description=bad), self.assertRaises(check.cli.CheckFailed):
                    check.artifact(bad, name)

    def test_launch_starts_without_inherited_mcp_or_supplier_state(self):
        with tempfile.TemporaryDirectory() as scratch, patch.dict(os.environ, {
                key: "ambient" for key in ["KEELSHELL_MCP_ADDRESS", "KEELSHELL_MCP_SECRET",
                                             "ANTHROPIC_API_KEY", "OPENAI_API_KEY", "CODEX_HOME", "PATH"]}):
            root = Path(scratch)
            env = check.fixture_env(root, root / check.COMPANION, "x" * 64)
            self.assertNotIn("ambient", env.values())
            self.assertEqual(Path(env["HOME"]), root / "home")
            self.assertEqual(Path(env["TMPDIR"]), root / "tmp")
            self.assertEqual({p.name for p in root.iterdir()}, {"home", "tmp"})

    def test_failure_reports_only_a_bounded_line_from_the_owned_test(self):
        site = "mcp_companion_process.rs"
        for raw, expected in (
            (b"private/file.rs:9:8\nprivate/mcp_companion_process.rs:652:6\nsecret", "_line_652"),
            (b"private\\mcp_companion_process.rs:18:14:\nprivate\\mcp_companion_process.rs:23:1", "_line_18"),
            (b"not_mcp_companion_process.rs:3:1", ""),
            (b"/mcp_companion_process.rs:123456:1", ""),
            (b"private\xff/data", ""),
        ):
            result = subprocess.CompletedProcess(["unused"], 101, stdout=raw)
            with self.subTest(expected=expected), patch.object(check.cli.subprocess, "run", return_value=result):
                with self.assertRaises(check.cli.CheckFailed) as error:
                    check.cli.run("companion", ["unused"], failure_source=site)
                self.assertEqual(str(error.exception), "companion_exit_101" + expected)

    def test_result_requires_exact_ignored_name_single_success_and_same_binaries(self):
        name = check.TEST
        inventory = f"{name}: test\n\n1 test, 0 benchmarks\n"
        passed = f"test {name} ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;\n"
        for listing, result, hashes, expected in (
            (inventory, passed, "abab", None),
            ("0 tests, 0 benchmarks\n", passed, "abab", "test_inventory_mismatch"),
            (inventory.replace(name, "other"), passed, "abab", "test_inventory_mismatch"),
            (inventory, passed.replace(name, "other"), "abab", "unexpected_test_result"),
            (inventory, passed.replace("1 passed", "0 passed"), "abab", "unexpected_test_result"),
            (inventory, passed, "abac", "inputs_changed"),
            (inventory, passed, "abcb", "inputs_changed"),
        ):
            with self.subTest(expected=expected), patch.object(check, "build", side_effect=[Path("app"), Path("mcp")]), \
                    patch.object(check.cli, "digest", side_effect=list(hashes)), \
                    patch.object(check.cli, "run", side_effect=[listing, result]):
                if expected:
                    with self.assertRaisesRegex(check.cli.CheckFailed, expected):
                        check.verify()
                else:
                    self.assertEqual(check.verify()["test"], name)
