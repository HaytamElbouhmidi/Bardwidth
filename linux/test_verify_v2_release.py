"""Offline tests for the public release checks that guard the signing environment."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

import verify_v2_release as signing
from resolve import Rejected


class ReleaseChecks(unittest.TestCase):
    def setUp(self):
        self.tag = "v1.0.1"
        self.commit = "a" * 40
        self.asset = dict(name=signing.FILE, id=101, state="uploaded", size=123, digest="sha256:" + "1" * 64)
        self.release = dict(id=100, draft=False, prerelease=False, published_at="2026-12-26T10:00:00Z",
                            tag_name=self.tag, assets=[self.asset])

    def get(self, path):
        if path == "releases/latest":
            return self.release
        if path == "releases?per_page=100&page=1":
            return [self.release]
        self.assertEqual(path, "git/ref/tags/" + self.tag)
        return {"ref": "refs/tags/" + self.tag, "object": {"type": "commit", "sha": self.commit}}

    def read(self):
        return signing.snapshot(self.get, self.tag, self.commit)

    def test_legacy_archive_and_commit_are_both_pinned(self):
        self.release["tag_name"] = self.tag = "v1.0.0"
        self.asset["digest"] = "sha256:" + signing.FIRST_DIGEST
        with self.assertRaises(Rejected):
            self.read()
        self.commit = signing.FIRST_COMMIT
        self.assertEqual(self.read()["digest"], signing.FIRST_DIGEST)
        self.asset["digest"] = "sha256:" + "2" * 64
        with self.assertRaises(Rejected):
            self.read()

    def test_missing_duplicate_incomplete_and_oversized_assets_are_rejected(self):
        for assets in ([], [self.asset, self.asset], [dict(self.asset, state="new")],
                       [dict(self.asset, digest=None)], [dict(self.asset, size=2**30)]):
            self.release["assets"] = assets
            with self.subTest(assets=assets), self.assertRaises(Rejected):
                self.read()

    def test_late_replacement_with_identical_digest_is_rejected(self):
        env = dict(RELEASE_TAG=self.tag, RELEASE_SHA=self.commit, RELEASE_SNAPSHOT=json.dumps(self.read()),
                   GITHUB_REPOSITORY=signing.REPO, GITHUB_REF="refs/heads/main", GH_TOKEN="fixture")
        with patch.dict(signing.os.environ, env), patch.object(signing.resolve, "github", return_value=self.get), \
                patch.object(signing.sys, "argv", ["verify_v2_release.py", "--recheck"]):
            signing.main()
            self.asset["id"] += 1
            with self.assertRaises(Rejected):
                signing.main()

    def test_moved_tag_and_newer_release_are_rejected(self):
        with self.assertRaises(Rejected):
            signing.snapshot(self.get, self.tag, "b" * 40)
        self.release["tag_name"] = "v1.0.2"
        with self.assertRaises(Rejected):
            self.read()

    def test_digest_and_main_build_provenance_precede_archive_extraction(self):
        record = self.read()
        with tempfile.TemporaryDirectory() as tmp, patch.object(signing.time, "sleep"), \
                patch.object(signing.subprocess, "run") as run, patch.object(signing.runpy, "run_path") as load:
            path = Path(tmp) / signing.FILE
            path.write_bytes(b"fixture")
            record["size"] = path.stat().st_size
            with patch.object(signing, "FILE", str(path)):
                with self.assertRaises(Rejected):
                    signing.verify_archive(record)
                run.assert_not_called()
                record["digest"] = hashlib.sha256(path.read_bytes()).hexdigest()
                run.return_value.returncode = 1
                with self.assertRaisesRegex(Rejected, "provenance"):
                    signing.verify_archive(record)
                load.assert_not_called()
                args = run.call_args.args[0]
                self.assertEqual(args[args.index("--source-digest") + 1], self.commit)
                self.assertEqual(args[args.index("--source-ref") + 1], "refs/heads/main")
                self.assertEqual(args[args.index("--signer-workflow") + 1],
                                 f"{signing.REPO}/.github/workflows/windows.yml")
                self.assertIn("--deny-self-hosted-runners", args)
                run.return_value.returncode = 0
                extract = Mock()
                load.return_value = {"extract_release": extract}
                signing.verify_archive(record)
                self.assertEqual(extract.call_args.args[2], self.tag[1:])


if __name__ == "__main__":
    unittest.main()
