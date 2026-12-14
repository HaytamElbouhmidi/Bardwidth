"""Bardwidth v0.20.0 | Acquire frozen map and diagram controls."""

from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
from hashlib import sha256
from html import unescape
from io import BytesIO
from pathlib import Path
from urllib.parse import urljoin, urlparse
from urllib.request import Request, urlopen
import json
import re
from PIL import Image

ROOT = Path(__file__).resolve().parent


def request(url, limit=24_000_000):
    with urlopen(Request(url, headers={"User-Agent": "Bardwidth/0.20.0 evaluation"}), timeout=25) as response:
        data = response.read(limit + 1)
        if len(data) > limit:
            raise ValueError("The resource exceeds the bounded size")
        return data, response.url, dict(response.headers)


def acquire(source):
    attempts = []
    chosen = []
    for candidate in source.get("image_candidates", []):
        if len(chosen) >= source["count"]:
            break
        record = dict(candidate, fetched_at_utc=datetime.now(timezone.utc).isoformat())
        url = candidate["src"]
        if urlparse(url).path.lower().endswith(".svg") or re.search(r"\b(logo|icon)\b", candidate["alt"], re.I):
            record["status"] = "excluded logo, icon or non-raster image"
            attempts.append(record)
            continue
        try:
            if source["id"].startswith("qgis-") and candidate["document_index"] == 0:
                html = (ROOT / "sources" / (source["id"] + ".html")).read_text()
                match = re.search(r"openViewer\('([^']+)'\)", html)
                if match:
                    url = urljoin(source["resolved_url"], match.group(1))
                    record["resolution_method"] = "Explicit Open Full-Size Screenshot button beside this image"
            linked = candidate.get("linked") or ""
            if source["id"] == "osm-export" and "/wiki/File:" in linked:
                page, resolved, headers = request(linked, 4_000_000)
                record["associated_file_page"] = {"url": linked, "resolved_url": resolved, "sha256": sha256(page).hexdigest(), "headers": headers}
                (ROOT / "sources" / (source["id"] + "-file-page.html")).write_bytes(page)
                match = re.search(r'class="fullMedia"[^>]*>.*?<a[^>]+href="([^"]+)"', page.decode("utf-8"), re.S)
                if match:
                    url = urljoin(resolved, unescape(match.group(1)))
                    record["resolution_method"] = "Original file link from the image's associated File page"
            raw, resolved, headers = request(url)
            record.update(source_url=url, resolved_url=resolved, headers=headers, bytes=len(raw), sha256=sha256(raw).hexdigest())
            with Image.open(BytesIO(raw)) as frame:
                dimensions = frame.size
                format_name = frame.format
                frame.verify()
            record.update(dimensions=list(dimensions), format=format_name)
            if format_name not in ("PNG", "JPEG"):
                record["status"] = "excluded non-PNG/JPEG"
            elif dimensions[0] < 640 or dimensions[1] < 360:
                record["status"] = "excluded below frozen640x360size"
            else:
                sample_id = f"{source['id']}-{len(chosen)}"
                filename = sample_id + (".png" if format_name == "PNG" else ".jpg")
                (ROOT / "frames" / filename).write_bytes(raw)
                record.update(status="selected", id=sample_id, file=filename)
                chosen.append(record)
        except Exception as error:
            record.update(status="failed", error=f"{type(error).__name__}: {error}")
        attempts.append(record)
    return {"source_id": source["id"], "application": source["application"], "source_page": source["url"], "source_page_sha256": source.get("sha256"), "requested": source["count"], "selected": len(chosen), "shortfall": source["count"] - len(chosen), "attempts": attempts}


sources_bytes = (ROOT / "source-record.json").read_bytes()
sources = json.loads(sources_bytes)
with ThreadPoolExecutor(max_workers=6) as pool:
    records = list(pool.map(acquire, sources["records"]))
result = {"version": "0.20.0", "author": "Haytam Elbouhmidi, Mechanical Engineer", "selection_policy_sha256": sources["selection_policy_sha256"], "source_record_sha256": sha256(sources_bytes).hexdigest(), "records": records}
with (ROOT / "download-record.json").open("x") as output:
    json.dump(result, output, indent=2)
    output.write("\n")
for source in records:
    print(source["source_id"], "selected", source["selected"], "shortfall", source["shortfall"])
    for row in source["attempts"]:
        if row["status"] in ("selected", "failed"):
            print(row["status"], row.get("file", row.get("src")), row.get("dimensions", row.get("error")))
