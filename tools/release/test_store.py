"""Exercise Partner Center updates with no credentials and no network access."""

from copy import deepcopy
import hashlib
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch
import zipfile

import store
from resolve import Rejected
from store_package import IDENTITY, PUBLISHER

NAME = "Bardwidth-Store-x64-2.0.2.0.msix"
SAS = "https://example.blob.core.windows.net/temp/upload?sig=fixture"


class Fake:
    def __init__(self):
        self.app = {"id": store.PRODUCT, "publisherName": PUBLISHER, "packageIdentityName": IDENTITY,
                    "lastPublishedApplicationSubmission": {"id": "10"}, "pendingApplicationSubmission": None}
        self.live = {"id": "10", "status": "Published", "pricing": {"priceId": "Free"},
                     "targetPublishMode": "Immediate", "notesForCertification": "Local playback steps.",
                     "listings": {"en-us": {"title": "Bardwidth"}}, "visibility": "Public",
                     "applicationPackages": [{"fileName": "old.msix", "architecture": "x64",
                                              "fileStatus": "Uploaded", "version": "2.0.1.0"}]}
        self.calls = []
        self.status = "PreProcessing"
        self.edited = lambda data: None
        self.upload = Mock()

    def api(self, method, path="", data=None):
        self.calls.append((method, path))
        match method, path:
            case "GET", "":
                return deepcopy(self.app)
            case "GET", "/submissions/10":
                return deepcopy(self.live)
            case "POST", "/submissions":
                self.app["pendingApplicationSubmission"] = {"id": "11"}
                return dict(deepcopy(self.live), id="11", status="PendingCommit", fileUploadUrl="obsolete")
            case "PUT", "/submissions/11":
                self.draft = dict(deepcopy(data), fileUploadUrl=SAS)
                return deepcopy(self.draft)
            case "GET", "/submissions/11":
                self.edited(self.draft)
                return deepcopy(self.draft)
            case "POST", "/submissions/11/commit":
                return {"status": "CommitStarted"}
            case "GET", "/submissions/11/status":
                return {"status": self.status}
            case _:
                raise AssertionError((method, path))


