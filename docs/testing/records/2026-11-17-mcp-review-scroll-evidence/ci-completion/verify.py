#!/usr/bin/env python3
"""Verify the sealed prior-39d CI capsule with the Python standard library.

Archives and Git bodies stay in memory. No archived helper is imported or run.
The default is offline; optional Git reads use bounded cat-file --batch only.
"""

import argparse
import base64
import collections
import datetime
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tarfile
import time
import zipfile
import zlib


BASE = Path(__file__).resolve().parent
ROOT = BASE.parents[4]
SOURCE = "39d9041f350e30788b39121959d2ae7f7efea043"
AGGREGATE = "5b5c1d2887d21ecf7e721d212e81f9f64acfe574b6ba32689dd9c6ad0cbb1e12"
ARCHIVE_SHA = "a166a371bcecc34d4fe0f971b68b54e6fe1a4fcd78355a7ac26aab8de82b1e43"
EXCLUDED = "source/777-git-blobs.batch"
EXCLUDED_SHA = "601b324a0fc1c1534c56b3ee4a0285ce779f9b8e02aa3e616264c9c80f77b56e"
EXCLUDED_BYTES = 19357605
DECISION = "APPROVE_LIMITED_WITH_REVIEW_CORRECTIONS_QUALITY_PENDING"
MAIN = "docs/testing/records/2026-11-17-mcp-review-scroll-evidence/"
KEYS = ("passed", "failed", "ignored", "measured", "filtered_out")
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
STAMP = re.compile(r"^\d{4}-\d\d-\d\dT[\d:.]+Z ?")
RUST_ROW = re.compile(r"^test (.+?) \.\.\. (ok|ignored|FAILED)(?:,.*)?$")
PYTHON_ROW = re.compile(r"^(test\S*.*?) \.\.\. (ok|skipped(?: .*)?)$")
CHECKS = collections.Counter()
COMMANDS = []


class InvalidEvidence(Exception):
    """A capsule invariant was not satisfied."""


def check(condition, label):
    """Count a check, failing without including any evidence body."""
    if not condition:
        raise InvalidEvidence(label)
    CHECKS[label.split(":", 1)[0]] += 1


def sha(data):
    return hashlib.sha256(data).hexdigest()


def oid(kind, body):
    return hashlib.sha1(
        kind.encode("ascii") + b" " + str(len(body)).encode("ascii") + b"\0" + body
    ).hexdigest()


def load(data):
    return json.loads(data)


def safe_name(name):
    p = PurePosixPath(name)
    return (
        bool(name)
        and not p.is_absolute()
        and p.as_posix() == name
        and all(part not in ("", ".", "..") for part in p.parts)
        and not any(char in name for char in "\\\0\r\n:")
    )


def untar(raw, manifest, label):
    check(len(raw) == manifest["bytes"] and sha(raw) == manifest["sha256"],
          label + ":archive digest/length")
    entries = manifest["files"]
    expected = {entry["member"]: entry for entry in entries}
    check(len(expected) == len(entries) == manifest["members"],
          label + ":unique manifest members")
    result = {}
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as archive:
        members = archive.getmembers()
        check(len(members) == len(expected), label + ":member count")
        for member in members:
            check(member.isfile() and safe_name(member.name)
                  and member.name not in result and member.name in expected,
                  label + ":regular unique safe member")
            declared = expected[member.name]
            check(member.size == declared["bytes"] and 0 <= member.size <= 64 * 1024**2,
                  label + ":member size")
            body = archive.extractfile(member).read()
            check(len(body) == declared["bytes"] and sha(body) == declared["sha256"],
                  label + ":member digest")
            result[member.name] = body
    check(set(result) == set(expected)
          and sum(map(len, result.values())) == manifest["logical_bytes"],
          label + ":complete logical inventory")
    return result


def verify_checksum_file(data, prefix, missing=None):
    expected = {}
    for line in data[prefix + "/SHA256SUMS"].decode("utf-8").splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  (.+)", line)
        check(match is not None, "checksum:syntax")
        digest, name = match.groups()
        check(safe_name(name) and name not in expected, "checksum:unique safe path")
        expected[name] = digest
    actual = {name[len(prefix) + 1:] for name in data if name.startswith(prefix + "/")}
    actual.remove("SHA256SUMS")
    absent = {missing} if missing else set()
    check(set(expected) == actual | absent, "checksum:exact coverage with exclusion")
    for name, digest in expected.items():
        if name == missing:
            check(digest == EXCLUDED_SHA, "checksum:excluded digest metadata")
        else:
            check(sha(data[prefix + "/" + name]) == digest, "checksum:archived body")
    return len(expected), len(actual)


