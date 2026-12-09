"""Tests for the local source-policy checks."""

import subprocess
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import check


class DependencyPolicyTests(unittest.TestCase):
    def write_workspace(self, root: Path, member_dependency: str) -> None:
        (root / "Cargo.toml").write_text(
            """
[workspace]
members = ["crates/app"]

[workspace.dependencies]
sample = "1.2"
""",
            encoding="utf-8",
        )
        member = root / "crates/app"
        member.mkdir(parents=True)
        (member / "Cargo.toml").write_text(
            f"""
[package]
name = "app"
version = "0.1.0"

[dependencies]
{member_dependency}
""",
            encoding="utf-8",
        )

    def test_member_dependencies_must_inherit_from_workspace(self):
        with tempfile.TemporaryDirectory(prefix="keelshell-policy-") as directory:
            root = Path(directory)
            self.write_workspace(root, 'sample = "1.2"')
            with patch.object(check, "ROOT", root):
                with self.assertRaisesRegex(ValueError, "must inherit"):
                    check.dependency_policy()

    def test_member_workspace_dependency_must_exist_at_root(self):
        with tempfile.TemporaryDirectory(prefix="keelshell-policy-") as directory:
            root = Path(directory)
            self.write_workspace(root, "missing.workspace = true")
            with patch.object(check, "ROOT", root):
                with self.assertRaisesRegex(ValueError, "not declared"):
                    check.dependency_policy()

    def test_member_workspace_dependency_passes(self):
        with tempfile.TemporaryDirectory(prefix="keelshell-policy-") as directory:
            root = Path(directory)
            self.write_workspace(root, "sample.workspace = true")
            with patch.object(check, "ROOT", root):
                check.dependency_policy()



class GateDriverTests(unittest.TestCase):
    def write_driver(self, root):
        (root / "scripts").mkdir()
        source = (Path(__file__).resolve().parent / "check.py").read_text(encoding="utf-8")
        source = source.replace("def report_storage(phase, temporary, *, output=None):", "def report_storage(phase, temporary, *, output=None):\n    return")
        source = source.replace("print(" + chr(34) + "Running: " + chr(34) + " + " + chr(34) + chr(32) + chr(34) + ".join(command), flush=True)", "pass")
        source = source.replace("            print(" + chr(34) + "Running: " + chr(34) + " + " + chr(34) + chr(32) + chr(34) + ".join(command), flush=True)", "            pass")
        (root / "scripts" / "check.py").write_text(source, encoding="utf-8")

    def test_policy_only_skips_gate_commands(self):
        with tempfile.TemporaryDirectory(prefix="keelshell-gate-") as directory:
            root = Path(directory)
            self.write_driver(root)
            with patch.object(check, "ROOT", root), patch.object(check, "dependency_policy"), patch.object(check.subprocess, "run") as run:
                self.assertIsNone(check.main(["--policy-only"]))
            run.assert_not_called()

    def test_fresh_dependency_check_is_the_only_policy_only_command(self):
        with tempfile.TemporaryDirectory(prefix="keelshell-gate-") as directory:
            root = Path(directory)
            self.write_driver(root)
            calls = []
            with patch.object(check, "ROOT", root), patch.object(check, "dependency_policy"), patch.object(check.subprocess, "run", side_effect=lambda *args, **kwargs: calls.append(args[0])):
                check.main(["--policy-only", "--fresh-dependencies"])
            self.assertEqual(len(calls), 1)
            self.assertTrue(calls[0][-1].endswith("check_dependencies.py"))

    def test_gate_runs_expected_command_sequence(self):
        with tempfile.TemporaryDirectory(prefix="keelshell-gate-") as directory:
            root = Path(directory)
            self.write_driver(root)
            calls = []
            with patch.object(check, "ROOT", root), patch.object(check, "dependency_policy"), patch.object(check.subprocess, "run", side_effect=lambda *args, **kwargs: calls.append(args[0])):
                check.main([])
            self.assertEqual([call[-1] for call in calls], ["test_*.py", "--check", "warnings", "--test-threads=4", "--readiness-error-tests", "--observer-io-error-tests", "--controller-small-stack"])

    def test_gate_stops_on_first_failed_command(self):
        with tempfile.TemporaryDirectory(prefix="keelshell-gate-") as directory:
            root = Path(directory)
            self.write_driver(root)
            calls = []
            def fail_on_second(*args, **kwargs):
                calls.append(args[0])
                if len(calls) == 2:
                    raise subprocess.CalledProcessError(1, args[0])
            with patch.object(check, "ROOT", root), patch.object(check, "dependency_policy"), patch.object(check.subprocess, "run", side_effect=fail_on_second):
                with self.assertRaises(subprocess.CalledProcessError):
                    check.main([])
            self.assertEqual(len(calls), 2)