class Updates(unittest.TestCase):
    def setUp(self):
        self.service = Fake()
        self.check = Mock()

    def run_update(self):
        store.submit(self.service, NAME, "2.0.2.0", Path("package.zip"), self.check, wait=lambda _: None)

    def test_success(self):
        self.run_update()
        self.service.upload.assert_called_once_with(SAS, Path("package.zip"))
        self.assertEqual(self.check.call_count, 2)
        self.assertEqual(self.service.calls[-1][1], "/submissions/11/status")
        self.assertEqual(self.service.draft["pricing"], self.service.live["pricing"])
        self.assertEqual(self.service.draft["listings"], self.service.live["listings"])
        self.assertIn(store.SUPPORT, self.service.draft["notesForCertification"])
        self.assertIn("Local playback steps.", self.service.draft["notesForCertification"])
        self.assertEqual([p["fileStatus"] for p in self.service.draft["applicationPackages"]],
                         ["PendingDelete", "PendingUpload"])

    def test_next_version_in_store_copy_only(self):
        listing = {"baseListing": {"title": "Bardwidth", "releaseNotes": "Bardwidth 2.0.2.0 is free.",
                                   "features": ["Play music"], "images": [{"fileName": "2.0.2.0.png"}]},
                   "platformOverrides": {"Desktop": {"releaseNotes": "Install 2.0.2.0."}}}
        self.service.live["listings"] = {"en-us": deepcopy(listing)}
        self.service.live["applicationPackages"][0]["version"] = "2.0.2.0"
        self.service.live["notesForCertification"] = (
            "Bardwidth 2.0.2.0. Check that the installed version reads 2.0.2.0. Keep 2.0.2.01 and 12.0.2.0. "
            "The buttons open GitHub, Ko-fi and Patreon in the default browser.")
        store.submit(self.service, NAME.replace("2.0.2.0", "2.0.10.0"), "2.0.10.0", Path("new.zip"), self.check)
        listing["baseListing"]["releaseNotes"] = "Bardwidth 2.0.10.0 is free."
        listing["platformOverrides"]["Desktop"]["releaseNotes"] = "Install 2.0.10.0."
        self.assertEqual(self.service.draft["listings"], {"en-us": listing})
        self.assertEqual(self.service.draft["notesForCertification"],
                         "Bardwidth 2.0.10.0. Check that the installed version reads 2.0.10.0. "
                         "Keep 2.0.2.01 and 12.0.2.0. The buttons open GitHub, Ko-fi and Patreon in the default browser.")

    def test_wrong_product_or_unpublished_or_pending(self):
        for edit in ({"id": "other"}, {"packageIdentityName": "other"}, {"publisherName": "other"},
                     {"lastPublishedApplicationSubmission": None}, {"pendingApplicationSubmission": {"id": "12"}}):
            self.service = Fake()
            self.service.app.update(edit)
            with self.assertRaises(Rejected):
                self.run_update()
            self.assertEqual(self.service.calls, [("GET", "")])

    def test_replay_and_downgrade(self):
        for version in ["2.0.2.0", "2.0.2.1", "2.0.10.0", "3.0.0.0"]:
            self.service.live["applicationPackages"][0]["version"] = version
            self.run_update()
        self.assertTrue(all(op == "GET" for op, path in self.service.calls))

    def test_do_not_change_pricing_or_timing_or_other_packages(self):
        for edit in ({"pricing": {"priceId": "Tier1"}}, {"targetPublishMode": "Manual"},
                     {"applicationPackages": self.service.live["applicationPackages"] * 2}):
            self.service = Fake()
            self.service.live.update(edit)
            with self.assertRaises(Rejected):
                self.run_update()
            self.assertTrue(all(op == "GET" for op, path in self.service.calls))

    def test_release_changed_during_upload(self):
        self.check.side_effect = [None, Rejected("tag moved")]
        with self.assertRaises(Rejected):
            self.run_update()
        self.assertNotIn(("POST", "/submissions/11/commit"), self.service.calls)

    def test_same_id_edits_block_commit(self):
        for change in (lambda d: d.update(listings={}), lambda d: d.update(visibility="Private"),
                       lambda d: d.update(notesForCertification="Modified concurrently"),
                       lambda d: d["listings"]["en-us"].update(title="Other title"),
                       lambda d: d["applicationPackages"].append(d["applicationPackages"][1]),
                       lambda d: d.update(statusDetails={"errors": [{"code": 1}]})):
            self.service = Fake()
            self.service.edited = change
            with self.assertRaises(Rejected):
                self.run_update()
            self.assertNotIn(("POST", "/submissions/11/commit"), self.service.calls)

    def test_upload_rejects_unsafe_locations(self):
        for target in ("http://example.blob.core.windows.net/x?sig=a", "https://example.com/?sig=a",
                       "https://x.blob.core.windows.net.example.org/x?sig=a", SAS.split("?")[0]):
            with self.assertRaises(Rejected):
                store.Store.upload(target, Path("never-opened.zip"))

    def test_failed_or_stalled_commit_is_never_retried(self):
        for status in ("CommitFailed", "CertificationFailed", "CommitStarted"):
            self.service = Fake()
            self.service.status = status
            with self.assertRaises(Rejected):
                self.run_update()
            self.assertEqual(self.service.calls.count(("POST", "/submissions/11/commit")), 1)

    @patch.dict("os.environ", {"GITHUB_REF": "refs/heads/main", "GITHUB_REPOSITORY": store.resolve.REPOSITORY,
                               "RELEASE_TAG": "v2.0.2", "RELEASE_SHA": "a" * 40, "GH_TOKEN": "test"}, clear=True)
    def test_unlinked_store_verifies_release_and_requires_manual_submission(self):
        def package(source, tag, archive):
            with zipfile.ZipFile(archive, "x") as bundle:
                bundle.writestr(NAME, b"verified fixture")
            return NAME, "2.0.2.0"

        with (tempfile.TemporaryDirectory() as temp, patch.object(store, "assertion"),
              patch.object(store.resolve, "github"), patch.object(store.resolve, "resolve") as resolve,
              patch.object(store.store_package, "prepare", side_effect=package) as prepare,
              patch.object(store, "authenticate") as authenticate):
            summary = Path(temp) / "summary"
            store.os.environ["GITHUB_STEP_SUMMARY"] = str(summary)
            store.main("submit")
            prepare.assert_called_once()
            resolve.assert_called_once()
            authenticate.assert_not_called()
            self.assertIn("No API submission was made", summary.read_text(encoding="utf-8"))
            digest = hashlib.sha256(b"verified fixture").hexdigest()
            self.assertIn(f"Commit {'a' * 40}. MSIX SHA256 {digest}.", summary.read_text(encoding="utf-8"))
            store.os.environ["STORE_CLIENT_ID"] = "incomplete"
            authenticate.side_effect = Rejected("Missing tenant")
            with self.assertRaises(Rejected):
                store.main("submit")

    @patch.dict("os.environ", {"GITHUB_REF": "refs/heads/main", "GITHUB_REPOSITORY": store.resolve.REPOSITORY,
                               "RELEASE_SHA": "a" * 40, "GH_TOKEN": "test"}, clear=True)
    def test_new_submissions_require_an_aligned_package(self):
        with (patch.object(store, "assertion"), patch.object(store.resolve, "github"),
              patch.object(store.store_package, "prepare", return_value=(NAME, "3.0.2.0")) as prepare,
              patch.object(store, "authenticate") as authenticate):
            for tag in ("v1.0.1", "v1.0.2", "v2.0.0", "v2.0.1"):
                store.os.environ["RELEASE_TAG"] = tag
                with self.subTest(tag=tag), self.assertRaises(Rejected):
                    store.main("submit")
            prepare.assert_not_called()
            store.os.environ["RELEASE_TAG"] = "v2.0.2"
            with self.assertRaisesRegex(Rejected, "must match"):
                store.main("submit")
            authenticate.assert_not_called()

    @patch.dict("os.environ", {"GITHUB_REF": "refs/tags/v2.0.2"}, clear=True)
    def test_denies_non_main_requests(self):
        with self.assertRaises(Rejected):
            store.main("submit")


if __name__ == "__main__":
    unittest.main()
