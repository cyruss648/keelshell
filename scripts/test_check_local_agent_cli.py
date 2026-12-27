"""Offline checks for the opt-in installed CLI runner. No Cargo or CLI is run."""

from contextlib import redirect_stderr, redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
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


def observations(folder, *, before_headers=False):
    for adapter in ("Codex", "ClaudeCode"):
        for mode in ("isolated", "selected"):
            for cancel in (True, False):
                if before_headers and (not cancel or mode != "isolated"):
                    continue
                name = f"{adapter}-{mode}" + ("-cancel" if cancel else "")
                stages = ["WorkspaceReady", "CheckingCli", "CliAdmitted", "ProcessStarted",
                          "InputDelivered", "ProtocolStarted", "Finalizing"]
                if not cancel:
                    stages.insert(-1, "ProtocolCompleted")
                result = "Err(Cancelled)" if cancel else "Ok(())"
                path, model = (("/v1/responses", "gpt-6-sol") if adapter == "Codex"
                               else ("/v1/messages?beta=true", "claude-sonnet-4-6"))
                data = {"kind": adapter, "selected_directory": mode == "selected",
                        "cancellation_requested": cancel, "complete_answer": not cancel,
                        "error": "Cancelled" if cancel else None, "probe_version": "99.22.5",
                        "version": None if cancel else "99.22.5", "frames": None if cancel else 3,
                        "inference_transport": "owned loopback SSE fixture",
                        "diagnostics": [f"ResultBeforeClose {{ result: {result} }}",
                                        "CloseResult { result: Ok(()) }"],
                        "synthetic_login_environment": True, "supplier_model_or_account_used": False,
                        "project_hook_or_mcp_program_started": False, "scratch_removed": True,
                        "text_matches_answer_prefix": True, "text_bytes": 3, "text_events": 1,
                        "observed_stages": stages,
                        "requests": [{"method": "POST", "path": path, "model": model,
                                      "inference": True, "auth_valid": True, "reviewed_input_valid": True,
                                      "explicit_context_present": True,
                                      "explicit_ssh_selection_present": mode == "selected",
                                      "unreviewed_file_canary_present": False, "tools": [],
                                      "directory_canaries": [False] * 6,
                                      "credential_in_body": False}]}
                request = data["requests"][0]
                if cancel:
                    request.update(cancel_after_text_event=not before_headers,
                                   peer_disconnected_after_cancel=True)
                if before_headers:
                    name = f"{adapter}-isolated-before-headers"
                    data.update(cancel_before_response_headers=True, text_events=0, text_bytes=0,
                                text_matches_answer_prefix=False)
                    request.update(request_complete=True, response_bytes_sent=0, retry_observed=False,
                                   disconnect_elapsed_us=5_000_000)
                    if adapter == "ClaudeCode":
                        stages.remove("ProtocolStarted")
                        data["requests"].insert(0, {"method": "HEAD", "path": "/api/hello",
                                                   "inference": False, "auth_valid": True})
                (folder / f"{name}.json").write_text(json.dumps(data), encoding="utf-8")


REVIEW_TESTS = {
    "fixture_binds_sole_user_input_to_reviewed_context",
    "fixture_rejects_spoofed_or_replayed_reviewed_input",
    "fixture_rejects_tools_in_every_inference_envelope",
}


DENIAL_TESTS = {
    "Codex": "installed_codex_rejects_invalid_credentials",
    "ClaudeCode": "installed_claude_rejects_invalid_credentials",
}


def denial_receipt(kind, version="99.22.5"):
    return {"kind": kind, "probe_version": version, "synthetic_login_unchanged": True,
            "temporary_empty": True, "outer_root_removed": True, "observed": {
                "posts": 1, "health_probes": int(kind == "ClaudeCode"),
                "explicit_auth": True, "reviewed_input": True, "status_401_written": True,
                "additional_connection": False, "classification": "InferenceFailed",
                "cancellation_requested": False, "text_absent": True, "protocol_started": kind == "Codex",
                "protocol_completed": False, "stages_valid": True, "result_and_close_confirmed": True,
                "scratch_empty": True}}


