"""Exercise screenshot publication using synthetic workflow metadata and ZIPs."""

import importlib.util
import io
import os
from pathlib import Path
import stat
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile

SPEC = importlib.util.spec_from_file_location(
    "prepare_screenshot_pages",
    Path(__file__).resolve().parents[1] / "scripts/prepare-screenshot-pages.py",
)
SCRIPT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SCRIPT)


class ScreenshotPagesTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.site = Path(self.temp.name)
        self.run = {
            "path": ".github/workflows/web-screenshots.yml",
            "event": "pull_request", "conclusion": "success",
            "head_sha": "current", "pull_requests": [{"number": 43}],
        }
        self.pr = {
            "number": 43, "state": "open", "head": {"sha": "current"},
            "base": {"repo": {"full_name": "owner/repo"}},
        }
        self.files = {"index.html": b"<html>Report</html>", "data/abc123.png": b"synthetic PNG"}
        self.expired = False
        self.env = patch.dict(os.environ, {"GITHUB_REPOSITORY": "owner/repo"})
        self.env.start()
        self.addCleanup(self.env.stop)

    def api(self, path, *, binary=False):
        if path == "actions/runs/100":
            return self.run
        if path == "pulls/43":
            return self.pr
        if path == "commits/current/pulls":
            return [{"number": 43}]
        if path == "actions/runs/100/artifacts?name=nasne-web-screenshots":
            return {"artifacts": [{"id": 7, "expired": self.expired, "size_in_bytes": 1024}]}
        if path == "actions/artifacts/7/zip":
            self.assertTrue(binary)
            data = io.BytesIO()
            with zipfile.ZipFile(data, "w") as archive:
                for name, content in self.files.items():
                    archive.writestr(name, content)
            return data.getvalue()
        self.fail(f"Unexpected API request: {path}")

    def prepare(self):
        with patch.object(SCRIPT, "api", side_effect=self.api):
            return SCRIPT.prepare("100", self.site)

    def test_publisher_can_restore_reports_with_either_git_object_format(self):
        workflow = (Path(__file__).resolve().parents[1]
                    / ".github/workflows/publish-web-screenshots.yml").read_text()
        initialize = next(line.strip() for line in workflow.splitlines()
                          if line.strip().startswith("git init "))
        for object_format in ["sha1", "sha256"]:
            with self.subTest(object_format=object_format):
                checkout = self.site / object_format
                checkout.mkdir()
                env = os.environ | {"GIT_DEFAULT_HASH": "sha256" if object_format == "sha1" else "sha1"}

                def run(*args):
                    return subprocess.run(args, cwd=checkout, env=env, check=True,
                                          capture_output=True, text=True).stdout.strip()

                run("git", "init", f"--object-format={object_format}", ".")
                run("git", "-c", "commit.gpgsign=false", "-c", "user.name=Test",
                    "-c", "user.email=test@example.com", "commit", "--allow-empty", "-m", "Report")
                run("bash", "-c", initialize)
                self.assertEqual(run("git", "-C", "site", "rev-parse", "--show-object-format"), object_format)
                run("git", "-C", "site", "fetch", "--depth=1", "..", "HEAD")
                run("git", "-C", "site", "checkout", "-b", "gh-pages", "FETCH_HEAD")
                self.assertEqual(run("git", "-C", "site", "rev-parse", "HEAD"),
                                 run("git", "rev-parse", "HEAD"))

    def test_replaces_only_this_pr_and_preserves_other_reports(self):
        old = self.site / "pr/43/data/old.png"
        old.parent.mkdir(parents=True)
        old.write_bytes(b"old")
        other = self.site / "pr/42/index.html"
        other.parent.mkdir(parents=True)
        other.write_text("Other report")
        self.assertEqual(self.prepare(), 43)
        self.assertEqual((self.site / "pr/43/data/abc123.png").read_bytes(), b"synthetic PNG")
        self.assertFalse(old.exists())
        self.assertEqual(other.read_text(), "Other report")
        self.assertEqual((self.site / "pr/43/run-id.txt").read_text(), "100\n")
        self.assertTrue((self.site / ".nojekyll").exists())

    def test_resolves_a_fork_run_without_pr_metadata(self):
        self.run["pull_requests"] = []
        self.assertEqual(self.prepare(), 43)

    def test_skips_closed_or_outdated_prs(self):
        for state, sha in [("closed", "current"), ("open", "older")]:
            with self.subTest(state=state, sha=sha):
                self.pr.update(state=state, head={"sha": sha})
                self.assertIsNone(self.prepare())
                self.assertFalse((self.site / "pr").exists())

    def test_does_not_replace_a_newer_report(self):
        previous = self.site / "pr/43/run-id.txt"
        previous.parent.mkdir(parents=True)
        previous.write_text("101\n")
        self.assertIsNone(self.prepare())
        self.assertEqual(previous.read_text(), "101\n")

    def test_rejects_unrelated_failed_and_manual_capture_runs(self):
        for key, value in [("path", ".github/workflows/other.yml"),
                           ("conclusion", "failure"), ("event", "workflow_dispatch")]:
            with self.subTest(key=key), patch.dict(self.run, {key: value}):
                with self.assertRaises(ValueError):
                    self.prepare()

    def test_rejects_unexpected_archive_paths_before_changing_reports(self):
        previous = self.site / "pr/43/index.html"
        previous.parent.mkdir(parents=True)
        previous.write_text("Previous report")
        for name in ["../outside", "/tmp/outside", "data/../../outside", ".git/config", "script.py"]:
            with self.subTest(name=name), patch.dict(self.files, {name: b"unsafe"}):
                with self.assertRaises(ValueError):
                    self.prepare()
                self.assertEqual(previous.read_text(), "Previous report")

    def test_rejects_missing_index_and_expired_artifacts(self):
        with patch.dict(self.files, {}, clear=True), self.assertRaises(ValueError):
            self.prepare()
        self.expired = True
        with self.assertRaises(ValueError):
            self.prepare()

    def test_rejects_archive_symlinks(self):
        info = zipfile.ZipInfo("index.html")
        info.create_system = 3
        info.external_attr = (stat.S_IFLNK | 0o777) << 16
        with patch.dict(self.files, {info: b"/etc/passwd"}, clear=True):
            with self.assertRaises(ValueError):
                self.prepare()


if __name__ == "__main__":
    unittest.main()
