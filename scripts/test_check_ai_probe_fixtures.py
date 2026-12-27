"""Offline checks for the approved probe fixtures. No Cargo or application is run."""
import json
from pathlib import Path
import runpy
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import call, patch

import check_ai_probe_fixtures as check


CASES = (
    ("independent_tests", "independent_cli_probe_must_reject_observed_secret_metadata_before_any_job", False),
    ("probe_admission_tests", "probe_admission_legal_dual_cli_runs_only_owned_native_capability_probes", True),
    ("reviewer_v2_tests", "reviewer_v2_empty_model_and_hidden_incomplete_draft_allow_owned_capability_probe", True),
)


def output(name):
    return (f"{name}: test\r\n\r\n1 test, 0 benchmarks\r\n",
            f"running 1 test\r\ntest {name} ... ok\r\n\r\n"
            "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out; finished in 0.01s\r\n")


class ProbeFixtureTests(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.app, self.child = root / "app.exe", root / "child.exe"
        self.app.write_bytes(b"app")
        self.child.write_bytes(b"child")
        self.run = self.enterContext(patch.object(check.cli, "run"))
        self.native = self.enterContext(patch.object(check.cli, "native", side_effect=lambda path, _: path))
        self.enterContext(patch.object(check.cli, "windows_architecture", return_value="arm64"))
        self.pe = self.enterContext(patch.object(check.cli, "verify_pe"))
        app = check.cli.ROOT / "crates/keelshell-app"
        self.app_event = {"reason": "compiler-artifact", "profile": {"test": True},
                          "manifest_path": str(app / "Cargo.toml"), "executable": str(self.app),
                          "target": {"name": "keelshell-app", "kind": ["bin"], "src_path": str(app / "src/main.rs")}}
        target = {"name": "local_agent_process", "kind": ["test"],
                  "src_path": str(check.cli.AI / "tests/local_agent_process.rs")}
        self.child_event = dict(self.app_event, manifest_path=str(check.cli.AI / "Cargo.toml"),
                                executable=str(self.child), target=target)
        self.events = "\n".join(map(json.dumps, ({"reason": "compiler-message"}, self.app_event, self.child_event)))

    def test_child_requires_a_unique_test_executable_from_the_workspace_source(self):
        event = self.child_event
        self.assertEqual(check.child_artifact(self.events), self.child)
        with self.assertRaisesRegex(check.cli.CheckFailed, "missing_or_duplicate_probe_child"):
            check.child_artifact(json.dumps(dict(event, executable=None)))
        for bad in (dict(event, executable="relative"), dict(event, profile={"test": False}),
                    dict(event, manifest_path=self.app_event["manifest_path"]),
                    dict(event, target=dict(event["target"], kind=["bin"])),
                    dict(event, target=dict(event["target"], src_path=str(check.cli.AI / "tests/other.rs")))):
            for prefix in ("", self.events + "\n"):
                with self.subTest(event=bad, mixed=bool(prefix)), self.assertRaises(check.cli.CheckFailed):
                    check.child_artifact(prefix + json.dumps(bad))
        for duplicate in (self.child, self.app):
            with self.subTest(path=duplicate), self.assertRaisesRegex(check.cli.CheckFailed, "missing_or_duplicate"):
                check.child_artifact(self.events + "\n" + json.dumps(dict(event, executable=str(duplicate))))
        with patch.object(Path, "is_symlink", return_value=True), self.assertRaises(check.cli.CheckFailed):
            check.child_artifact(self.events)

    def test_unexpected_argument_stops_before_build(self):
        with patch.object(check.sys, "argv", [check.__file__, "unused"]), \
                self.assertRaisesRegex(SystemExit, "^probe_unexpected_argument$"):
            runpy.run_path(check.__file__, run_name="__main__")
        self.run.assert_not_called()

    def test_exact_cases_run_with_fresh_homes_and_only_the_selected_native_child(self):
        names = [f"ai_settings::local_environment::{module}::{case}" for module, case, _ in CASES]
        ambient = {"CODEX_HOME": "ambient", "ANTHROPIC_API_KEY": "ambient", "PATH": "ambient",
                   "KEELSHELL_REVIEW_PROBE_FIXTURE": "ambient", "SystemRoot": "windows-root"}
        for platform in ("linux", "win32"):
            self.run.reset_mock()
            self.run.side_effect = [self.events, *(line for name in names for line in output(name))]
            with self.subTest(platform=platform), patch.object(check, "sys", SimpleNamespace(platform=platform)), \
                    patch.object(check, "os", SimpleNamespace(environ=ambient)):
                report = check.verify()
                self.assertEqual(report["status"], "passed")
                self.assertEqual(report["platform"], platform)
                self.assertEqual(report["tests"], names)
                self.assertEqual(report["executables_sha256"], {"keelshell-app": check.cli.digest(self.app),
                                                                "local_agent_process": check.cli.digest(self.child)})
                cargo, *runs = self.run.call_args_list
                label, command = cargo.args
                self.assertEqual((label, command[:2]), ("cargo", ["cargo", "test"]))
                self.assertTrue({"--offline", "--locked", "--no-run", "--message-format=json"} <= set(command))
                for option, targets in (("-p", ["keelshell-ai", "keelshell-app"]),
                                        ("--bin", ["keelshell-app"]), ("--test", ["local_agent_process"])):
                    self.assertCountEqual([command[i + 1] for i, arg in enumerate(command) if arg == option], targets)
                self.assertEqual(len(runs), 6)
                self.assertEqual(len({r.kwargs["cwd"] for r in runs}), 3)
                for i, (module, _, ignored) in enumerate(CASES):
                    listing, probe = runs[2 * i:2 * i + 2]
                    command = [self.app, "--exact", names[i]] + (["--ignored"] if ignored else [])
                    self.assertEqual(listing.args, ("probe_inventory", [*command, "--list"]))
                    self.assertEqual(probe.args, ("probe", [*command, "--test-threads=1"]))
                    self.assertEqual(probe.kwargs["failure_source"], module + ".rs")
                    root = probe.kwargs["cwd"]
                    self.assertFalse(root.exists())
                    self.assertEqual(listing.kwargs["cwd"], root)
                    env = dict.fromkeys(("HOME", "USERPROFILE", "CFFIXED_USER_HOME"), str(root / "home"))
                    env.update(dict.fromkeys(("TMPDIR", "TMP", "TEMP"), str(root / "tmp")))
                    env["KEELSHELL_REVIEW_PROBE_FIXTURE"] = str(self.child)
                    if platform == "win32":
                        env["SystemRoot"] = ambient["SystemRoot"]
                    self.assertEqual(listing.kwargs["env"], env)
                    self.assertEqual(probe.kwargs["env"], env)
        self.assertEqual(self.pe.call_args_list, [call(self.app, "arm64"), call(self.child, "arm64")])
        self.assertEqual([c.args[0] for c in self.native.call_args_list], [self.app, self.child] * 2)

    def test_wrong_inventory_or_result_cannot_pass_with_zero_exit(self):
        name = "ai_settings::local_environment::module::case"
        listing, passed = output(name)
        bad_lists = (listing.replace(name, "other"), listing * 2, "0 tests, 0 benchmarks\n")
        bad_results = (passed.replace(name, "other"), passed * 2, passed.replace("1 passed", "0 passed"),
                       passed.replace("0 ignored", "1 ignored"), passed + "unexpected\n")
        for invalid in (*bad_lists, *bad_results):
            self.run.side_effect = [invalid] if invalid in bad_lists else [listing, invalid]
            expected = "probe_inventory_mismatch" if invalid in bad_lists else "unexpected_probe_result"
            with self.subTest(output=invalid), self.assertRaisesRegex(check.cli.CheckFailed, expected):
                check.run_case(self.app, self.child, "module", "case", False)

    def test_cleanup_rejects_leftovers_and_directory_links(self):
        listing, passed = output("ai_settings::local_environment::module::case")
        for where in (".", "home", "tmp"):
            def leave_file(label, command, *, cwd, **kwargs):
                if label == "probe_inventory":
                    return listing
                (cwd / where / "leftover").touch()
                return passed

            self.run.side_effect = leave_file
            with self.subTest(where=where), self.assertRaisesRegex(check.cli.CheckFailed, "probe_fixture_cleanup"):
                check.run_case(self.app, self.child, "module", "case", False)
        for folder in ("home", "tmp"):
            self.run.side_effect = [listing, passed]
            with self.subTest(link=folder), patch.object(Path, "is_symlink", lambda p: p.name == folder), \
                    self.assertRaisesRegex(check.cli.CheckFailed, "probe_fixture_cleanup"):
                check.run_case(self.app, self.child, "module", "case", False)

    def test_identical_or_changed_binaries_cannot_pass(self):
        self.run.return_value = self.events
        with patch.object(Path, "samefile", return_value=True), \
                self.assertRaisesRegex(check.cli.CheckFailed, "identical_probe_binaries"):
            check.verify()
        for binary in (self.app, self.child):
            with self.subTest(binary=binary), patch.object(check, "run_case") as probe, \
                    self.assertRaisesRegex(check.cli.CheckFailed, "probe_inputs_changed"):
                probe.side_effect = lambda *_: binary.write_bytes(b"changed")
                check.verify()