def denial_report(kind, version="99.22.5"):
    row = denial_receipt(kind, version)
    row["receipt_sha256"] = hashlib.sha256(json.dumps(row).encode()).hexdigest()
    return row


def denial_output(kind):
    name = DENIAL_TESTS[kind]
    summary = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 13 filtered out; finished in "
    lines = ["", "running 1 test", f"test {name} ... ", "running 1 test", f"test {name} ... ok",
             "", summary + "0.35s", "", "ok", "", summary + "0.40s", ""]
    return "\r\n".join(lines) + "\r\n"


def fixture_output():
    lines = ["running 14 tests"]
    lines.extend(f"test {name} ... ok" for name in sorted(REVIEW_TESTS | {check.AUTH_TEST}))
    lines.extend(f"test {name} ... ignored, opt-in: installed native CLI and owned loopback service only"
                 for name in sorted(check.IGNORED_TESTS))
    lines.append("test result: ok. 4 passed; 0 failed; 10 ignored; 0 measured; 0 filtered out;"
                 " finished in 0.00s")
    return "\r\n".join(lines) + "\r\n\r\n"


def installed_output(*, before_headers=False):
    names = (["installed_claude_cancels_in_flight_and_cleans_isolation",
              "installed_codex_cancels_in_flight_and_cleans_isolation"]
             if before_headers else sorted(check.INSTALLED))
    passed, filtered = (2, 12) if before_headers else (8, 6)
    lines = [f"running {passed} tests"]
    for name in names:
        lines.extend([f"test {name} ... ", "running 1 test", f"test {name} ... ok",
                      "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 13 filtered out;"
                      " finished in 0.42s", "ok"])
    lines.append(f"test result: ok. {passed} passed; 0 failed; 0 ignored; 0 measured; {filtered} filtered out;"
                 " finished in 0.99s")
    return "\r\n".join(lines) + "\r\n\r\n"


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

        self.assertEqual(check.REVIEW_TESTS, REVIEW_TESTS)
        self.assertEqual(check.DENIAL_TESTS, DENIAL_TESTS)
        self.assertEqual(check.IGNORED_TESTS, check.INSTALLED | set(DENIAL_TESTS.values()))
        self.assertEqual(len(check.IGNORED_TESTS), 10)
        output = fixture_output()
        check.check_fixture_result(output)
        check.check_fixture_result(output.replace("\r\n", "\n"))
        for name in sorted(REVIEW_TESTS | {check.AUTH_TEST}):
            for changed in (output.replace(name, "unknown"), output.replace(name, sorted(check.INSTALLED)[0]),
                            output.replace(f"{name} ... ok", f"{name} ... ignored")):
                with self.assertRaises(check.CheckFailed):
                    check.check_fixture_result(changed)
        for changed in (output + output, output.replace("4 passed", "1 passed"),
                        output.replace("0 filtered", "3 filtered"), output.replace("10 ignored", "8 ignored"),
                        output.replace("0 failed", "1 failed"), output.replace("14 tests", "12 tests"),
                        output.replace(sorted(REVIEW_TESTS)[0], sorted(REVIEW_TESTS)[1])):
            with self.assertRaises(check.CheckFailed):
                check.check_fixture_result(changed)

    def test_real_login_and_case_selector_are_not_inherited(self):
        with tempfile.TemporaryDirectory() as scratch, patch.dict(
            "os.environ", {"KEELSHELL_OWNED_CLI_CASE": PRIVATE, "CODEX_HOME": PRIVATE,
                           "KEELSHELL_CLI_FIXTURE_EARLY_RECEIPT_DIR": PRIVATE,
                           "KEELSHELL_CLI_FIXTURE_RECEIPT_DIR": PRIVATE,
                           "KEELSHELL_CLI_FIXTURE_DENIAL_DIR": PRIVATE,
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
            self.assertNotIn("KEELSHELL_CLI_FIXTURE_EARLY_RECEIPT_DIR", env)
            early = root / "early"
            early.mkdir()
            env = check.fixture_env(early, programs, before_headers=True)
            self.assertNotIn(PRIVATE, str(env))
            self.assertNotIn("KEELSHELL_CLI_FIXTURE_RECEIPT_DIR", env)
            self.assertEqual(env["KEELSHELL_CLI_FIXTURE_EARLY_RECEIPT_DIR"], str(early / "receipts"))
            self.assertEqual(env["HOME"], str(early / "home"))
            self.assertEqual(env["TMP"], str(early / "temp"))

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

    def test_inference_receipts_require_reviewed_input_for_each_post(self):
        with tempfile.TemporaryDirectory() as scratch:
            ordinary, early = Path(scratch) / "ordinary", Path(scratch) / "early"
            ordinary.mkdir()
            early.mkdir()
            observations(ordinary)
            observations(early, before_headers=True)
            installed = check.cases(ordinary)
            head = {"method": "HEAD", "path": "/api/hello", "inference": False, "auth_valid": True}
            for folder, prior in ((ordinary, None), (early, installed)):
                for path in sorted(folder.glob("*.json")):
                    original = path.read_bytes()
                    data = json.loads(original)
                    post = data["requests"][-1]
                    missing = {k: v for k, v in post.items() if k != "reviewed_input_valid"}
                    variants = [[missing], [head, missing], [dict(head, reviewed_input_valid=True), post],
                                [dict(head, auth_valid=1), post], [dict(head, inference=0), post],
                                [dict(head, path="/other"), post], [post, post], [dict(post, method="HEAD")],
                                [dict(post, path="/other")], [dict(post, model=PRIVATE)],
                                [dict(post, additional_tools=[])], [dict(post, input={"additional_tools": []})],
                                [dict(post, extra_vendor_text=PRIVATE)]]
                    variants.extend(([post, head], [head, post, head], [head, head, post]))
                    if data["kind"] == "Codex":
                        variants.append([head, post])
                    for value in (False, 0, 1, 1.0, "true", None, [], {}):
                        variants.append([dict(post, reviewed_input_valid=value)])
                    if folder == ordinary:
                        variants.append([dict(post, request_complete=True)])
                        if not data["cancellation_requested"]:
                            variants.append([dict(post, cancel_after_text_event=False)])
                    for index, requests in enumerate(variants):
                        path.write_text(json.dumps({**data, "requests": requests}), encoding="utf-8")
                        with self.subTest(case=path.stem, variant=index), self.assertRaises(check.CheckFailed):
                            check.cases(folder, installed=prior)
                    duplicate = original.replace(b'"reviewed_input_valid": true',
                                                 b'"reviewed_input_valid": false, "reviewed_input_valid": true')
                    self.assertNotEqual(original, duplicate)
                    path.write_bytes(duplicate)
                    with self.assertRaisesRegex(check.CheckFailed, "^duplicate_receipt_field$"):
                        check.cases(folder, installed=prior)
                    frames = 1 if data["cancellation_requested"] else True
                    path.write_text(json.dumps({**data, "frames": frames}), encoding="utf-8")
                    with self.subTest(case=path.stem, invalid_frames=frames):
                        with self.assertRaisesRegex(check.CheckFailed, "^invalid_frames$"):
                            check.cases(folder, installed=prior)
                    path.write_text(json.dumps({**data, "extra_vendor_text": PRIVATE}), encoding="utf-8")
                    with self.subTest(case=path.stem, extra="top"), redirect_stdout(io.StringIO()) as output:
                        result = check.write_report(
                            None, lambda: {"status": "passed", "rows": check.cases(folder, installed=prior)})
                        self.assertEqual(result, 1)
                        self.assertNotIn(PRIVATE, output.getvalue())
                        self.assertEqual(json.loads(output.getvalue())["status"], "failed")
                    valid = ([post], [head, post]) if data["kind"] == "ClaudeCode" else ([post],)
                    for requests in valid:
                        path.write_text(json.dumps({**data, "requests": requests}), encoding="utf-8")
                        row = check.cases(folder, installed=prior)[path.stem]
                        with self.subTest(case=path.stem, request_count=len(requests)):
                            self.assertIs(row.get("reviewed_input_valid"), True)
                    path.write_bytes(original)

    def test_before_headers_requires_both_filtered_parent_cases(self):
        output = installed_output(before_headers=True)
        check.check_installed_result(output, before_headers=True)
        check.check_installed_result(output.replace("\r\n", "\n"), before_headers=True)
        for bad in ("", output + output, output.replace("codex", "claude"),
                    output.replace("claude", "unknown"),
                    output.replace("... ok", "... FAILED"),
                    output.replace("running 1 test", "failures:"),
                    output.replace("... ok", "... ok\n\ntest result: FAILED."),
                    output.replace("1 passed", "0 passed", 1),
                    output.replace("13 filtered", "11 filtered", 1),
                    output.replace("0 failed", "1 failed", 1),
                    output.replace("claude", "codex", 1),
                    output.replace("\r\nok\r\n", "\r\n", 1),
                    output.replace("2 passed", "1 passed"), output.replace("12 filtered", "10 filtered"),
                    output.replace("0 ignored", "1 ignored"), output + "test result: FAILED.\n"):
            with self.assertRaisesRegex(check.CheckFailed, "^early_cancellation_count$"):
                check.check_installed_result(bad, before_headers=True)

    def test_before_headers_is_distinct_from_cancellation_after_a_delta(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            ordinary, early = root / "ordinary", root / "early"
            ordinary.mkdir()
            early.mkdir()
            observations(ordinary)
            observations(early, before_headers=True)
            installed = check.cases(ordinary)
            result = check.cases(early, installed=installed)
            self.assertEqual(len(result), 2)
            self.assertNotIn(PRIVATE, json.dumps(result))
            for kind in ("Codex", "ClaudeCode"):
                case = result[f"{kind}-isolated-before-headers"]
                self.assertEqual(case["protocol_started"], kind == "Codex")
                self.assertEqual(case["disconnect_elapsed_us"], 5_000_000)
                self.assertEqual(case["inference_requests"], 1)
                self.assertEqual(case["error"], "Cancelled")
                self.assertTrue(case["cancel_before_response_headers"])
                self.assertTrue(case["authentication_verified"] and case["cleanup_verified"])
                self.assertTrue(case["cancelled_and_disconnected"])
                self.assertFalse(case["protocol_completed"] or case["retry_observed"])
                self.assertEqual((case["text_events"], case["text_bytes"], case["response_bytes_sent"]),
                                 (0, 0, 0))
                self.assertGreater(installed[f"{kind}-isolated-cancel"]["text_events"], 0)
            path = early / "ClaudeCode-isolated-before-headers.json"
            data = json.loads(path.read_bytes())
            stages = data["observed_stages"]
            head, post = data["requests"]
            path.write_text('{"requests": [],' + json.dumps(data)[1:], encoding="utf-8")
            with self.assertRaisesRegex(check.CheckFailed, "^duplicate_receipt_field$"):
                check.cases(early, installed=installed)
            post["disconnect_elapsed_us"] = 0
            path.write_text(json.dumps(data), encoding="utf-8")
            self.assertEqual(check.cases(early, installed=installed)[path.stem]["disconnect_elapsed_us"], 0)
            bad_receipts = [
                {"kind": "Codex"}, {"probe_version": "1.1.1"}, {"error": "Timeout"},
                {"selected_directory": True}, {"frames": 1}, {"cancel_before_response_headers": False},
                {"complete_answer": True}, {"cancellation_requested": False}, {"text_bytes": 1},
                {"text_events": 1}, {"text_events": False}, {"text_bytes": 0.0},
                {"text_matches_answer_prefix": True}, {"scratch_removed": False},
                {"synthetic_login_environment": False}, {"supplier_model_or_account_used": True},
                {"project_hook_or_mcp_program_started": True}, {"diagnostics": data["diagnostics"][:1]},
                {"observed_stages": stages[:-1]}, {"observed_stages": stages + ["ProtocolCompleted"]},
                {"observed_stages": stages + ["ProtocolStarted"] * 2}, {"requests": [head]},
                {"requests": [post, head]}, {"requests": [post, post]},
                {"requests": [dict(head, path="/other"), post]},
                {"requests": [dict(head, method="POST"), post]},
                {"requests": [dict(head, auth_valid=False), post]},
            ]
            for altered in (dict(method="GET"), dict(path="/v1/responses"), dict(model=PRIVATE),
                            dict(request_complete=False), dict(auth_valid=False),
                            dict(credential_in_body=True), dict(explicit_context_present=False),
                            dict(explicit_ssh_selection_present=True), dict(tools=[PRIVATE]),
                            dict(directory_canaries=[False] * 5), dict(unreviewed_file_canary_present=True),
                            dict(cancel_after_text_event=True), dict(peer_disconnected_after_cancel=False),
                            dict(response_bytes_sent=1), dict(response_bytes_sent=False),
                            dict(disconnect_elapsed_us=-1), dict(disconnect_elapsed_us=5_000_001),
                            dict(disconnect_elapsed_us=True), dict(disconnect_elapsed_us=0.0),
                            dict(retry_observed=True)):
                bad_receipts.append({"requests": [head, {**post, **altered}]})
            for index, change in enumerate(bad_receipts):
                path.write_text(json.dumps({**data, **change}), encoding="utf-8")
                with self.subTest(index=index), self.assertRaises(check.CheckFailed):
                    check.cases(early, installed=installed)
            path.write_bytes((ordinary / "ClaudeCode-isolated-cancel.json").read_bytes())
            with self.assertRaises(check.CheckFailed):
                check.cases(early, installed=installed)
            path.unlink()
            with self.assertRaises(check.CheckFailed):
                check.cases(early, installed=installed)

    def test_denial_requires_one_named_parent_and_child_and_no_inherited_stderr(self):
        for kind, name in DENIAL_TESTS.items():
            good = denial_output(kind)
            check.check_installed_result(good, denial=kind)
            check.check_installed_result(good.replace("\r\n", "\n"), denial=kind)
            other = next(k for k in DENIAL_TESTS if k != kind)
            for bad in (good + good, good.replace(name, DENIAL_TESTS[other], 1),
                        good.replace(name, DENIAL_TESTS[other]), good.replace("... ok", "... ignored"),
                        good.replace("13 filtered", "11 filtered", 1), good.replace("13 filtered", "12 filtered"),
                        good.replace("0 failed", "1 failed"), good.replace("1 passed", "0 passed", 1),
                        good.replace("\r\nok\r\n", "\r\n"), good.replace("running 1 test", "running 1 tests"),
                        good.replace("running 1 test", "running 1 test trailing", 1),
                        good.replace("1 passed", "0 passed"), good + PRIVATE,
                        good.replace("... ok", "... ok\n" + PRIVATE), installed_output(before_headers=True)):
                with self.assertRaisesRegex(check.CheckFailed, "^authentication_denial_count$"):
                    check.check_installed_result(bad, denial=kind)
            with self.assertRaises(check.CheckFailed):
                check.check_installed_result(good, denial=kind, before_headers=True)
            with patch("subprocess.run") as run, redirect_stdout(io.StringIO()) as out:
                run.return_value = subprocess.CompletedProcess([], 0, good.encode(), PRIVATE.encode())
                with self.assertRaisesRegex(check.CheckFailed, "^authentication_denial_stderr$"):
                    check.run("authentication_denial", ["fixture"])
                self.assertEqual(run.call_args.kwargs["stderr"], subprocess.PIPE)
                run.return_value = subprocess.CompletedProcess([], 101, PRIVATE.encode(), b"")
                with self.assertRaisesRegex(check.CheckFailed, "^authentication_denial_exit_101$"):
                    check.run("authentication_denial", ["fixture"])
                lines = f"failures:\n    {name}\n    {DENIAL_TESTS[other]}\n    {PRIVATE}\n"
                run.return_value = subprocess.CompletedProcess([], 101, lines.encode(), PRIVATE.encode())
                with self.assertRaisesRegex(check.CheckFailed, f"^authentication_denial_exit_101_{name}$"):
                    check.run("authentication_denial", ["fixture", "--ignored", "--exact", name])
                self.assertNotIn(PRIVATE, out.getvalue())

    def test_denial_is_typed_reviewed_once_and_bound_to_the_installed_version(self):
        for kind in DENIAL_TESTS:
            row = denial_receipt(kind)
            version = row["probe_version"]
            obs = row["observed"]
            for started in (False, True):
                for probes in ((0, 1) if kind == "ClaudeCode" else (0,)):
                    valid = dict(row, observed=dict(obs, protocol_started=started, health_probes=probes))
                    self.assertEqual(check.checked_denial(valid, kind, version), valid)
            invalid = [None, [], dict(row, reason=PRIVATE), dict(row, kind="other"), dict(row, observed=[]),
                       dict(row, probe_version="99.22.6"), dict(row, probe_version=PRIVATE)]
            for field in row:
                invalid.append({k: v for k, v in row.items() if k != field})
                if type(row[field]) is bool:
                    invalid.extend(dict(row, **{field: v}) for v in (False, 1, "true"))
            changes = [dict(obs, extra=PRIVATE), dict(obs, posts=2), dict(obs, health_probes=2),
                       dict(obs, health_probes=-1), dict(obs, classification="Cancelled"),
                       dict(obs, classification="Timeout"), dict(obs, posts=1.0)]
            if kind == "Codex":
                changes.append(dict(obs, health_probes=1))
            for field, value in obs.items():
                changes.append({k: v for k, v in obs.items() if k != field})
                for bad in (None, str(value), [], {}, PRIVATE):
                    if bad != value:
                        changes.append(dict(obs, **{field: bad}))
                if type(value) is bool:
                    changes.append(dict(obs, **{field: int(value)}))
                    if field != "protocol_started":
                        changes.append(dict(obs, **{field: not value}))
                if type(value) is int:
                    changes.append(dict(obs, **{field: bool(value)}))
                    changes.append(dict(obs, **{field: float(value)}))
            invalid.extend(dict(row, observed=change) for change in changes)
            for index, bad in enumerate(invalid):
                with self.subTest(kind=kind, index=index), self.assertRaises(check.CheckFailed):
                    check.checked_denial(bad, kind, version)
            with self.assertRaises(check.CheckFailed):
                check.checked_denial(dict(row, probe_version=PRIVATE), kind, PRIVATE)

    def test_denial_owns_single_receipt_and_empty_unchanged_work_directories(self):
        def run(label, command, *, cwd, env, timeout):
            self.assertEqual(label, "authentication_denial")
            self.assertEqual(command, [programs[check.TEST], "--ignored", "--exact",
                                       DENIAL_TESTS[kind], "--test-threads=1"])
            self.assertEqual(timeout, 90)
            self.assertFalse(any(p.exists() for p in used))
            self.assertNotIn(cwd, used)
            used.append(cwd)
            folder = cwd / "receipts"
            self.assertEqual({p.name for p in cwd.iterdir()}, {"home", "temp", "receipts"})
            self.assertTrue(all(not any(p.iterdir()) for p in cwd.iterdir()))
            adapter = "codex" if kind == "Codex" else "claude"
            expected = {"HOME": str(cwd / "home"), "USERPROFILE": str(cwd / "home"),
                        "TMP": str(cwd / "temp"), "TEMP": str(cwd / "temp"), "TMPDIR": str(cwd / "temp"),
                        "KEELSHELL_CLI_FIXTURE_DENIAL_DIR": str(folder),
                        f"KEELSHELL_{adapter.upper()}_EXECUTABLE": str(programs[adapter])}
            if os.name == "nt":
                expected["SystemRoot"] = os.environ["SystemRoot"]
            self.assertEqual(env, expected)
            self.assertNotIn(PRIVATE, str(env))
            path = folder / f"{kind}-isolated-denied.json"
            good = json.dumps(denial_receipt(kind)).encode()
            if mode == "directory":
                path.mkdir()
            elif mode == "duplicate":
                path.write_bytes(good.replace(b'"posts": 1', b'"posts": 2, "posts": 1'))
            elif mode == "duplicate_outer":
                path.write_bytes(b'{"kind":"other",' + good[1:])
            elif mode == "extra":
                path.write_bytes(b'{"raw":"' + PRIVATE.encode() + b'",' + good[1:])
            elif mode == "digest":
                path.write_bytes(json.dumps(denial_report(kind)).encode())
            elif mode == "empty":
                path.touch()
            elif mode == "large":
                path.write_bytes(good.ljust(65536))
            elif mode == "wrong_encoding":
                path.write_bytes(good.decode().encode("utf-16"))
            elif mode == "wrong_name":
                (folder / "different.json").write_bytes(good)
            elif mode == "hard_link":
                link = base / "link.json"
                link.write_bytes(good)
                os.link(link, path)
            elif mode == "symlink":
                path.symlink_to(base / "link.json")
            elif mode == "replacement":
                folder.rename(base / "previous")
                folder.mkdir()
                path.write_bytes(good)
            elif mode != "missing":
                path.write_bytes(good)
                if mode != "valid":
                    (cwd / mode / "leftover").touch()
            return denial_output(kind)

        fake = {"SystemRoot": "system", "KEELSHELL_CLI_FIXTURE_RECEIPT_DIR": PRIVATE,
                "KEELSHELL_CLI_FIXTURE_EARLY_RECEIPT_DIR": PRIVATE, "KEELSHELL_OWNED_CLI_CASE": PRIVATE,
                "KEELSHELL_LOCAL_AGENT_PATH": PRIVATE, "CODEX_HOME": PRIVATE, "ANTHROPIC_API_KEY": PRIVATE}
        with tempfile.TemporaryDirectory() as tmp, patch.object(check, "run", side_effect=run), patch.object(
            os, "environ", fake
        ):
            base = Path(tmp).resolve()
            programs = {name: base / name for name in ("codex", "claude", check.TEST)}
            used = []
            for kind in DENIAL_TESTS:
                mode = "valid"
                self.assertEqual(check.denial_case(kind, programs, "99.22.5", base), denial_report(kind))
                self.assertFalse(used[-1].exists())
            modes = ["missing", "directory", "duplicate", "duplicate_outer", "extra", "digest", "empty", "large",
                     "wrong_name", "wrong_encoding", "home", "temp", "receipts", ".", "replacement", "hard_link"]
            if os.name != "nt":
                modes.append("symlink")
            for mode in modes:
                with self.subTest(mode=mode), redirect_stdout(io.StringIO()) as out:
                    status = check.write_report(None, lambda: check.denial_case(kind, programs, "99.22.5", base))
                    self.assertEqual(status, 1)
                    self.assertEqual(json.loads(out.getvalue())["status"], "failed")
                    self.assertNotIn(PRIVATE, out.getvalue())
                    self.assertFalse(used[-1].exists())
            junction = SimpleNamespace(st_mode=check.stat.S_IFDIR,
                                       st_file_attributes=check.stat.FILE_ATTRIBUTE_REPARSE_POINT)
            with patch.object(Path, "lstat", return_value=junction), self.assertRaises(check.CheckFailed):
                check.denial_entry(base, directory=True)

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
                names = check.IGNORED_TESTS | (REVIEW_TESTS | {check.AUTH_TEST} if label == "inventory" else set())
                return "\n".join(f"{name}: test" for name in names) + f"\n{len(names)} tests, 0 benchmarks"
            if label == "auth":
                self.assertEqual(command[1:], ["--test-threads=1"])
                return fixture_output()
            if label == "early_cancellation":
                self.assertEqual(command[1:], ["--ignored", "--exact", *sorted(check.EARLY_CANCEL),
                                              "--test-threads=1"])
                self.assertNotIn("KEELSHELL_CLI_FIXTURE_RECEIPT_DIR", options["env"])
                root = Path(options["env"]["KEELSHELL_CLI_FIXTURE_EARLY_RECEIPT_DIR"])
                self.assertEqual(root.parent, options["cwd"])
                self.assertNotEqual(root.parent, regular[-1])
                self.assertFalse(regular[-1].exists())
                root.mkdir()
                observations(root, before_headers=True)
                if leftover:
                    (root.parent / "temp" / "leftover").touch()
                return installed_output(before_headers=True)
            if label == "authentication_denial":
                kind = next(k for k, name in DENIAL_TESTS.items() if name == command[3])
                self.assertEqual(command[1:], ["--ignored", "--exact", DENIAL_TESTS[kind], "--test-threads=1"])
                folder = Path(options["env"]["KEELSHELL_CLI_FIXTURE_DENIAL_DIR"])
                (folder / f"{kind}-isolated-denied.json").write_text(json.dumps(denial_receipt(kind)))
                return denial_output(kind)
            self.assertEqual(label, "installed")
            self.assertEqual(command[1:], ["--ignored", "--exact", *sorted(check.INSTALLED), "--test-threads=1"])
            root = Path(options["env"]["KEELSHELL_CLI_FIXTURE_RECEIPT_DIR"])
            regular.append(root.parent)
            root.mkdir()
            observations(root)
            return installed

        with patch.object(check, "run", side_effect=run), patch.object(
            check, "native", side_effect=lambda path, _: path
        ), patch.object(check, "windows_architecture", return_value="x64"), patch.object(
            check, "verify_pe"
        ), patch.object(check, "digest", return_value="fixed"), patch.object(
            check, "source_digest", side_effect=lambda: next(digests, "fixed")
        ):
            regular = []
            digests = iter(["old", "new"])
            leftover = False
            good = installed = installed_output()
            with self.assertRaisesRegex(check.CheckFailed, "^inputs_changed$"):
                check.verify(Path("one"), Path("two"))
            first, second = sorted(check.INSTALLED)[:2]
            for index, installed in enumerate((
                good.replace("8 passed", "7 passed"), good.replace("6 filtered", "4 filtered"),
                good.replace("13 filtered", "11 filtered", 1), good.replace("1 passed", "0 passed", 1),
                good + good, good.replace(first, second), good.replace(first, second, 1),
                good.replace("... ok", "... FAILED", 1), good.replace("... ok", "... ignored", 1),
                good.replace("running 1 test", "running 2 tests", 1),
                good.replace("\r\nok\r\n", "\r\n", 1), good.splitlines()[-1],
            )):
                with self.subTest(index=index), self.assertRaisesRegex(check.CheckFailed, "^installed_count$"):
                    check.verify(Path("one"), Path("two"))
            installed = good.replace("\r\n", "\n")
            leftover = True
            with self.assertRaisesRegex(check.CheckFailed, "^early_fixture_cleanup$"):
                check.verify(Path("one"), Path("two"))
            leftover = False
            report = check.verify(Path("one"), Path("two"))
            self.assertEqual(len(report["installed"]), 8)
            self.assertEqual(report["authentication_tests"], 1)
            self.assertEqual(report["reviewed_input_tests"], 3)
            for row in (*report["installed"].values(), *report["early_cancellation"].values()):
                self.assertIs(row["reviewed_input_valid"], True)
            self.assertEqual(report["early_cancellation_tests"], 2)
            self.assertEqual(len(report["early_cancellation"]), 2)
            self.assertEqual(report["authentication_denial_tests"], 2)
            rows = report["authentication_denials"]
            self.assertEqual(rows, [denial_report(k) for k in DENIAL_TESTS])
            first = report["installed"]["Codex-isolated"]["receipt_sha256"]
            early = report["early_cancellation"]["ClaudeCode-isolated-before-headers"]["receipt_sha256"]
            for value in (None, "a" * 63, "A" * 64, 1, True, [], first, early, rows[0]["receipt_sha256"]):
                with self.assertRaisesRegex(check.CheckFailed, "^invalid_receipt_sha256$"):
                    check.check_receipt_hashes(report["installed"], report["early_cancellation"],
                                               [rows[0], dict(rows[1], receipt_sha256=value)])
            self.assertNotIn(PRIVATE, json.dumps(report))


if __name__ == "__main__":
    unittest.main()
