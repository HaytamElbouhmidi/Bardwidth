"""Submit one verified Bardwidth update. The check command only reads account state."""

import base64
from copy import deepcopy
import hashlib
import json
import os
from pathlib import Path
import re
import sys
import tempfile
import time
import zipfile
from urllib.error import HTTPError
from urllib.parse import urlencode, urlsplit, parse_qs
from urllib.request import Request, build_opener

import resolve
import store_package
from resolve import Rejected, require

PRODUCT = "9N2RZRHL8C8H"
SERVICE = "https://manage.devcenter.microsoft.com"
BASE = f"{SERVICE}/v1.0/my/applications/{PRODUCT}"
AUDIENCE = "api://AzureADTokenExchange"
SUPPORT = ("Settings > Credits opens GitHub, Ko-fi and Patreon in the default browser. "
           "Support is optional. Bardwidth collects no financial data and unlocks no paid features.")
UUID = re.compile(r"[0-9a-fA-F]{8}-(?:[0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12}")
HTTP = build_opener(resolve.NoRedirect())


def request(step, method, url, headers, data=None):
    """Never forward a bearer token or include a response body or SAS URL in CI errors."""
    try:
        with HTTP.open(Request(url, data=data, headers=headers, method=method), timeout=180) as response:
            if step == "Upload":
                require(response.status == 201, "Microsoft did not confirm the package upload.")
                return
            result = json.loads(response.read(16 * 1024 * 1024))
            require(isinstance(result, dict), "Unexpected Microsoft response.")
            return result
    except HTTPError as error:
        raise Rejected(f"{step} returned HTTP {error.code}. Check Partner Center before retrying.") from None


def assertion():
    url = os.environ["ACTIONS_ID_TOKEN_REQUEST_URL"]
    parsed = urlsplit(url)
    require(parsed.scheme == "https" and (parsed.hostname or "").endswith(".actions.githubusercontent.com"),
            "Unexpected Actions token service.")
    url += ("&" if parsed.query else "?") + urlencode({"audience": AUDIENCE})
    value = request("GitHub identity", "GET", url, {
        "Authorization": "Bearer " + os.environ["ACTIONS_ID_TOKEN_REQUEST_TOKEN"]
    })["value"]
    # Report only the public federation subject. Entra validates the signed assertion.
    part = value.split(".")[1]
    claims = json.loads(base64.urlsafe_b64decode(part + "=" * (-len(part) % 4)))
    require(claims["iss"] == "https://token.actions.githubusercontent.com"
            and claims["aud"] == AUDIENCE and claims["repository"] == resolve.REPOSITORY
            and claims["ref"] == "refs/heads/main" and claims["environment"] == "windows-store-publish"
            and claims["sub"].endswith(":environment:windows-store-publish"),
            "Expected the main-only Store publishing environment.")
    print("GitHub federation subject", claims["sub"])
    return value


def authenticate(oidc):
    tenant = os.getenv("STORE_TENANT_ID", "")
    client = os.getenv("STORE_CLIENT_ID", "")
    require(UUID.fullmatch(tenant) and UUID.fullmatch(client),
            "Link the Partner Center Manager app and configure STORE_TENANT_ID and STORE_CLIENT_ID "
            "in windows-store-publish. The MSIX remains available as a workflow artifact.")
    body = urlencode({
        "grant_type": "client_credentials", "client_id": client,
        "client_assertion_type": "urn:ietf:params:oauth:client-assertion-type:jwt-bearer",
        "client_assertion": oidc, "scope": SERVICE + "/.default",
    }).encode()
    result = request("Entra token exchange", "POST",
                     f"https://login.microsoftonline.com/{tenant}/oauth2/v2.0/token",
                     {"Content-Type": "application/x-www-form-urlencoded"}, body)
    return result["access_token"]


