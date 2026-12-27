#!/usr/bin/env python3
"""Opt in to two pinned Windows CLI downloads and twelve owned loopback cases.

Requires native Windows x64 or ARM64, Python 3.11+, OpenSSL and the locked Cargo
dependency cache. No npm install, postinstall, provider key or real login is used.
Only the two main executables are copied into a temporary directory.
"""

import base64
from dataclasses import dataclass
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile
import time
import urllib.error
import urllib.request

import check_local_agent_cli as cli
from check_local_agent_cli import CheckFailed, require, verify_pe, windows_architecture


REGISTRY = "https://registry.npmjs.org/"
# Pin the signing key independently of the registry response. Public key and
# key ID came from https://registry.npmjs.org/-/npm/v1/keys.
KEY_ID = "SHA256:DhQ8wR5APBvFHLF/+Tc+AYvPOdTpcIDqOhxsBHRwC7U"
PUBLIC_KEY = b"""-----BEGIN PUBLIC KEY-----
MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEY6Ya7W++7aUPzvMTrezH6Ycx3c+H
OKYCcNGybJZSCJq/fd7Qa8uuAKtdIkUQtQiEKERhAmE5lMMJhP8OkDOa2g==
-----END PUBLIC KEY-----
"""
LIMIT = 512 * 1024 * 1024


@dataclass(frozen=True)
class Package:
    adapter: str
    arch: str
    name: str
    version: str
    integrity: str
    member: str

    @property
    def tarball(self):
        short = self.name.split("/")[1]
        return f"{REGISTRY}{self.name}/-/{short}-{self.version}.tgz"


PACKAGES = {
    "x64": (
        Package("codex", "x64", "@openai/codex", "0.180.0-win32-x64",
                "sha512-d2lvL89PG2IqUOoF66EeGOUP9swhXcXDrjcEUqf0oEwa6jUWbGGpi6pnZ"
                "Wugr4UsqsHNcPgMlA5JnHINRH6g0Q==",
                "package/vendor/x86_64-pc-windows-msvc/bin/codex.exe"),
        Package("claude", "x64", "@anthropic-ai/claude-code-win32-x64", "2.1.358",
                "sha512-b9yS5gEnQTGbNsu3FIhbqlgQ9g7Yplc9VCZWuOHR2Y4Wc996iZ/u8+3BE"
                "8W2IkPGn0+iqnaX/7gQ+NZbL3OHGA==",
                "package/claude.exe"),
    ),
    "arm64": (
        Package("codex", "arm64", "@openai/codex", "0.180.0-win32-arm64",
                "sha512-Xgm/yL/aXoyP3AGMPKCGf7n0MK6svAjEr9KZCjodbGnhESTLEpxgw13Qo"
                "tc4swycbqmRVLOTMvArq/jrVOFbcw==",
                "package/vendor/aarch64-pc-windows-msvc/bin/codex.exe"),
        Package("claude", "arm64", "@anthropic-ai/claude-code-win32-arm64", "2.1.358",
                "sha512-+49l2YkBogKLJ8BRJD4VqlEIyvonG7vhBbvnN4OM09Pjd8XiIo3/aPL+n"
                "qFIJG4TW9Y18brgp6+AH8H4NNX0IQ==",
                "package/claude.exe"),
    ),
}


def openssl_path(explicit):
    if explicit:
        candidates = [explicit]
    else:
        candidates = []
        if prefix := os.environ.get("ProgramFiles"):
            candidates.extend(Path(prefix) / name for name in (
                "Git/usr/bin/openssl.exe", "OpenSSL-Win64/bin/openssl.exe"))
        # Do not search the working directory for a bare command on Windows.
        candidates.extend(Path(folder) / "openssl.exe" for folder in os.get_exec_path() if folder)
    for path in candidates:
        if path.is_absolute() and path.suffix.lower() == ".exe" and path.is_file():
            return cli.native(path, "invalid_openssl_path")
    raise CheckFailed("openssl_executable_required")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def download(url, path, limit):
    # Only constructed registry URLs can reach here. Avoid ambient proxy
    # credentials, arbitrary redirects and Node/npm configuration entirely.
    require(url.startswith(REGISTRY), "unexpected_registry")
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())
    deadline = time.monotonic() + 240
    digest = hashlib.sha512()
    size = 0
    try:
        with opener.open(url, timeout=30) as response, path.open("xb") as output:
            require(response.status == 200 and response.geturl() == url, "unexpected_registry_response")
            while chunk := response.read1(1024 * 1024):
                size += len(chunk)
                require(size <= limit and time.monotonic() < deadline, "download_limit")
                output.write(chunk)
                digest.update(chunk)
    except urllib.error.HTTPError as error:
        error.close()
        raise CheckFailed("registry_http_error") from None
    except (OSError, http.client.HTTPException):
        raise CheckFailed("registry_request_failed") from None
    return "sha512-" + base64.b64encode(digest.digest()).decode("ascii")


