#!/usr/bin/env python3
"""Offline regression checks for the read-only release selection step."""

import base64
import contextlib
import io
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

if __package__:
    from . import resolve
else:
    import resolve


TAG = "v1.10.0"
COMMIT = "a" * 40
MAIN = "b" * 40
OBJECT = "c" * 40
LIST = "releases?per_page=100&page=1"
REF = "git/ref/tags/" + TAG
COMPARE = f"compare/{COMMIT}...{MAIN}?per_page=1"
MANIFEST = "contents/Cargo.toml?ref=" + COMMIT


def release(tag=TAG, ident=10, **fields):
    return dict({"id": ident, "tag_name": tag, "published_at": "2026-12-25T00:00:00Z",
                 "draft": False, "prerelease": False}, **fields)


def obj(oid, kind="commit"):
    return {"type": kind, "sha": oid}


def manifest(name="bardwidth", version="1.10.0"):
    data = f'[package]\nname = "{name}"\nversion = "{version}"\n[dependencies]\n'
    return {"type": "file", "path": "Cargo.toml", "encoding": "base64",
            "content": base64.encodebytes(data.encode()).decode()}


def fixtures():
    return {
        "releases/latest": release(),
        LIST: [release("v2.0.0-rc.1", 12, prerelease=True), release("v1.11.0", 11, draft=True),
               release(), release("v1.9.0", 9)],
        REF: {"ref": "refs/tags/" + TAG, "object": obj(COMMIT)},
        "git/ref/heads/main": {"ref": "refs/heads/main", "object": obj(MAIN)},
        COMPARE: {"status": "ahead", "behind_by": 0, "merge_base_commit": {"sha": COMMIT}},
        MANIFEST: manifest(),
    }


class ReleaseSelection(unittest.TestCase):
    def setUp(self):
        self.api = fixtures()
        self.get = Mock(side_effect=self.api.__getitem__)

    def test_automatic_and_explicit_resolution(self):
        self.assertEqual(resolve.resolve(self.get), (TAG, COMMIT))
        self.assertEqual(resolve.resolve(self.get, TAG, COMMIT), (TAG, COMMIT))

    def test_current_main_and_nested_annotated_tags(self):
        self.api["git/ref/heads/main"]["object"] = obj(COMMIT)
        self.api[REF]["object"] = obj(OBJECT, "tag")
        inner = "d" * 40
        self.api["git/tags/" + OBJECT] = {"sha": OBJECT, "object": obj(inner, "tag")}
        self.api["git/tags/" + inner] = {"sha": inner, "object": obj(COMMIT)}
        del self.api[COMPARE]
        self.assertEqual(resolve.resolve(self.get, TAG, COMMIT), (TAG, COMMIT))

    def test_bad_inputs_stop_before_contacting_github(self):
        for tag in ["1.2.3", "latest", "v01.2.3", "v1.02.3", "v1.2.03", "v1.2.3+meta",
                    "v1.2.3-beta", "v1.٢.3", "v1.2.3\n", TAG + "\nrelease_sha=bad", "v$(bad)"]:
            with self.subTest(tag=tag), self.assertRaises(resolve.Rejected):
                resolve.resolve(self.get, tag)
        for oid in ["main", COMMIT[:7], COMMIT.upper(), COMMIT + "\n", "../" + COMMIT]:
            with self.subTest(oid=oid), self.assertRaises(resolve.Rejected):
                resolve.resolve(self.get, TAG, oid)
        self.get.assert_not_called()

    def test_rejects_stale_request_or_different_desktop_build(self):
        for args in [("v1.9.0",), ("v1.11.0",), (TAG, MAIN), ("", OBJECT)]:
            with self.subTest(args=args), self.assertRaises(resolve.Rejected):
                resolve.resolve(self.get, *args)

    def test_rejects_unpublished_or_noncanonical_latest(self):
        for item in [release(draft=True), release(prerelease=True), release(published_at=None),
                     release("v1.10.0\n"), release("v1.10.0-rc"), release(draft=0), {}]:
            with self.subTest(item=item), self.assertRaises(resolve.Rejected):
                self.api["releases/latest"] = item
                resolve.resolve(self.get)

    def test_rejects_conflicting_missing_or_multiple_latest(self):
        for entries in [[], [release(ident=11)], [release(), release()],
                        [release(), release("v1.11.0", 11)], [release(), release("v01.9.0", 9)]]:
            with self.subTest(entries=entries), self.assertRaises(resolve.Rejected):
                self.api[LIST] = entries
                resolve.resolve(self.get)

    def test_newer_version_on_second_page_blocks_downgrade(self):
        self.api[LIST] = [release()] + [release(f"v0.0.{i}", i + 100) for i in range(99)]
        self.api["releases?per_page=100&page=2"] = [release("v2.0.0", 11)]
        with self.assertRaisesRegex(resolve.Rejected, "newer"):
            resolve.resolve(self.get)

    def test_rejects_noncommit_or_forged_refs(self):
        for target in [obj(COMMIT, "tree"), obj(COMMIT, "blob"), obj("bad"), obj(COMMIT + "\n")]:
            with self.subTest(target=target), self.assertRaises(resolve.Rejected):
                self.api[REF]["object"] = target
                resolve.resolve(self.get)
        self.api[REF] = {"ref": "refs/heads/main", "object": obj(COMMIT)}
        with self.assertRaises(resolve.Rejected):
            resolve.resolve(self.get)

    def test_rejects_changed_or_cyclic_tags(self):
        self.api[REF]["object"] = obj(OBJECT, "tag")
        for tag in [{"sha": COMMIT, "object": obj(COMMIT)},
                    {"sha": OBJECT, "object": obj(OBJECT, "tag")}]:
            with self.subTest(tag=tag), self.assertRaises(resolve.Rejected):
                self.api["git/tags/" + OBJECT] = tag
                resolve.resolve(self.get)

    def test_rejects_unrelated_future_or_diverged_commit(self):
        for delta in [{"status": "behind"}, {"status": "diverged"}, {"behind_by": 1},
                      {"merge_base_commit": {"sha": MAIN}}]:
            with self.subTest(delta=delta), self.assertRaises(resolve.Rejected):
                self.api[COMPARE] = fixtures()[COMPARE] | delta
                resolve.resolve(self.get)

    def test_checks_cargo_at_the_commit(self):
        for data in [manifest(version="1.9.0"), manifest(name="another"), manifest() | {"type": "dir"},
                     manifest() | {"encoding": "none"}, manifest() | {"path": "other/Cargo.toml"}]:
            with self.subTest(data=data), self.assertRaises(resolve.Rejected):
                self.api[MANIFEST] = data
                resolve.resolve(self.get)

    def test_detects_retargeting_and_publication_during_verification(self):
        for key, changed in [(REF, {"ref": "refs/tags/" + TAG, "object": obj(MAIN)}),
                             ("releases/latest", release("v1.11.0", 11))]:
            values = iter([self.api[key], changed])

            def racing_get(path):
                return next(values) if path == key else self.api[path]

            with self.subTest(key=key), self.assertRaises(resolve.Rejected):
                resolve.resolve(racing_get)