class Store:
    def __init__(self, token):
        self.headers = {"Authorization": "Bearer " + token, "Content-Type": "application/json"}

    def api(self, method, path="", data=None):
        require(method in ("GET", "POST", "PUT"), "Unsupported method.")
        return request("Partner Center " + method, method, BASE + path, self.headers,
                       None if data is None else json.dumps(data).encode())

    @staticmethod
    def upload(url, archive):
        target = urlsplit(url)
        require(target.scheme == "https" and re.fullmatch(r"[a-z0-9]+\.blob\.core\.windows\.net", target.netloc)
                and parse_qs(target.query).get("sig") and target.path.startswith("/") and not target.fragment,
                "Expected a Microsoft Storage submission URL.")
        request("Upload", "PUT", url, {
            "x-ms-blob-type": "BlockBlob", "x-ms-version": "2021-12-02",
            "Content-Type": "application/zip",
        }, archive.read_bytes())


def submission_id(value):
    require(isinstance(value, str) and re.fullmatch(r"[0-9]{1,30}", value), "Unexpected submission ID.")
    return value


def identity(app):
    require(app["id"] == PRODUCT and app["packageIdentityName"] == store_package.IDENTITY
            and app["publisherName"].upper() == store_package.PUBLISHER.upper(),
            "Partner Center did not return the expected Bardwidth product and publisher.")


def x64(submission):
    packages = submission["applicationPackages"]
    require(len(packages) == 1 and packages[0]["architecture"].lower() in ("x64", "amd64")
            and packages[0]["fileStatus"] == "Uploaded",
            "Review the Store package set. Expected one existing x64 package.")
    return packages[0]


def numeric(value):
    require(isinstance(value, str) and re.fullmatch(r"\d{1,5}(?:\.\d{1,5}){3}", value),
            "Unexpected Microsoft package version.")
    return tuple(map(int, value.split(".")))


def settings(data):
    require(data["pricing"]["priceId"] == "Free" and data["listings"]
            and data["targetPublishMode"] == "Immediate",
            "Expected free publication, an existing listing and automatic release.")
    return {key: data.get(key) for key in (
        "pricing", "listings", "visibility", "targetPublishMode", "applicationCategory",
        "allowTargetFutureDeviceFamilies", "hasExternalInAppProducts", "packageRollout", "notesForCertification",
    )}


def refresh_version_text(draft, previous, version):
    """Update the version in our existing Store copy, preserving other numbers and links."""
    def refresh(text):
        return re.sub(rf"(?<![\w.]){re.escape(previous)}(?!\w|\.\d)", version, text)

    for listing in draft["listings"].values():
        for fields in [listing.get("baseListing") or {}, *(listing.get("platformOverrides") or {}).values()]:
            if fields.get("releaseNotes"):
                fields["releaseNotes"] = refresh(fields["releaseNotes"])
    notes = refresh(draft.get("notesForCertification") or "")
    if SUPPORT not in notes and "buttons open GitHub, Ko-fi and Patreon" not in notes:
        notes = (notes + "\n\n" + SUPPORT).strip()
    draft["notesForCertification"] = notes


def check_draft(data, sid, expected, old_name, filename):
    require(data["id"] == sid and data["status"] == "PendingCommit"
            and not (data.get("statusDetails") or {}).get("errors")
            and settings(data) == expected,
            "Microsoft returned a changed or invalid draft. Stopped before commit.")
    packages = [(p["fileName"], p["fileStatus"]) for p in data["applicationPackages"]]
    require(sorted(packages) in ([(filename, "PendingUpload")],
                                 sorted([(filename, "PendingUpload"), (old_name, "PendingDelete")])),
            "Microsoft did not confirm the requested package replacement.")


