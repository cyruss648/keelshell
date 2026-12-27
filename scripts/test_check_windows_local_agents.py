"""Offline verification of the opt-in Windows CLI acquisition path."""

import hashlib
import io
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import check_windows_local_agents as win
from test_check_local_agent_cli import denial_report


PACKAGE = win.PACKAGES["x64"][0]


def pe(arch):
    return b"MZ" + bytes(58) + (64).to_bytes(4, "little") + b"PE\0\0" + win.cli.WINDOWS_MACHINES[arch].to_bytes(2, "little")


def archive(folder, entries):
    path = folder / "fixture.tgz"
    with tarfile.open(path, "w:gz") as tar:
        for name, kind, value in entries:
            entry = tarfile.TarInfo(name)
            entry.type = kind
            entry.size = len(value)
            tar.addfile(entry, io.BytesIO(value))
    return path


def case(name, version):
    return {"version": version, "receipt_sha256": hashlib.sha256(name.encode()).hexdigest()}


def metadata():
    return {"name": PACKAGE.name, "version": PACKAGE.version, "cpu": [PACKAGE.arch], "os": ["win32"],
            "dist": {"integrity": PACKAGE.integrity, "tarball": PACKAGE.tarball,
                     "signatures": [{"keyid": win.KEY_ID, "sig": "AQID"}]}}