def parse_batch(raw):
    """Read exact cat-file stdout framing without exposing blob bodies."""
    result, offset = [], 0
    while offset < len(raw):
        end = raw.index(b"\n", offset)
        header = raw[offset:end].decode("ascii").split()
        check(len(header) == 3 and re.fullmatch(r"[0-9a-f]{40}", header[0])
              and header[1] in ("blob", "tree", "commit"),
              "git:complete batch object header")
        length = int(header[2])
        offset = end + 1
        check(0 <= length <= 64 * 1024**2 and offset + length < len(raw)
              and raw[offset + length:offset + length + 1] == b"\n",
              "git:exact batch body framing")
        body = raw[offset:offset + length]
        check(oid(header[1], body) == header[0], "git:object content identity")
        result.append((header[0], header[1], body))
        offset += length + 1
    return result


def git_batch(stdin, purpose):
    """Run one read-only Git reader, bounded at 45 seconds plus reap time."""
    argv = ["git", "--no-optional-locks", "--no-replace-objects", "cat-file", "--batch"]
    env = {key: value for key, value in os.environ.items()
           if not key.startswith("GIT_TRACE")}
    env.update(GIT_OPTIONAL_LOCKS="0", GIT_NO_LAZY_FETCH="1", GIT_TERMINAL_PROMPT="0")
    started, clock = datetime.datetime.now(datetime.timezone.utc), time.monotonic()
    process = subprocess.Popen(argv, cwd=ROOT, env=env, stdin=subprocess.PIPE,
                               stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    timed_out = False
    try:
        stdout, stderr = process.communicate(stdin, timeout=45)
    except subprocess.TimeoutExpired:
        timed_out = True
        process.kill()
        stdout, stderr = process.communicate(timeout=5)
    COMMANDS.append({
        "purpose": purpose, "argv": argv, "cwd_repo_relative": ".",
        "pid": process.pid, "started_at_utc": started.isoformat(),
        "finished_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "timeout_seconds": 45, "reap_timeout_seconds": 5,
        "elapsed_seconds": round(time.monotonic() - clock, 6),
        "returncode": process.returncode, "timed_out": timed_out,
        "termination": "killed_after_timeout" if timed_out else "natural",
        "reaped": process.returncode is not None,
        "stdin": {"bytes": len(stdin), "sha256": sha(stdin)},
        "stdout": {"bytes": len(stdout), "sha256": sha(stdout)},
        "stderr": {"bytes": len(stderr), "sha256": sha(stderr)},
    })
    check(not timed_out and process.returncode == 0 and not stderr,
          "git:bounded successful read")
    return stdout, parse_batch(stdout)


def parse_tree(body):
    entries, offset = {}, 0
    while offset < len(body):
        space = body.index(b" ", offset)
        null = body.index(b"\0", space)
        mode = body[offset:space].decode("ascii")
        name = body[space + 1:null].decode("utf-8")
        check(safe_name(name) and "/" not in name and name not in entries
              and mode in ("40000", "100644", "100755")
              and null + 21 <= len(body), "source:tree entry")
        entries[name] = (mode, body[null + 1:null + 21].hex())
        offset = null + 21
    return entries


def source_proof(data, bind):
    proof = load(data["review/originals/source-proof/proof.json"])
    objects = {}
    for item in proof["objects"]:
        body = base64.b64decode(item["body_base64"], validate=True)
        check(item["kind"] in ("tree", "commit") and item["oid"] not in objects
              and oid(item["kind"], body) == item["oid"], "source:saved object proof")
        objects[item["oid"]] = (item["kind"], body)
    check(len(objects) == 166 and proof["source"] == SOURCE
          and objects[SOURCE][0] == "commit", "source:exact old commit")
    root_tree = objects[SOURCE][1].split(b"\n", 1)[0].decode("ascii")
    check(root_tree == "tree " + proof["root_tree"], "source:commit root tree")
    trees = {key: parse_tree(body) for key, (kind, body) in objects.items()
             if kind == "tree"}

    def resolve(path):
        check(safe_name(path), "source:safe frozen path")
        tree = proof["root_tree"]
        parts = path.split("/")
        for number, part in enumerate(parts):
            mode, value = trees[tree][part]
            if number == len(parts) - 1:
                check(mode in ("100644", "100755"), "source:committed blob path")
                return value
            check(mode == "40000", "source:committed parent tree")
            tree = value
        raise InvalidEvidence("source:empty path")

    frozen = load(data["collector/source/integration-inputs-r2.json"])
    binding = load(data["collector/source/binding-777.json"])
    inputs = frozen["inputs"]
    aggregate = sha(json.dumps(inputs, sort_keys=True, separators=(",", ":")).encode())
    check(len(inputs) == frozen["count"] == binding["count"] == 777
          and aggregate == frozen["aggregate_sha256"] == binding["aggregate_sha256"]
          == AGGREGATE and binding["source"] == SOURCE,
          "source:777 frozen metadata aggregate")
    check(len({row["path"] for row in inputs}) == 777
          and len(binding["inputs"]) == 777, "source:unique metadata inputs")
    for row, bound in zip(inputs, binding["inputs"]):
        check(all(bound[key] == row[key] for key in ("path", "bytes", "sha256"))
              and bound["actual_bytes"] == row["bytes"]
              and bound["actual_sha256"] == row["sha256"]
              and bound["equal"] is True
              and resolve(row["path"]) == bound["git_blob_oid"],
              "source:frozen metadata and committed blob membership")
    required = {row["path"] for row in inputs} | {MAIN + "manifest.json",
                                                MAIN + "originals.tar.gz"}
    check(set(proof["required_paths"]) == required, "source:proof path coverage")
    for name in ("manifest.json", "originals.tar.gz"):
        check(oid("blob", data["collector/source/git-show/" + MAIN + name])
              == resolve(MAIN + name), "source:old main evidence Git blob")
    nested_manifest = load(data["collector/source/git-show/" + MAIN + "manifest.json"])
    nested = untar(data["collector/source/git-show/" + MAIN + "originals.tar.gz"],
                   nested_manifest, "old-main")
    check(len(nested) == 555 and nested["integration/inputs-r2.json"]
          == data["collector/source/integration-inputs-r2.json"],
          "source:555 old evidence members and exact frozen record")
    stdin = data["collector/source/777-git-blobs.batch.stdin"]
    check(stdin == "".join(SOURCE + ":" + row["path"] + "\n" for row in inputs).encode(),
          "source:exact historical 777 requests")
    receipt = load(data["collector/source/777-git-blobs.batch.receipt.json"])
    check(receipt["stdout"]["bytes"] == EXCLUDED_BYTES
          and receipt["stdout"]["sha256"] == EXCLUDED_SHA
          and receipt["stdin"]["bytes"] == len(stdin)
          and receipt["stdin"]["sha256"] == sha(stdin)
          and receipt["returncode"] == 0 and receipt["reaped"] is True,
          "source:excluded historical stream receipt metadata")
    if bind:
        raw, results = git_batch(stdin, "bind exact 777 old-source blobs")
        check(len(raw) == EXCLUDED_BYTES and sha(raw) == EXCLUDED_SHA,
              "source:excluded stream reconstructed exact length/digest")
        check(len(results) == 777, "source:all 777 Git bodies obtained")
        for row, bound, (object_id, kind, body) in zip(inputs, binding["inputs"], results):
            check(kind == "blob" and object_id == bound["git_blob_oid"]
                  and len(body) == row["bytes"] and sha(body) == row["sha256"],
                  "source:old Git body bytes and SHA256")
    return {
        "source": SOURCE, "inputs": 777, "aggregate_sha256": aggregate,
        "commit_tree_proof_objects": 166, "old_main_archive_members": 555,
        "binding": "777 live Git bodies and excluded stream reverified in memory" if bind
                   else "offline metadata and tree membership; excluded bodies not re-read",
        "excluded_stream_reconstructed": bind,
    }


def clean_lines(raw):
    return [STAMP.sub("", ANSI.sub("", line)).strip()
            for line in raw.decode("utf-8").splitlines()]


def verify_rust(raw, inventory, label, workspace=False):
    """Reconcile canonical names, indexed original rows, declarations and totals."""
    lines = clean_lines(raw)
    totals = {kind: collections.Counter() for kind in ("ordinary", "rustdoc")}
    groups = collections.Counter()
    covered = set()
    for group in inventory["groups"]:
        start, end = group["start_line"], group["summary_line"]
        check(1 <= start < end <= len(lines), "rust:" + label + " range")
        declaration = re.fullmatch(r"running (\d+) tests?", lines[start - 1])
        check(declaration is not None and int(declaration[1]) == group["declared_tests"]
              == len(group["tests"]), "rust:" + label + " declaration")
        header = group["header_line"]
        if header:
            marker = "Doc-tests" if group["kind"] == "rustdoc" else "Running"
            match = re.search(marker + r"\s+(.+)$", lines[header - 1])
            check(match is not None and match[1] == group["name"],
                  "rust:" + label + " canonical raw group header")
        local_rows = {}
        for number in range(start + 1, end):
            match = RUST_ROW.fullmatch(lines[number - 1])
            if match:
                local_rows[number] = (match[1], match[2])
        saved_rows = {row["line"]: (row["name"], row["status"]) for row in group["tests"]}
        check(len(saved_rows) == len(group["tests"]) and local_rows == saved_rows
              and len({row["name"] for row in group["tests"]}) == len(saved_rows),
              "rust:" + label + " complete unique named rows")
        for row in group["tests"]:
            check(row["line"] not in covered
                  and local_rows[row["line"]] == (row["name"], row["status"]),
                  "rust:" + label + " individual name/status/line")
            covered.add(row["line"])
        counts = collections.Counter(status for _, status in local_rows.values())
        summary = group["summary"]
        check(counts["ok"] == summary["passed"]
              and counts["ignored"] == summary["ignored"]
              and counts["FAILED"] == summary["failed"]
              and set(counts) <= {"ok", "ignored", "FAILED"},
              "rust:" + label + " row status totals")
        match = re.search(
            r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; "
            r"(\d+) measured; (\d+) filtered out;", lines[end - 1])
        check(match is not None
              and dict(zip(KEYS, map(int, match.groups()))) == summary,
              "rust:" + label + " raw result totals")
        totals[group["kind"]].update(summary)
        groups[group["kind"]] += 1
    for kind in ("ordinary", "rustdoc"):
        check(dict(totals[kind]) == inventory[kind]
              or (not groups[kind] and not any(inventory[kind].values())),
              "rust:" + label + " aggregate counters")
        check(groups[kind] == inventory[kind + "_groups"],
              "rust:" + label + " aggregate groups")
    if workspace:
        all_rows = {number for number, line in enumerate(lines, 1)
                    if 723 <= number <= 5664 and RUST_ROW.fullmatch(line)}
        declarations = {number for number, line in enumerate(lines, 1)
                        if 723 <= number <= 5664 and re.fullmatch(r"running \d+ tests?", line)}
        check(covered == all_rows and len(covered) == 3546
              and declarations == {group["start_line"] for group in inventory["groups"]},
              "rust:all 3546 Ubuntu rows and declarations covered")
    return len(covered)


def verify_python(raw, inventories, label):
    lines = clean_lines(raw)
    for inventory in inventories:
        end = inventory["summary_line"]
        match = re.fullmatch(r"Ran (\d+) tests? in [\d.]+s", lines[end - 1])
        check(match is not None and int(match[1]) == inventory["run"],
              "python:" + label + " run count")
        outcome = next(line for line in lines[end:end + 5] if line.startswith("OK"))
        skip = re.fullmatch(r"OK(?: \(skipped=(\d+)\))?", outcome)
        check(skip is not None and int(skip[1] or 0) == inventory["skipped"]
              and inventory["failed"] == 0
              and inventory["passed"] + inventory["skipped"] == inventory["run"],
              "python:" + label + " skip and success totals")
        if inventory["method"] == "compact unittest status inventory":
            status = lines[end - 3]
            check(re.fullmatch(r"[.s]+", status) is not None
                  and len(status) == inventory["run"]
                  and status.count("s") == inventory["skipped"],
                  "python:quiet main compact status characters")
            continue
        tests = inventory["tests"]
        check(len(tests) == inventory["run"] and len({row["line"] for row in tests})
              == len({row["name"] for row in tests}) == len(tests),
              "python:" + label + " unique named inventory")
        statuses = collections.Counter()
        for row in tests:
            match = PYTHON_ROW.fullmatch(lines[row["line"] - 1])
            check(match is not None and match[1] == row["name"]
                  and match[2] == row["status"], "python:" + label + " named raw row")
            statuses["skipped" if row["status"].startswith("skipped") else "passed"] += 1
        check(statuses["passed"] == inventory["passed"]
              and statuses["skipped"] == inventory["skipped"],
              "python:" + label + " named statuses")


def verify_zips(data, assertions):
    inventories = load(data["collector/analysis/final/zip-inventory.json"])
    saved = {row["path"]: row for row in assertions["zips"]["archives"]}
    result, members = {}, 0
    check(len(inventories) == len(saved) == 5, "zip:five original ZIPs")
    for item in inventories:
        path = item["path"]
        raw = data["collector/" + path]
        check(len(raw) == item["bytes"] == saved[path]["bytes"]
              and sha(raw) == item["sha256"] == saved[path]["sha256"],
              "zip:original length and local digest")
        expected = {row["member"]: row for row in item["members"]}
        review = {row["path"]: row for row in saved[path]["members"]}
        check(len(expected) == len(item["members"])
              and len(review) == len(saved[path]["members"])
              and set(expected) == set(review), "zip:saved inventories agree")
        contents = {}
        with zipfile.ZipFile(io.BytesIO(raw)) as archive:
            check(archive.testzip() is None, "zip:all original CRCs")
            for info in archive.infolist():
                if info.is_dir():
                    check(safe_name(info.filename.rstrip("/")), "zip:safe directory name")
                    continue
                name = info.filename
                check(safe_name(name) and name in expected and name not in contents,
                      "zip:safe unique original member")
                body = archive.read(info)
                row = expected[name]
                check(len(body) == info.file_size == row["bytes"] == review[name]["bytes"]
                      and sha(body) == row["sha256"] == review[name]["sha256"]
                      and f"{zlib.crc32(body) & 0xffffffff:08x}" == row["crc32"]
                      == f"{info.CRC:08x}", "zip:member bytes SHA256 and CRC")
                contents[name] = body
        check(set(contents) == set(expected), "zip:complete file inventory")
        result[path] = contents
        members += len(contents)
    check(members == assertions["zips"]["zip_member_count"] == 118,
          "zip:118 original file members")
    artifact_paths = [
        ("originals/windows-api-44053769378/artifacts/14313759477", 44053769378),
        ("originals/windows-ssh-44053769444/artifacts/14314502976", 44053769444),
        ("pending-quality/artifacts/14316751764", 44053769445),
    ]
    for path, run in artifact_paths:
        metadata = load(data["collector/" + path + ".json"])
        body = data["collector/" + path + ".zip"]
        check(metadata["id"] == int(path.rsplit("/", 1)[1])
              and metadata["workflow_run"]["id"] == run
              and metadata["workflow_run"]["head_sha"] == SOURCE
              and metadata["size_in_bytes"] == len(body)
              and metadata["digest"] == "sha256:" + sha(body),
              "zip:official artifact identity size and digest")
    check(assertions["zips"]["artifact_count_from_metadata"] == 3,
          "zip:three captured official artifacts")
    return result


def verify_saved_review(data):
    decision = load(data["review/decision.json"])
    assertions = load(data["review/independent-assertions.json"])
    checks = load(data["collector/analysis/final/checks.json"])
    controls = load(data["review/verifier-controls.json"])
    check(len(checks) == 9120 and all(row["passed"] is True for row in checks),
          "saved:9120 collector assertions")
    check(assertions["source"] == decision["source"] == SOURCE
          and assertions["decision"] == decision["decision"] == DECISION
          and len(assertions["assertions"]) == assertions["offline_assertions_passed"]
          == decision["verification"]["assertions_passed"] == 9731
          and assertions["offline_assertions_failed"] == 0
          and all(row["passed"] is True for row in assertions["assertions"]),
          "saved:9731 final independent assertions")
    check(len(controls["controls"]) == controls["passed"]
          == decision["verification"]["verifier_controls_passed"] == 8
          and controls["failed"] == 0
          and all(row["passed"] is True for row in controls["controls"]),
          "saved:eight independent controls")
    check(decision["finding_counts"] == {"P0": 0, "P1": 0, "P2": 0, "P3": 2}
          and [row["status"] for row in decision["findings"]]
          == ["DISCLOSED_NONBLOCKING_HISTORY", "CORRECTION_SUPPLIED_IN_REVIEW_SUPPLEMENT"]
          and assertions["cadence"]["first_recheck_interval_seconds"] == 77.744172
          and assertions["cadence"]["extended_deadline"] is False,
          "saved:both P3 findings retained")
    for name in ("verify-r6.receipt.json", "verify-controls-final.receipt.json"):
        receipt = load(data["review/" + name])
        check(receipt["returncode"] == 0 and receipt["reaped"] is True
              and receipt["timed_out"] is False, "saved:final reviewer bounded receipt")
    return decision, assertions


def verify_outcomes(data, zips, decision):
    observation = load(data["review/originals/quality-44053769445/observation.json"])
    run = load(data["review/originals/quality-44053769445/run.json"])
    jobs = load(data["review/originals/quality-44053769445/jobs.json"])["jobs"]
    check(run["id"] == observation["run_id"] == 44053769445
          and run["head_sha"] == observation["source"] == SOURCE
          and run["status"] == observation["status"] == "in_progress"
          and run["conclusion"] is observation["conclusion"] is None
          and observation["observation_finished_at_utc"]
          == decision["quality_observed_at_utc"] == "2026-11-17T09:48:08.823250+00:00",
          "outcome:pending Quality exact saved snapshot")
    check({row["id"]: (row["status"], row["conclusion"]) for row in jobs} == {
        133937766397: ("in_progress", None),
        133937766827: ("completed", "success"),
        133937766969: ("completed", "success"),
    } and decision["overall_quality"] == "PENDING",
        "outcome:job metadata only for Windows and macOS")
    for name, run_id in (("windows-api", 44053769378), ("windows-ssh", 44053769444)):
        metadata = load(data[f"collector/originals/{name}-{run_id}/run.json"])
        check(metadata["id"] == run_id and metadata["head_sha"] == SOURCE
              and metadata["status"] == "completed" and metadata["conclusion"] == "success"
              and metadata["run_attempt"] == 1, "outcome:exact completed push run")
    isolated = load(data["collector/originals/windows-api-44053769378/jobs/"
                         "133937768304.json"])
    check(isolated["conclusion"] == "skipped", "outcome:API isolated SSH skipped")
    api = zips["originals/windows-api-44053769378/artifacts/14313759477.zip"]
    ssh = zips["originals/windows-ssh-44053769444/artifacts/14314502976.zip"]
    check(load(api["receipt.json"])["native_gui"] == "UNRUN"
          and load(api["receipt.json"])["ssh"] == "UNRUN"
          and load(ssh["receipt.json"])["native_gui"] == "UNRUN",
          "outcome:native and direct SSH unrun")
    seal, cleanup = load(ssh["ssh-debug-originals.json"]), load(ssh["ssh-debug-cleanup.json"])
    inventory = load(data["review/inventories/windows-processes.json"])
    check(seal == inventory["seal"] and cleanup == inventory["cleanup"],
          "outcome:original process inventory equality")
    check(seal["state"] == "HOLD" and seal["terminal_proven"] is False
          and seal["job_active_processes"] == seal["pending_process_objects"] == 1
          and seal["owned_handles_remaining"] == 22, "outcome:SSH seal HOLD retained")
    identities = lambda rows: {(row["pid"], row["creation_time"]) for row in rows}
    check(len(seal["admissions"]) == len(cleanup["admissions"]) == 21
          and len(identities(seal["admissions"])) == 21
          and identities(seal["admissions"]) == identities(cleanup["admissions"]),
          "outcome:21 original identities")
    nonmasters = [row for row in seal["admissions"] if not row["is_master"]]
    check(len(nonmasters) == 20
          and all(row["natural_terminal_before_cleanup"] is True for row in nonmasters)
          and collections.Counter(row["exit_code"] for row in nonmasters)
          == {0: 14, 255: 5, 1: 1}, "outcome:nonmaster natural nonzero exits")
    masters = [row for row in cleanup["admissions"] if row["is_master"]]
    check(len(masters) == 1 and masters[0]["exit_code"] == 125
          and masters[0]["natural_terminal_before_cleanup"] is False,
          "outcome:master cleanup125 nonnatural")
    check(cleanup["state"] == "PASS" and cleanup["terminal_proven"] is True
          and cleanup["closed"] is True
          and all(cleanup[key] == 0 for key in ("job_active_processes",
                  "pending_process_objects", "owned_handles_remaining", "debug_connections"))
          and load(ssh["owned-sshd.receipt.json"])["observed_exit"] is None,
          "outcome:cleanup success and outer exit UNKNOWN")


def verify_inventories(data, zips, assertions, decision):
    raw = data["collector/pending-quality/jobs/133937766827-retry.log"]
    ubuntu = load(data["review/inventories/ubuntu-rust.json"])
    check(ubuntu == assertions["inventories"]["ubuntu-rust"],
          "inventory:canonical Ubuntu matches final review")
    verify_rust(raw, ubuntu, "Ubuntu", workspace=True)
    check(ubuntu["ordinary"] == dict(zip(KEYS, (3462, 0, 69, 0, 0)))
          and ubuntu["ordinary_groups"] == 96
          and ubuntu["rustdoc"] == dict(zip(KEYS, (15, 0, 0, 0, 0)))
          and ubuntu["rustdoc_groups"] == 6, "inventory:exact Ubuntu counts")
    collector = load(data["collector/analysis/final/inventories/partial-ubuntu-24.04-rust.json"])
    agreement = load(data["review/collector-agreement.json"])
    differences = []
    for old, corrected in zip(collector["groups"], ubuntu["groups"]):
        check([(row["name"], row["status"], row["line"]) for row in old["tests"]]
              == [(row["name"], row["status"], row["line"]) for row in corrected["tests"]]
              and old["declaration_line"] == corrected["start_line"],
              "inventory:all original names statuses and lines retained")
        header = re.sub(r"^(Running|Doc-tests)\s+", "", old["runner_header"])
        if header != corrected["name"]:
            differences.append(corrected["start_line"])
    check(len(collector["groups"]) == len(ubuntu["groups"]) == 102
          and differences == [3475, 5359]
          and [row["declaration_line"] for row in agreement["header_discrepancies"]]
          == differences and agreement["individual_test_rows"] == 3546,
          "inventory:exact two corrected group attributions")
    verify_python(raw, load(data["review/inventories/ubuntu-python.json"]), "Ubuntu")
    api_logs = zips["originals/windows-api-44053769378/run-logs.zip"]
    ssh_logs = zips["originals/windows-ssh-44053769444/run-logs.zip"]
    for name, logs, fragment in (
        ("windows-api-python", api_logs, "/4_Lab unit tests.txt"),
        ("windows-ssh-python", ssh_logs, "/4_SSH ownership and integration lab unit tests.txt"),
    ):
        paths = [path for path in logs if path.endswith(fragment)]
        check(len(paths) == 1, "inventory:one exact Python log")
        verify_python(logs[paths[0]], load(data["review/inventories/" + name + ".json"]), name)
    replay_path = next(path for path in api_logs if "/6_Captured API frames" in path)
    verify_rust(api_logs[replay_path],
                load(data["review/inventories/windows-api-rust-replay.json"]), "API replay")
    ssh_artifact = zips["originals/windows-ssh-44053769444/artifacts/14314502976.zip"]
    verify_rust(ssh_artifact["native-ssh-client.stdout"],
                load(data["review/inventories/windows-ssh-native-rust.json"]), "real SSH")
    interop = zips["pending-quality/artifacts/14316751764.zip"]
    supplements = load(data["review/inventories/ubuntu-interop.json"])
    for item, directory, passed in zip(
        supplements, ("20261117T094009Z-5517b7d231", "20261117T094025Z-e439a6b2a3"), (18, 6)
    ):
        result = load(interop[directory + "/result.json"])
        check(result == item["result"] and result["outcome"] == "passed"
              and result["passed_tests"] == passed, "inventory:Ubuntu transport result")
        verify_rust(interop[directory + "/tests.log"], item["inventory"], directory)
    check(decision["independently_recomputed_counts"]["quality_windows"] == "UNVERIFIED"
          and decision["independently_recomputed_counts"]["quality_macos"]
          == "UNVERIFIED_COUNTS_METADATA_SUCCESS_ONLY",
          "inventory:Windows macOS Quality counts UNVERIFIED")


def capsule_files():
    result = {}
    for path in sorted(BASE.rglob("*")):
        check(not path.is_symlink(), "capsule:no symbolic links")
        if path.is_file():
            name = path.relative_to(BASE).as_posix()
            check(safe_name(name), "capsule:safe local path")
            result[name] = path.read_bytes()
        else:
            check(path.is_dir(), "capsule:regular files or directories")
    return result


def bind_commit(commit, files):
    """Bind the complete capsule file set to an explicit full commit SHA."""
    relative = BASE.relative_to(ROOT).as_posix()
    requests = [commit, commit + ":" + relative]
    requests.extend(commit + ":" + relative + "/" + name for name in files)
    _, objects = git_batch(("\n".join(requests) + "\n").encode(), "bind all capsule files")
    check(len(objects) == len(requests) and objects[0][0] == commit
          and objects[0][1] == "commit" and objects[1][1] == "tree",
          "commit:explicit commit and capsule tree")
    for (name, body), (object_id, kind, committed) in zip(files.items(), objects[2:]):
        check(kind == "blob" and body == committed and oid("blob", body) == object_id,
              "commit:every local capsule file exact bytes")
    trees = [("", objects[1][2])]
    committed_names = set()
    visited = 0
    while trees:
        prefix, body = trees.pop()
        visited += 1
        check(visited <= 100, "commit:bounded capsule directories")
        children = []
        for name, (mode, object_id) in parse_tree(body).items():
            path = prefix + name
            if mode == "40000":
                children.append((path + "/", object_id))
            else:
                committed_names.add(path)
        if children:
            _, fetched = git_batch(
                "".join(object_id + "\n" for _, object_id in children).encode(),
                "read committed capsule subtrees")
            check(len(fetched) == len(children), "commit:complete subtree response")
            for (path, expected), (object_id, kind, child) in zip(children, fetched):
                check(object_id == expected and kind == "tree", "commit:subtree identity")
                trees.append((path, child))
    check(committed_names == set(files), "commit:exact complete capsule file set")
    return {"commit": commit, "files": len(files), "complete_file_set_equal": True,
            "scope": "this CI capsule only; no current-feature source or native claim"}


def full_sha(value):
    if not re.fullmatch(r"[0-9a-fA-F]{40}", value):
        raise argparse.ArgumentTypeError("--commit requires a full 40-character SHA")
    return value.lower()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bind-source", action="store_true",
                        help="read exact 777 old Git blobs; reconstruct excluded stream in memory")
    parser.add_argument("--commit", type=full_sha,
                        help="bind every capsule file and exact file set to a full commit SHA")
    args = parser.parse_args()
    try:
        manifest = load((BASE / "manifest.json").read_bytes())
        check(manifest["source"] == SOURCE and manifest["members"] == 349
              and manifest["logical_bytes"] == 22099265 and manifest["bytes"] == 11124546
              and manifest["sha256"] == ARCHIVE_SHA, "capsule:pinned immutable archive")
        exclusions = manifest["exclusions"]
        check(len(exclusions) == 1 and exclusions[0]["source"]
              == "work/mcp-scroll-ci-completion-20261117/" + EXCLUDED
              and exclusions[0]["bytes"] == EXCLUDED_BYTES
              and exclusions[0]["sha256"] == EXCLUDED_SHA,
              "capsule:one explicit excluded historical stream")
        data = untar((BASE / "originals.tar.gz").read_bytes(), manifest, "archive")
        check("collector/" + EXCLUDED not in data, "capsule:excluded body absent")
        collector_entries, collector_bodies = verify_checksum_file(data, "collector", EXCLUDED)
        reviewer_entries, reviewer_bodies = verify_checksum_file(data, "review")
        check((collector_entries, collector_bodies, reviewer_entries, reviewer_bodies)
              == (249, 248, 99, 99), "checksum:honest original coverage")
        decision, assertions = verify_saved_review(data)
        source = source_proof(data, args.bind_source)
        zips = verify_zips(data, assertions)
        verify_outcomes(data, zips, decision)
        verify_inventories(data, zips, assertions, decision)
        files = capsule_files()
        commit = bind_commit(args.commit, files) if args.commit else None
        output = {
            "status": "PASS", "source": SOURCE, "decision": DECISION,
            "checks_passed": sum(CHECKS.values()), "checks_by_area": dict(CHECKS),
            "archive": {key: manifest[key] for key in
                        ("members", "logical_bytes", "bytes", "sha256")},
            "collector_checksum_entries": collector_entries,
            "collector_archived_bodies_verified": collector_bodies,
            "collector_excluded_body": {
                "path": EXCLUDED, "bytes": EXCLUDED_BYTES, "sha256": EXCLUDED_SHA,
                "metadata_verified": True, "reconstructed_from_git": args.bind_source,
            },
            "review_checksum_bodies_verified": reviewer_bodies,
            "saved_assertions": {"collector_passed": 9120, "reviewer_passed": 9731,
                                 "reviewer_controls_passed": 8, "reexecuted": False},
            "source_binding": source, "raw_zips": 5, "raw_zip_file_members": 118,
            "official_artifact_digests_verified": 3,
            "canonical_ubuntu_rows": 3546, "corrected_group_declarations": [3475, 5359],
            "quality_snapshot_utc": decision["quality_observed_at_utc"],
            "overall_quality": "PENDING", "windows_macos_quality_counts": "UNVERIFIED",
            "preserved_boundaries": decision["preserved_boundaries"],
            "capsule_files": [{"path": name, "bytes": len(body), "sha256": sha(body)}
                              for name, body in files.items()],
            "commit_binding": commit, "subprocesses": COMMANDS,
            "new_network_requests": 0, "product_tests_executed": 0,
            "archived_helpers_executed": 0, "filesystem_writes": 0,
            "scope": "prior39d saved CI evidence; current feature/native/full gate excluded",
        }
        print(json.dumps(output, indent=2, sort_keys=True))
        return 0
    except (InvalidEvidence, OSError, ValueError, KeyError, IndexError, TypeError,
            StopIteration, tarfile.TarError, zipfile.BadZipFile) as error:
        print(json.dumps({"status": "FAIL", "error_type": type(error).__name__,
                          "check": str(error) if isinstance(error, InvalidEvidence)
                                   else "invalid or unavailable capsule evidence",
                          "checks_passed_before_failure": sum(CHECKS.values()),
                          "subprocesses": COMMANDS}, indent=2))
        return 1


if __name__ == "__main__":
    sys.exit(main())