def verify_metadata(package, metadata, openssl, work):
    dist = metadata["dist"]
    require(metadata["name"] == package.name and metadata["version"] == package.version
            and metadata["os"] == ["win32"] and metadata["cpu"] == [package.arch]
            and dist["tarball"] == package.tarball and dist["integrity"] == package.integrity,
            "unexpected_registry_metadata")
    signatures = dist["signatures"]
    require(isinstance(signatures, list) and 1 <= len(signatures) <= 4, "missing_signature")
    message = f"{package.name}@{package.version}:{package.integrity}".encode("ascii")
    public, signature = work / "registry.pem", work / "signature.der"
    public.write_bytes(PUBLIC_KEY)
    env = {"HOME": str(work), "USERPROFILE": str(work)}
    if os.name == "nt":
        env["SystemRoot"] = os.environ["SystemRoot"]
    for record in signatures:
        require(record["keyid"] == KEY_ID and len(record["sig"]) <= 128, "untrusted_signing_key")
        signature.write_bytes(base64.b64decode(record["sig"], validate=True))
        try:
            result = subprocess.run(
                [openssl, "dgst", "-sha256", "-verify", public.name, "-signature", signature.name],
                cwd=work, env=env, input=message, capture_output=True, timeout=15, check=False)
        except (OSError, subprocess.TimeoutExpired):
            raise CheckFailed("openssl_unavailable") from None
        require(result.returncode == 0 and result.stdout.strip() == b"Verified OK",
                "invalid_registry_signature")
    return len(signatures)


def extract(package, archive, work):
    # Copy a single allowlisted member to a fixed local name. Other package
    # entries never become paths, commands, DLLs or hooks on the runner.
    executable = work / f"{package.adapter}.exe"
    seen = set()
    total = 0
    try:
        with tarfile.open(archive, mode="r:gz") as tar:
            for entry in tar:
                name = entry.name
                parts = name.split("/")
                require(len(seen) < 64 and len(name) <= 240 and parts[0] == "package"
                        and len(parts) > 1 and name.lower() not in seen
                        and all(re.fullmatch(r"[a-zA-Z0-9_+-][a-zA-Z0-9_+.-]*", part)
                                and not part.endswith(".") for part in parts)
                        and entry.type in (tarfile.REGTYPE, tarfile.AREGTYPE)
                        and entry.sparse is None and 0 < entry.size <= LIMIT, "invalid_archive_member")
                seen.add(name.lower())
                total += entry.size
                require(total <= LIMIT, "unpacked_limit")
                if name == package.member:
                    with tar.extractfile(entry) as stream, executable.open("xb") as output:
                        shutil.copyfileobj(stream, output, 1024 * 1024)
                    require(executable.stat().st_size == entry.size, "incomplete_executable")
    except (tarfile.TarError, EOFError):
        raise CheckFailed("invalid_archive") from None
    require(executable.is_file(), "missing_executable")
    verify_pe(executable, package.arch)
    return executable


def acquire(package, openssl, root):
    work = root / package.adapter
    work.mkdir()
    metadata = work / "metadata.json"
    download(f"{REGISTRY}{package.name}/{package.version}", metadata, 1024 * 1024)
    signatures = verify_metadata(package, json.loads(metadata.read_bytes()), openssl, work)
    archive = work / "package.tgz"
    integrity = download(package.tarball, archive, 256 * 1024 * 1024)
    require(integrity == package.integrity, "archive_integrity")
    executable = extract(package, archive, work)
    archive.unlink()
    return executable, {"name": package.name, "version": package.version, "integrity": integrity,
                        "verified_signatures": signatures, "machine": package.arch}


def verify(explicit):
    arch = windows_architecture()
    openssl = openssl_path(explicit)
    with tempfile.TemporaryDirectory(prefix="ks-win-", dir=os.environ.get("RUNNER_TEMP")) as scratch:
        binaries, distributions = {}, {}
        for package in PACKAGES[arch]:
            binaries[package.adapter], distributions[package.adapter] = acquire(
                package, openssl, Path(scratch).resolve())
        report = cli.verify(binaries["codex"], binaries["claude"], scratch_parent=scratch)
        # The general runner allows any consistent CLI version. These downloads
        # must also match the release advertised by each signed package.
        expected = {
            "Codex": distributions["codex"]["version"].removesuffix(f"-win32-{arch}"),
            "ClaudeCode": distributions["claude"]["version"],
        }
        installed = report["installed"]
        require(type(installed) is dict and set(installed) == {
            f"{kind}-{mode}{action}" for kind in expected
            for mode in ("isolated", "selected") for action in ("", "-cancel")
        }, "installed_count")
        early = report["early_cancellation"]
        require(type(early) is dict and set(early) == {f"{kind}-isolated-before-headers" for kind in expected}
                and type(report["early_cancellation_tests"]) is int
                and report["early_cancellation_tests"] == 2, "early_cancellation_count")
        for suite in (installed, early):
            for name, case in suite.items():
                require(case["version"] == expected[name.partition("-")[0]],
                        "distribution_version_mismatch")
        denials = report.get("authentication_denials")
        require(type(denials) is list and type(report.get("authentication_denial_tests")) is int
                and report["authentication_denial_tests"] == len(denials) == 2,
                "authentication_denial_count")
        for kind, row in zip(expected, denials, strict=True):
            require(type(row) is dict and row.get("probe_version") == expected[kind],
                    "distribution_version_mismatch")
            cli.checked_denial({k: v for k, v in row.items() if k != "receipt_sha256"}, kind, expected[kind])
        cli.check_receipt_hashes(installed, early, denials)
        report["distributions"] = distributions
        return report


def main(argv=None):
    parser = cli.Parser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--openssl", type=Path, help="Absolute OpenSSL executable for npm verification")
    parser.add_argument("--json-report", type=Path, help="Create a new credential-free JSON report")
    options = parser.parse_args(argv)
    return cli.write_report(options.json_report, lambda: verify(options.openssl))


if __name__ == "__main__":
    raise SystemExit(main())
