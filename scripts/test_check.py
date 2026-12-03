"""Tests for the local source-policy checks."""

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
