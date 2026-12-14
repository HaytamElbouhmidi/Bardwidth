"""Bardwidth v0.20.0 | Frozen map and diagram controls by Haytam Elbouhmidi."""

from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
from hashlib import sha256
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urljoin
from urllib.request import Request, urlopen
import json

ROOT = Path(__file__).resolve().parent


class Images(HTMLParser):
    def __init__(self, base):
        super().__init__()
        self.base = base
        self.anchors = []
        self.images = []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "a":
            self.anchors.append(attrs.get("href"))
        if tag == "img":
            src = attrs.get("src") or attrs.get("data-src")
            if src:
                self.images.append({
                    "document_index": len(self.images),
                    "src": urljoin(self.base, src),
                    "linked": urljoin(self.base, self.anchors[-1]) if self.anchors and self.anchors[-1] else None,
                    "alt": attrs.get("alt", ""),
                    "attributes": attrs,
                })

    def handle_endtag(self, tag):
        if tag == "a" and self.anchors:
            self.anchors.pop()


def fetch(source):
    record = dict(source, fetched_at_utc=datetime.now(timezone.utc).isoformat())
    try:
        request = Request(source["url"], headers={"User-Agent": "Bardwidth/0.20.0 evaluation"})
        with urlopen(request, timeout=25) as response:
            raw = response.read(8_000_001)
            if len(raw) > 8_000_000:
                raise ValueError("Source page exceeds the bounded size")
            record.update(resolved_url=response.url, headers=dict(response.headers), bytes=len(raw), sha256=sha256(raw).hexdigest())
        (ROOT / "sources" / (source["id"] + ".html")).write_bytes(raw)
        parser = Images(record["resolved_url"])
        parser.feed(raw.decode("utf-8", errors="replace"))
        record["image_candidates"] = parser.images
        record["status"] = "ok"
    except Exception as error:
        record.update(status="failed", error=f"{type(error).__name__}: {error}")
    return record


policy_bytes = (ROOT / "selection-policy.json").read_bytes()
policy = json.loads(policy_bytes)
with ThreadPoolExecutor(max_workers=6) as pool:
    records = list(pool.map(fetch, policy["sources"]))
result = {"version": "0.20.0", "author": "Haytam Elbouhmidi, Mechanical Engineer", "selection_policy_sha256": sha256(policy_bytes).hexdigest(), "records": records}
target = ROOT / "source-record.json"
with target.open("x") as output:
    json.dump(result, output, indent=2)
    output.write("\n")
for record in records:
    print(record["id"], record["status"], len(record.get("image_candidates", [])))