def submit(store, filename, version, archive, recheck, wait=time.sleep):
    app = store.api("GET")
    identity(app)
    require(app.get("lastPublishedApplicationSubmission"), "The first Store release must be live.")
    require(not app.get("pendingApplicationSubmission"),
            "An existing draft or certification is pending. It was left untouched.")
    live_id = submission_id(app["lastPublishedApplicationSubmission"]["id"])
    live = store.api("GET", "/submissions/" + live_id)
    require(live["id"] == live_id and live["status"] == "Published", "Expected a published Store submission.")
    previous = x64(live)
    if numeric(previous["version"]) >= numeric(version):
        print("An equal or newer package is already live. No changes made.")
        return
    published = settings(live)
    recheck()
    draft = store.api("POST", "/submissions")
    sid = submission_id(draft["id"])
    require(sid != live_id and draft["status"] == "PendingCommit", "Microsoft did not return a new draft.")
    print("Created Bardwidth submission", sid)
    old = x64(draft)
    require(old["version"] == previous["version"] and old["fileName"] == previous["fileName"]
            and settings(draft) == published,
            "Draft differs from the published version. Review the submission in Partner Center.")
    old["fileStatus"] = "PendingDelete"
    draft["applicationPackages"].append({
        "fileName": filename, "fileStatus": "PendingUpload",
        "minimumDirectXVersion": old.get("minimumDirectXVersion") or "None",
        "minimumSystemRam": old.get("minimumSystemRam") or "None",
    })
    refresh_version_text(draft, previous["version"], version)
    expected = deepcopy(settings(draft))
    path = "/submissions/" + sid
    updated = store.api("PUT", path, draft)
    check_draft(updated, sid, expected, previous["fileName"], filename)
    store.upload(updated["fileUploadUrl"], archive)
    recheck()
    current = store.api("GET")
    identity(current)
    require((current.get("pendingApplicationSubmission") or {}).get("id") == sid
            and current.get("lastPublishedApplicationSubmission") == app["lastPublishedApplicationSubmission"],
            "Store submission changed during upload. Stopped before commit.")
    check_draft(store.api("GET", path), sid, expected, previous["fileName"], filename)
    result = store.api("POST", path + "/commit")
    for _ in range(40):
        status = result["status"]
        if status in ("PreProcessing", "Certification", "Release", "PendingPublication", "Publishing", "Published"):
            print(f"Microsoft accepted Bardwidth {version} for submission {sid}. Status {status}.")
            return
        require(status in ("CommitStarted", "PendingCommit"),
                "Microsoft did not accept the submission. Check the certification report.")
        wait(15)
        result = store.api("GET", path + "/status")
    raise Rejected("Commit is still processing. Check Partner Center. No automatic resubmission.")


def main(command):
    require(os.getenv("GITHUB_REPOSITORY") == resolve.REPOSITORY and os.getenv("GITHUB_REF") == "refs/heads/main",
            "Run Store publishing from Bardwidth main.")
    require(command in ("check", "submit"), "Expected check or submit.")
    oidc = assertion()
    manual = not os.getenv("STORE_TENANT_ID") and not os.getenv("STORE_CLIENT_ID")
    if command == "check":
        if manual:
            print("GitHub identity verified. Microsoft federation is not configured yet.")
            return
        store = Store(authenticate(oidc))
        app = store.api("GET")
        identity(app)
        print("Microsoft API access confirmed. Live release", bool(app.get("lastPublishedApplicationSubmission")),
              "Pending submission", bool(app.get("pendingApplicationSubmission")))
        return
    tag, sha = os.environ["RELEASE_TAG"], os.environ["RELEASE_SHA"]
    require(resolve.version(tag) >= store_package.FIRST_ALIGNED_VERSION,
            "New Store submissions require Bardwidth 2.0.2 or later.")
    resolve.sha(sha)
    get = resolve.github(os.environ["GH_TOKEN"])
    with tempfile.TemporaryDirectory() as work:
        archive = Path(work) / "submission.zip"
        filename, version = store_package.prepare(Path("store-input"), tag, archive)
        require(version == tag[1:] + ".0", "Store package version must match the application release.")
        if manual:
            resolve.resolve(get, tag, sha)
            with zipfile.ZipFile(archive) as bundle, bundle.open(filename) as msix:
                digest = hashlib.file_digest(msix, "sha256").hexdigest()
            message = (f"Verified {filename} for {tag}. Microsoft federation is not configured. "
                       f"No API submission was made. Commit {sha}. MSIX SHA256 {digest}. "
                       "Use the Bardwidth-Microsoft-Store-input "
                       "artifact in Partner Center if this version has not already been submitted.")
            print("::warning::" + message)
            with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a", encoding="utf-8") as summary:
                print("### Manual Microsoft Store submission\n\n" + message, file=summary)
            return
        store = Store(authenticate(oidc))
        submit(store, filename, version, archive, lambda: resolve.resolve(get, tag, sha))


if __name__ == "__main__":
    try:
        main(sys.argv[1])
    except Rejected as error:
        sys.exit(str(error))
    except Exception:
        sys.exit("Could not confirm Store submission. Inspect Partner Center before retrying. "
                 "Details suppressed to keep credentials and upload URLs private.")