class WindowsLocalAgentTests(unittest.TestCase):
    def test_each_cli_must_report_its_pinned_distribution_version(self):
        def acquired(package, openssl, scratch):
            return scratch / (package.adapter + ".exe"), {"version": package.version}

        for arch, packages in win.PACKAGES.items():
            with self.subTest(arch=arch), patch.object(
                win, "windows_architecture", return_value=arch
            ), patch.object(win, "openssl_path"), patch.object(
                win, "acquire", side_effect=acquired
            ), patch.object(win.cli, "verify") as verify:
                versions = {"Codex": packages[0].version.split("-")[0],
                            "ClaudeCode": packages[1].version}
                cases = {f"{kind}-{mode}{action}": case(f"{kind}-{mode}{action}", version)
                         for kind, version in versions.items()
                         for mode in ("isolated", "selected") for action in ("", "-cancel")}
                early = {f"{kind}-isolated-before-headers": case(kind, version)
                         for kind, version in versions.items()}
                report = {"installed": cases, "early_cancellation_tests": 2,
                          "early_cancellation": early, "authentication_denial_tests": 2,
                          "authentication_denials": [denial_report(k, v) for k, v in versions.items()]}
                verify.return_value = report.copy()
                self.assertIn("distributions", win.verify(None))
                for invalid in ({"early_cancellation": {}}, {"early_cancellation_tests": 1}):
                    verify.return_value = {**report, **invalid}
                    with self.assertRaisesRegex(win.CheckFailed, "^early_cancellation_count$"):
                        win.verify(None)
                # All releases must match even if the other suite agrees with the package.
                for suite in ("installed", "early_cancellation"):
                    for kind in versions:
                        verify.return_value = {**report, suite: {
                            name: {"version": "99.22.5"} if name.startswith(kind) else case
                            for name, case in report[suite].items()}}
                        with self.assertRaisesRegex(win.CheckFailed, "^distribution_version_mismatch$"):
                            win.verify(None)

    def test_both_denials_must_match_the_signed_packages_and_validated_failure_shape(self):
        def acquired(package, openssl, scratch):
            return scratch / (package.adapter + ".exe"), {"version": package.version}

        for arch, packages in win.PACKAGES.items():
            versions = {"Codex": packages[0].version.split("-")[0], "ClaudeCode": packages[1].version}
            rows = [denial_report(k, v) for k, v in versions.items()]
            report = {"installed": {f"{kind}-{mode}{action}": case(f"{kind}-{mode}{action}", version)
                                    for kind, version in versions.items()
                                    for mode in ("isolated", "selected") for action in ("", "-cancel")},
                      "early_cancellation_tests": 2,
                      "early_cancellation": {f"{kind}-isolated-before-headers": case(kind, version)
                                             for kind, version in versions.items()},
                      "authentication_denial_tests": 2, "authentication_denials": rows}
            invalid = [dict(report, authentication_denial_tests=n) for n in (True, 1, 2.0, "2", 3)]
            invalid += [dict(report, authentication_denials=v) for v in
                        ([], rows[:1], rows[::-1], rows * 2, [rows[0]] * 2, tuple(rows), None)]
            invalid += [{k: v for k, v in report.items() if k != missing}
                        for missing in ("authentication_denials", "authentication_denial_tests")]
            invalid.append(dict(report, installed={}))
            for index, row in enumerate(rows):
                obs = row["observed"]
                for digest in (None, "a" * 63, "A" * 64, [], rows[1 - index]["receipt_sha256"],
                               report["installed"]["Codex-isolated"]["receipt_sha256"],
                               report["early_cancellation"]["ClaudeCode-isolated-before-headers"]["receipt_sha256"]):
                    changed = rows.copy()
                    changed[index] = dict(row, receipt_sha256=digest)
                    invalid.append(dict(report, authentication_denials=changed))
                for change in ({"probe_version": "99.22.5"}, {"kind": rows[1-index]["kind"]},
                               {"reason": "other"}, {"synthetic_login_unchanged": 1},
                               {"observed": dict(obs, posts=True)}, {"observed": dict(obs, status_401_written=False)},
                               {"observed": dict(obs, text_absent=False)}, {"observed": dict(obs, protocol_started=1)},
                               {"observed": dict(obs, extra=True)}):
                    changed = rows.copy()
                    changed[index] = {**row, **change}
                    invalid.append(dict(report, authentication_denials=changed))
            with patch.object(win, "windows_architecture", return_value=arch), patch.object(
                win, "openssl_path"
            ), patch.object(win, "acquire", side_effect=acquired), patch.object(win.cli, "verify") as verify:
                verify.return_value = report.copy()
                self.assertEqual(win.verify(None)["authentication_denials"], rows)
                for index, bad in enumerate(invalid):
                    with self.subTest(arch=arch, index=index), self.assertRaises(win.CheckFailed):
                        verify.return_value = bad
                        win.verify(None)

    def test_non_windows_fails_before_any_download(self):
        with patch.object(win.cli.sys, "platform", "darwin"), patch.object(win, "download") as fetch:
            with self.assertRaisesRegex(win.CheckFailed, "^requires_windows$"):
                win.verify(None)
            fetch.assert_not_called()

    def test_signed_identity_and_tarball_cannot_be_substituted(self):
        with tempfile.TemporaryDirectory() as work, patch("subprocess.run") as run:
            for field, bad in [("name", "alternate"), ("version", "other"), ("cpu", ["arm64"]),
                               ("os", ["linux"]), ("integrity", "sha512-other"),
                               ("tarball", "https://registry.npmjs.org/alternate"),
                               ("signatures", []), ("signatures", [{"keyid": "other"}])]:
                data = metadata()
                (data if field in data else data["dist"])[field] = bad
                with self.assertRaises(win.CheckFailed):
                    win.verify_metadata(PACKAGE, data, "openssl", Path(work))
            run.assert_not_called()

    def test_openssl_must_verify_exact_identity_and_integrity(self):
        with tempfile.TemporaryDirectory() as work, patch("subprocess.run") as run:
            root = Path(work)
            run.return_value = subprocess.CompletedProcess([], 0, b"Verified OK\r\n")
            self.assertEqual(win.verify_metadata(PACKAGE, metadata(), "openssl", root), 1)
            args = run.call_args.kwargs
            self.assertEqual(args["input"],
                             f"{PACKAGE.name}@{PACKAGE.version}:{PACKAGE.integrity}".encode("ascii"))
            self.assertNotIn("OPENAI_API_KEY", args["env"])
            self.assertEqual((root / "signature.der").read_bytes(), b"\x01\x02\x03")
            for code, text in ((1, b"Verified OK"), (0, b"verification failed")):
                run.return_value = subprocess.CompletedProcess([], code, text)
                with self.assertRaisesRegex(win.CheckFailed, "^invalid_registry_signature$"):
                    win.verify_metadata(PACKAGE, metadata(), "openssl", root)

    def test_bad_integrity_stops_before_archive_processing(self):
        with tempfile.TemporaryDirectory() as work, patch.object(
            win, "verify_metadata", return_value=1
        ), patch.object(win, "extract") as extract, patch.object(win, "download") as fetch:
            def download(url, path, limit):
                path.write_bytes(json.dumps(metadata()).encode())
                return "sha512-wrong"
            fetch.side_effect = download
            with self.assertRaisesRegex(win.CheckFailed, "^archive_integrity$"):
                win.acquire(PACKAGE, Path("openssl"), Path(work))
            extract.assert_not_called()

    def test_selected_members_only_and_no_install_actions(self):
        for arch, packages in win.PACKAGES.items():
            for package in packages:
                with tempfile.TemporaryDirectory() as work:
                    root = Path(work)
                    src = archive(root, [
                        ("package/postinstall.js", tarfile.REGTYPE, b"must not run"),
                        ("package/other.dll", tarfile.REGTYPE, b"not copied"),
                        (package.member, tarfile.REGTYPE, pe(arch)),
                    ])
                    exe = win.extract(package, src, root)
                    self.assertEqual(set(root.iterdir()), {src, exe})
                    self.assertEqual(exe.read_bytes(), pe(arch))
                    self.assertEqual(exe.name, f"{package.adapter}.exe")

    def test_archive_paths_links_duplicates_sizes_and_wrong_pe_are_refused(self):
        regular = (PACKAGE.member, tarfile.REGTYPE, pe("x64"))
        for entries in [
            [(name, tarfile.REGTYPE, b"x"), regular]
            for name in ("package/../outside", "/package/x", "package/alt:stream",
                         "package/x\\outside", "package/file.", "package//name")
        ] + [
            [(PACKAGE.member, kind, b"")] for kind in
            (tarfile.SYMTYPE, tarfile.LNKTYPE, tarfile.FIFOTYPE, tarfile.CHRTYPE)
        ] + [
            [regular, (PACKAGE.member.upper(), tarfile.REGTYPE, pe("x64"))],
            [("package/alternate.exe", tarfile.REGTYPE, pe("x64"))],
            [(PACKAGE.member, tarfile.REGTYPE, pe("arm64"))],
            [(PACKAGE.member, tarfile.REGTYPE, b"not executable")],
            [(f"package/a{i}", tarfile.REGTYPE, b"x") for i in range(64)] + [regular],
        ]:
            with tempfile.TemporaryDirectory() as work:
                root = Path(work)
                src = archive(root, entries)
                with self.assertRaises(win.CheckFailed):
                    win.extract(PACKAGE, src, root)
        with tempfile.TemporaryDirectory() as work, patch.object(win, "LIMIT", len(regular[2])):
            root = Path(work)
            src = archive(root, [("package/a", tarfile.REGTYPE, b"x"), regular])
            with self.assertRaisesRegex(win.CheckFailed, "^unpacked_limit$"):
                win.extract(PACKAGE, src, root)

    def test_download_refuses_external_origins_redirects_and_oversize(self):
        class Response(io.BytesIO):
            status = 200

            def geturl(self):
                return location

        with tempfile.TemporaryDirectory() as work, patch("urllib.request.build_opener") as build:
            root = Path(work)
            with self.assertRaises(win.CheckFailed):
                win.download("https://registry.npmjs.org.invalid/test", root / "offsite", 4)
            build.assert_not_called()
            for name, location in [("redirect", "https://other.invalid"), ("long", PACKAGE.tarball)]:
                build.return_value.open.return_value = Response(b"12345")
                with self.assertRaises(win.CheckFailed):
                    win.download(PACKAGE.tarball, root / name, 4)
                self.assertEqual((root / name).stat().st_size, 0)
            self.assertIsNone(win.NoRedirect().redirect_request())

    def test_temporary_install_is_cleaned_after_failed_fixture(self):
        with patch.object(win, "windows_architecture", return_value="x64"), patch.object(
            win, "openssl_path", return_value="openssl"
        ), patch.object(win, "acquire") as acquire, patch.object(
            win.cli, "verify", side_effect=win.CheckFailed("installed_exit_101")
        ) as verify:
            def install(package, openssl, root):
                path = root / f"{package.adapter}.exe"
                path.write_bytes(pe(package.arch))
                return path, {}
            acquire.side_effect = install
            with self.assertRaisesRegex(win.CheckFailed, "^installed_exit_101$"):
                win.verify(None)
            self.assertEqual(acquire.call_count, 2)
            for path in verify.call_args.args:
                self.assertFalse(path.parent.exists())


if __name__ == "__main__":
    unittest.main()