class ActionsOutput(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.output = Path(temp.name) / "output"
        self.output.write_bytes(b"previous=ok\n")
        self.env = {"GITHUB_REPOSITORY": resolve.REPOSITORY, "GH_TOKEN": "fixture-credential",
                    "GITHUB_OUTPUT": str(self.output), "RELEASE_TAG": TAG, "RELEASE_SHA": COMMIT}

    def run_check(self, get):
        log = io.StringIO()
        with patch.dict(os.environ, self.env, clear=True), patch.object(resolve, "github", return_value=get), \
                contextlib.redirect_stderr(log), contextlib.redirect_stdout(log):
            result = resolve.main()
        self.assertNotIn("fixture-credential", log.getvalue())
        return result

    def test_exact_append_only_outputs(self):
        self.assertEqual(self.run_check(fixtures().__getitem__), 0)
        self.assertEqual(self.output.read_bytes(),
                         f"previous=ok\nrelease_tag={TAG}\nrelease_sha={COMMIT}\n".encode())

    def test_wrong_repo_and_missing_configuration(self):
        for field, value in [("GITHUB_REPOSITORY", "fork/Bardwidth"), ("GH_TOKEN", ""),
                             ("GITHUB_OUTPUT", "")]:
            with self.subTest(field=field), patch.dict(self.env, {field: value}):
                get = Mock()
                self.assertEqual(self.run_check(get), 1)
                get.assert_not_called()
        self.assertEqual(self.output.read_bytes(), b"previous=ok\n")

    def test_errors_do_not_write_outputs_or_disclose_secrets(self):
        for get in [Mock(side_effect=OSError("fixture-credential")),
                    (fixtures() | {MANIFEST: manifest() | {"content": "???"}}).__getitem__,
                    (fixtures() | {LIST: None}).__getitem__, {}.__getitem__]:
            self.assertEqual(self.run_check(get), 1)
        self.assertEqual(self.output.read_bytes(), b"previous=ok\n")


if __name__ == "__main__":
    unittest.main()
