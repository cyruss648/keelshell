"""Offline checks for the opt-in installed CLI runner. No Cargo or CLI is run."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import check_local_agent_cli as check


PRIVATE = "sensitive-test-canary"
ARGS = ["--codex", "one", "--claude", "two"]


def artifact(name):
    return {
        "reason": "compiler-artifact",
        "manifest_path": str(check.AI / "Cargo.toml"),
        "target": {"name": name, "src_path": str(check.AI / "tests" / f"{name}.rs"),
                   "kind": ["test"]},
        "profile": {"test": True},
        "executable": str(check.ROOT / "target" / name),
    }


def contents(*events):
    return "\n".join(json.dumps(event) for event in events)


def observations(folder):
    for adapter in ("Codex", "ClaudeCode"):
        for mode in ("isolated", "selected"):
            for cancel in (True, False):
                name = f"{adapter}-{mode}" + ("-cancel" if cancel else "")
                stages = ["WorkspaceReady", "CheckingCli", "CliAdmitted", "ProcessStarted",
                          "InputDelivered", "ProtocolStarted", "Finalizing"]
                if not cancel:
                    stages.insert(-1, "ProtocolCompleted")
                result = "Err(Cancelled)" if cancel else "Ok(())"
                data = {"kind": adapter, "selected_directory": mode == "selected",
                        "cancellation_requested": cancel, "complete_answer": not cancel,
                        "error": "Cancelled" if cancel else None, "probe_version": "99.22.5",
                        "version": None if cancel else "99.22.5",
                        "inference_transport": "owned loopback SSE fixture",
                        "diagnostics": [f"ResultBeforeClose {{ result: {result} }}",
                                        "CloseResult { result: Ok(()) }"],
                        "synthetic_login_environment": True, "supplier_model_or_account_used": False,
                        "project_hook_or_mcp_program_started": False, "scratch_removed": True,
                        "text_matches_answer_prefix": True, "text_bytes": 3, "text_events": 1,
                        "observed_stages": stages,
                        "requests": [{"inference": True, "auth_valid": True,
                                      "explicit_context_present": True,
                                      "explicit_ssh_selection_present": mode == "selected",
                                      "unreviewed_file_canary_present": False, "tools": [],
                                      "directory_canaries": [False] * 6,
                                      "credential_in_body": False, "cancel_after_text_event": cancel,
                                      "peer_disconnected_after_cancel": cancel}],
                        "extra_vendor_text": PRIVATE}
                (folder / f"{name}.json").write_text(json.dumps(data), encoding="utf-8")


class LocalAgentCliTests(unittest.TestCase):
    def test_both_test_programs_must_come_from_this_package_once(self):
        cli, launcher = artifact(check.TEST), artifact(check.LAUNCHER)
        actual = check.artifacts(contents({"reason": "compiler-message"}, cli, launcher))
        self.assertEqual(set(actual), {check.TEST, check.LAUNCHER})
        for events in ([cli], [cli, cli, launcher],
                       [cli, dict(launcher, executable=cli["executable"])],
                       [cli, dict(launcher, manifest_path="elsewhere")],
                       [cli, dict(launcher, profile={"test": False})],
                       [cli, dict(launcher, target=dict(launcher["target"], src_path="another.rs"))]):
            with self.assertRaises(check.CheckFailed):
                check.artifacts(contents(*events))

    def test_missing_duplicate_or_unexpected_tests_cannot_pass_with_zero_exit(self):
        inventory = [f"{name}: test" for name in sorted(check.INSTALLED)]
        self.assertEqual(len(inventory), 8)
        summary = "8 tests, 0 benchmarks"
        check.check_inventory("\r\n".join([*inventory, summary]), check.INSTALLED)
        for changed in (inventory, [*inventory[:-1], summary], [*inventory, inventory[0], summary],
                        [*inventory, "other: test", summary], [*inventory, "8 tests, 1 benchmark"]):
            with self.assertRaises(check.CheckFailed):
                check.check_inventory("\n".join(changed), check.INSTALLED)

    def test_real_login_and_case_selector_are_not_inherited(self):
        with tempfile.TemporaryDirectory() as scratch, patch.dict(
            "os.environ", {"KEELSHELL_OWNED_CLI_CASE": PRIVATE, "CODEX_HOME": PRIVATE,
                           "ANTHROPIC_AUTH_TOKEN": PRIVATE, "KEELSHELL_LOCAL_AGENT_PATH": PRIVATE}
        ):
            root = Path(scratch)
            programs = {key: root / key for key in ("codex", "claude", check.LAUNCHER)}
            env = check.fixture_env(root, programs)
            self.assertNotIn(PRIVATE, str(env))
            self.assertNotIn("KEELSHELL_OWNED_CLI_CASE", env)
            self.assertEqual(env["HOME"], str(root / "home"))
            for key in ("KEELSHELL_DIRECTORY_LAUNCHER", "KEELSHELL_PROJECT_CANARY_EXECUTABLE"):
                self.assertEqual(env[key], str(programs[check.LAUNCHER]))

    def test_redacted_evidence_rejects_inconsistent_cancellation_version_and_cleanup(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            observations(root)
            receipt = check.cases(root)
            self.assertEqual(len(receipt), 8)
            self.assertNotIn(PRIVATE, json.dumps(receipt))
            path = root / "ClaudeCode-selected-cancel.json"
            original = json.loads(path.read_bytes())
            for change in (dict(probe_version="1.2.3"), dict(probe_version=PRIVATE),
                           dict(selected_directory=False), dict(error=None),
                           dict(observed_stages=[]), dict(requests=[]), dict(diagnostics=[]),
                           dict(observed_stages=["CheckingCli"] * 6 + ["Finalizing"]),
                           dict(requests=[dict(original["requests"][0], directory_canaries=[True] * 6)]),
                           dict(requests=[dict(original["requests"][0], explicit_ssh_selection_present=False)]),
                           dict(requests=[dict(original["requests"][0], tools=["unexpected"])]),
                           dict(requests=[dict(original["requests"][0], auth_valid=False)]),
                           dict(requests=[dict(original["requests"][0],
                                               peer_disconnected_after_cancel=False)]),
                           dict(scratch_removed=False), dict(supplier_model_or_account_used=True),
                           dict(project_hook_or_mcp_program_started=True), dict(text_events=True)):
                path.write_text(json.dumps({**original, **change}), encoding="utf-8")
                with self.assertRaises(check.CheckFailed):
                    check.cases(root)
            path.unlink()
            with self.assertRaises(check.CheckFailed):
                check.cases(root)

    def test_bad_native_path_rejected_before_build(self):
        with tempfile.TemporaryDirectory() as scratch, patch("subprocess.run") as run:
            path = Path(scratch) / "not-native.exe"
            path.write_bytes(b"#!/bin/sh\n")
            path.chmod(0o755)
            for invalid in (path, Path("relative")):
                with self.assertRaises(check.CheckFailed):
                    check.verify(invalid, invalid)
            run.assert_not_called()

    def test_cli_does_not_print_failed_process_output_or_invalid_arguments(self):
        output = io.StringIO()
        with redirect_stderr(output), redirect_stdout(output), patch("subprocess.run") as run:
            with self.assertRaises(SystemExit):
                check.main([*ARGS, "--secret", PRIVATE])
            run.return_value = subprocess.CompletedProcess([], 101, PRIVATE.encode(), PRIVATE.encode())
            with self.assertRaisesRegex(check.CheckFailed, "^installed_exit_101$"):
                check.run("installed", ["test"])
            run.side_effect = subprocess.TimeoutExpired([PRIVATE], 10)
            with self.assertRaisesRegex(check.CheckFailed, "^installed_timeout$"):
                check.run("installed", ["test"])
        self.assertNotIn(PRIVATE, output.getvalue())

    def test_failure_diagnostic_names_only_known_cases_from_the_active_suite(self):
        first, second, other = sorted(check.INSTALLED)[:3]
        lines = [f"test {name} ... FAILED" for name in
                 (second, first, first, PRIVATE, check.AUTH_TEST)]
        lines.extend([f"test {other} ... ok", f"test {other} ... FAILED {PRIVATE}"])
        raw = b"\xff\n" + "\r\n".join(lines).encode()
        for suite, expected in (("installed", f"_{first}_{second}"),
                                ("auth", f"_{check.AUTH_TEST}"), ("cargo", "")):
            with self.subTest(suite=suite), patch("subprocess.run") as run:
                run.return_value = subprocess.CompletedProcess([], 101, raw, PRIVATE.encode())
                with self.assertRaises(check.CheckFailed) as error:
                    check.run(suite, ["test"])
                self.assertEqual(str(error.exception), f"{suite}_exit_101{expected}")

    def test_failure_inventory_is_read_even_when_child_harness_interleaves_output(self):
        first, second, other = sorted(check.INSTALLED)[:3]
        lines = [f"test {first} ... ", "running 1 test", "FAILED", f"    {other}",
                 "failures:", "", f"---- {first} stdout ----", PRIVATE,
                 "failures:", f"    {second}", f"    {first}", f"    {PRIVATE}",
                 "", f"    {other}", "test result: FAILED."]
        with patch("subprocess.run") as run:
            run.return_value = subprocess.CompletedProcess([], 101, "\n".join(lines).encode(), b"")
            with self.assertRaises(check.CheckFailed) as error:
                check.run("installed", ["test"])
            self.assertEqual(str(error.exception), f"installed_exit_101_{first}_{second}")

    def test_report_never_overwrites_a_previous_run(self):
        with tempfile.TemporaryDirectory() as scratch, patch.object(
            check, "verify", side_effect=ValueError(PRIVATE)
        ) as verify, redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()) as errors:
            report = Path(scratch) / "evidence.json"
            args = [*ARGS, "--json-report", str(report)]
            self.assertEqual(check.main(args), 1)
            self.assertEqual(json.loads(report.read_bytes())["status"], "failed")
            self.assertNotIn(PRIVATE, report.read_text())
            report.write_text("previous result")
            self.assertEqual(check.main(args), 1)
            self.assertEqual(verify.call_count, 1)
            self.assertEqual(report.read_text(), "previous result")
            self.assertNotIn(PRIVATE, out.getvalue() + errors.getvalue())

    def test_stale_source_and_an_incomplete_run_fail_even_with_all_receipts(self):
        def run(label, command, **options):
            if label == "cargo":
                return contents(artifact(check.TEST), artifact(check.LAUNCHER))
            if label in ("inventory", "ignored_inventory"):
                names = check.INSTALLED | ({check.AUTH_TEST} if label == "inventory" else set())
                return "\n".join(f"{name}: test" for name in names) + f"\n{len(names)} tests, 0 benchmarks"
            if label == "auth":
                return "test result: ok. 1 passed; 0 failed; 8 ignored;"
            self.assertEqual(label, "installed")
            self.assertIn("--ignored", command)
            root = Path(options["env"]["KEELSHELL_CLI_FIXTURE_RECEIPT_DIR"])
            root.mkdir()
            observations(root)
            return f"test result: ok. {passed} passed; 0 failed; 0 ignored;"

        with patch.object(check, "run", side_effect=run), patch.object(
            check, "native", side_effect=lambda path, _: path
        ), patch.object(check, "windows_architecture", return_value="x64"), patch.object(
            check, "verify_pe"
        ), patch.object(check, "digest", return_value="fixed"), patch.object(
            check, "source_digest", side_effect=["old", "new", "fixed"]
        ):
            passed = 8
            with self.assertRaisesRegex(check.CheckFailed, "^inputs_changed$"):
                check.verify(Path("one"), Path("two"))
            passed = 7
            with self.assertRaisesRegex(check.CheckFailed, "^installed_count$"):
                check.verify(Path("one"), Path("two"))


if __name__ == "__main__":
    unittest.main()
