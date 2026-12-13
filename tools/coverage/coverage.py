#!/usr/bin/env python3
"""Bardwidth 0.14.0 | Import permitted chart exports and audit shipped metadata."""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import pathlib
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import urllib.robotparser

VERSION = "0.14.0"
ROOT = pathlib.Path(__file__).resolve().parents[2]
USER_AGENT = "BardwidthCoverage/0.14.0 (+https://github.com/HaytamElbouhmidi/Bardwidth)"
MAX_BYTES = 4 * 1024 * 1024
TAG_URL = "https://store.steampowered.com/tagdata/populartags/english"
_ROBOTS = None
# Keep known runtimes and desktop utilities out of imported game metadata.
NON_GAME_APPIDS = {
    appid: f"https://store.steampowered.com/app/{appid}/"
    for appid in [480, 769, 228980, 250820, 431960, 1070560, 1325860, 1366800, 1391110, 1628350, 1826330, 1905180, 4484970]
}


def now():
    return dt.datetime.now(dt.timezone.utc).isoformat().replace("+00:00", "Z")


def read_json(path):
    raw = pathlib.Path(path).read_bytes()
    if len(raw) > 32 * MAX_BYTES:
        raise ValueError("The import exceeds the 128 MiB bound")
    return json.loads(raw)


def write_json(path, value):
    path = pathlib.Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n")


def positive_int(value):
    return type(value) is int and 0 < value <= 0xFFFFFFFF


def timestamp(value):
    try:
        parsed = dt.datetime.fromisoformat(value.replace("Z", "+00:00"))
        return parsed if parsed.utcoffset() is not None else None
    except (AttributeError, ValueError, TypeError):
        return None


def normalize(title):
    if len(title.encode("utf-8")) > 512:
        return None
    output = ""
    space = False
    letters = 0
    for character in title:
        if character.isspace():
            space = bool(output) and not output.endswith("-")
            continue
        if character in "™®©":
            continue
        if character in "‘’＇":
            character = "'"
        elif character in "‐‑‒–—―−－":
            character = "-"
        elif ord(character) < 32 or 0x7F <= ord(character) <= 0x9F:
            return None
        if space and character != "-":
            output += " "
        space = False
        letters += character.isalnum()
        output += character.lower()
    generic = {"game", "games", "live", "stream", "online", "home", "test", "demo", "launcher", "main menu", "settings"}
    return output if letters >= 3 and output not in generic else None


def validate_charts(document):
    if document.get("schema_version") != 1 or not isinstance(document.get("charts"), list):
        raise ValueError("Expected a schema_version 1 document with a charts array")
    tags = set()
    for chart in document["charts"]:
        tag = chart.get("tag_id")
        if not positive_int(tag) or tag in tags:
            raise ValueError("Each chart needs one unique positive tag_id")
        tags.add(tag)
        source = urllib.parse.urlparse(chart.get("source_url", ""))
        query = urllib.parse.parse_qs(source.query)
        if source.scheme != "https" or source.hostname != "steamdb.info" or source.path != "/charts/" or query != {"tagid": [str(tag)]}:
            raise ValueError("Each source must be a SteamDB chart for its exact tag_id")
        if chart.get("metric") != "current_concurrent_players":
            raise ValueError("The audit requires current concurrent players, not peak or global ranks")
        if not timestamp(chart.get("collected_at")):
            raise ValueError("collected_at must include a timezone")
        if chart.get("source_updated_at") is not None and not timestamp(chart["source_updated_at"]):
            raise ValueError("source_updated_at must be null or a timestamp with a timezone")
        if "source_exhausted" in chart and type(chart["source_exhausted"]) is not bool:
            raise ValueError("source_exhausted must be a JSON boolean")
        if not isinstance(chart.get("rows"), list) or len(chart["rows"]) > 10000:
            raise ValueError("Each chart needs a bounded rows array")
        seen_ranks, seen_ids = set(), set()
        previous_count = None
        for row in sorted(chart["rows"], key=lambda item: item.get("rank", 0)):
            rank, appid, count = row.get("rank"), row.get("appid"), row.get("current_players")
            if not positive_int(rank) or rank in seen_ranks:
                raise ValueError("Ranks must be unique positive integers within each tag")
            seen_ranks.add(rank)
            if appid is not None:
                if not positive_int(appid) or appid in seen_ids:
                    raise ValueError("AppIDs must be unique positive integers within each tag")
                seen_ids.add(appid)
            if type(count) is not int or count < 0:
                raise ValueError("Every row needs a nonnegative integer current_players value")
            if previous_count is not None and count > previous_count:
                raise ValueError("Rows are not ordered by current concurrent players")
            previous_count = count
            if not isinstance(row.get("name"), str) or not row["name"].strip():
                raise ValueError("Every row needs a nonempty observed title")
            if appid and row.get("appid_resolution") not in {"steamdb_export", "steam_store_exact_title"}:
                raise ValueError("A resolved AppID needs explicit source attribution")
            if row.get("appid_resolution") == "steam_store_exact_title":
                expected = f"https://store.steampowered.com/api/appdetails?appids={appid}&l=english&cc=us"
                if row.get("appid_source_url") != expected:
                    raise ValueError("A Store cross-reference needs its exact primary source URL")
    return document


def probe_metadata(charts, executable):
    rows = [row for chart in charts for row in chart["rows"] if row["rank"] <= 50]
    requests = [{"name": row["name"], "appid": row.get("appid")} for row in rows]
    completed = subprocess.run([str(executable)], input=json.dumps(requests), text=True, capture_output=True, check=True, timeout=30)
    response = json.loads(completed.stdout)
    if len(response) != len(requests) or any(value["name"] != request["name"] for value, request in zip(response, requests)):
        raise ValueError("The metadata probe returned mismatched rows")
    return iter(response)


def audit(document, inventory, executable):
    validate_charts(document)
    tags = inventory.get("tags", [])
    expected = {int(tag["tagid"]): tag["name"] for tag in tags}
    if len(expected) != len(tags) or not expected or any(not positive_int(tag) for tag in expected):
        raise ValueError("The tag inventory must have unique positive tag IDs")
    observed = {chart["tag_id"]: chart for chart in document["charts"]}
    metadata = probe_metadata(document["charts"], executable)
    rows_by_tag = {}
    for chart in document["charts"]:
        rows_by_tag[chart["tag_id"]] = [dict(row, metadata=next(metadata)) for row in chart["rows"] if row["rank"] <= 50]
    audited_at = dt.datetime.now(dt.timezone.utc)
    source_times = []
    details = []
    for tag, name in sorted(expected.items()):
        chart = observed.get(tag)
        rows = rows_by_tag.get(tag, [])
        rank_set = {row["rank"] for row in rows}
        missing = sorted(set(range(1, 51)) - rank_set)
        exhausted = bool(chart and chart.get("source_exhausted") and chart.get("source_exhausted_evidence"))
        if exhausted and rank_set == set(range(1, len(rows) + 1)):
            missing = []
        unresolved = [row["rank"] for row in rows if not row.get("appid")]
        evidence_complete = chart is not None and not missing and not unresolved
        updated_at = timestamp(chart.get("source_updated_at")) if chart else None
        source_age = (audited_at - updated_at).total_seconds() if updated_at else None
        if updated_at:
            source_times.append(updated_at)
        details.append({
            "tag_id": tag, "tag_name": name, "source_url": f"https://steamdb.info/charts/?tagid={tag}",
            "observed_rows": len(rows), "missing_ranks": missing, "unresolved_appid_ranks": unresolved,
            "source_updated_at": chart.get("source_updated_at") if chart else None,
            "collected_at": chart.get("collected_at") if chart else None,
            "complete_rank_and_identity_evidence": evidence_complete,
            "source_age_seconds": source_age,
            "freshness_verified": source_age is not None and 0 <= source_age <= 900,
            "metadata_available_rows": sum(row["metadata"]["metadata_available"] for row in rows),
            "specific_genre_rows": sum(row["metadata"]["specific_genre"] for row in rows),
            "exact_title_index_rows": sum(row["metadata"]["title_appid"] is not None for row in rows),
            "store_verified_identity_rows": sum(row.get("appid_resolution") == "steam_store_exact_title" for row in rows),
            "non_game_rows": [row["rank"] for row in rows if row.get("appid") in NON_GAME_APPIDS or (row.get("store_type") and row["store_type"] != "game")],
            "rows": rows,
        })
    available = [detail for detail in details if detail["observed_rows"]]
    unknown = sorted(set(observed) - set(expected))
    all_rows = [row for detail in details for row in detail["rows"]]
    inventory_time = timestamp(inventory.get("collected_at"))
    inventory_age = (audited_at - inventory_time).total_seconds() if inventory_time else None
    inventory_fresh = inventory_age is not None and 0 <= inventory_age <= 86400
    snapshot_span = (max(source_times) - min(source_times)).total_seconds() if source_times else None
    coherent_time_window = snapshot_span is not None and snapshot_span <= 600
    report = {
        "schema_version": 1, "version": VERSION, "audited_at": audited_at.isoformat().replace("+00:00", "Z"),
        "metric": "current_concurrent_players", "tag_inventory_source": inventory.get("source_url"),
        "tag_inventory_collected_at": inventory.get("collected_at"),
        "scope_note": "Each expected tag requires ranks 1 through 50. A global chart cannot satisfy a tag. Fewer rows need explicit evidence that the chart is exhausted.",
        "freshness_note": "Collection time is not source update time. Current coverage requires source timestamps no older than 15 minutes, a source update window at most 10 minutes wide, and a tag inventory no older than 24 hours.",
        "gameplay_note": "Title lookup and genre profiles are metadata checks. No game process, captured HUD, gameplay event or music transition was exercised by this audit.",
        "summary": {
            "expected_tags": len(expected), "observed_tags": len(available),
            "tags_without_observations": len(expected) - len(available),
            "complete_rank_and_identity_tags": sum(detail["complete_rank_and_identity_evidence"] for detail in details),
            "tags_with_verified_source_time": sum(detail["freshness_verified"] for detail in details),
            "observed_top50_rows": len(all_rows), "missing_rank_slots": sum(len(detail["missing_ranks"]) for detail in details),
            "unresolved_appid_rows": sum(not row.get("appid") for row in all_rows),
            "store_verified_identity_rows": sum(row.get("appid_resolution") == "steam_store_exact_title" for row in all_rows),
            "chart_export_identity_rows": sum(row.get("appid_resolution") == "steamdb_export" for row in all_rows),
            "metadata_available_rows": sum(row["metadata"]["metadata_available"] for row in all_rows),
            "specific_genre_rows": sum(row["metadata"]["specific_genre"] for row in all_rows),
            "known_non_game_rows": sum(len(detail["non_game_rows"]) for detail in details),
            "gameplay_verified_rows": 0, "unknown_inventory_tags": unknown,
            "tag_inventory_fresh": inventory_fresh, "source_time_span_seconds": snapshot_span,
            "complete_current_top50_coverage": bool(details) and not unknown and inventory_fresh and coherent_time_window and all(detail["complete_rank_and_identity_evidence"] and detail["freshness_verified"] for detail in details),
        }, "tags": details,
    }
    return report


def markdown_report(report):
    summary = report["summary"]
    lines = ["# Bardwidth Steam tag coverage audit", "", f"Version {VERSION}. Prepared by Haytam Elbouhmidi, Mechanical Engineer.", "", "## Result", "", "Complete current top 50 coverage is **not verified**." if not summary["complete_current_top50_coverage"] else "The imported snapshot meets the rank, identity and timestamp checks.", "", "| Measurement | Count |", "| --- | ---: |"]
    labels = [("Expected Steam tags", "expected_tags"), ("Tags with observations", "observed_tags"), ("Tags without observations", "tags_without_observations"), ("Observed rows at ranks 1 through 50", "observed_top50_rows"), ("Missing rank slots", "missing_rank_slots"), ("Rows with unresolved source AppIDs", "unresolved_appid_rows"), ("Rows with identities verified against Steam Store", "store_verified_identity_rows"), ("Rows with AppIDs supplied by chart exports", "chart_export_identity_rows"), ("Known non-game chart rows", "known_non_game_rows"), ("Rows with bundled metadata", "metadata_available_rows"), ("Rows with a specific genre", "specific_genre_rows"), ("Rows verified in actual gameplay", "gameplay_verified_rows")]
    lines.extend(f"| {label} | {summary[key]} |" for label, key in labels)
    lines.extend(["", report["scope_note"], "", report["freshness_note"], "", report["gameplay_note"], "", "## Observed charts", "", "| Tag | Observed top 50 rows | Unresolved AppIDs | Bundled metadata | Specific genre | Source update time |", "| --- | ---: | ---: | ---: | ---: | --- |"])
    for tag in report["tags"]:
        if tag["observed_rows"]:
            lines.append(f"| [{tag['tag_name']}]({tag['source_url']}) | {tag['observed_rows']} | {len(tag['unresolved_appid_ranks'])} | {tag['metadata_available_rows']} | {tag['specific_genre_rows']} | {tag['source_updated_at'] or 'Unavailable'} |")
    lines.extend(["", "## Missing tags and ranks", "", "The JSON report gives every missing rank and every unresolved identity. All tags below lack the stated rank observations.", "", "| Tag ID | Tag | Missing ranks |", "| ---: | --- | --- |"])
    for tag in report["tags"]:
        if tag["missing_ranks"]:
            ranks = "1 through 50" if tag["missing_ranks"] == list(range(1, 51)) else ", ".join(map(str, tag["missing_ranks"]))
            lines.append(f"| {tag['tag_id']} | {tag['tag_name']} | {ranks} |")
    lines.extend(["", "## Source boundaries", "", "SteamDB observations establish the displayed ranks and player counts for the three retrieved pages. Steam Store metadata can verify a title, an AppID and community tags. Store metadata does not supply the missing SteamDB rankings.", "", "SteamDB's [FAQ](https://steamdb.info/faq/) prohibits automated scraping and crawling. The direct chart request returned HTTP 403, and no retry or challenge bypass was attempted. This tool imports permitted local exports and does not fetch SteamDB pages.", "", "The [Valve tag inventory](https://store.steampowered.com/tagdata/populartags/english) defines the expected tag set. The underlying game catalog also contains a historical third party snapshot described in THIRD-PARTY-NOTICES.md. A bundled profile is not a fresh Store verification.", ""])
    return "\n".join(lines)


def fetch_steam(url):
    global _ROBOTS
    parsed = urllib.parse.urlparse(url)
    if parsed.scheme != "https" or parsed.hostname != "store.steampowered.com":
        raise ValueError("Network access is limited to Valve's public Steam Store")
    if _ROBOTS is None:
        robots_url = "https://store.steampowered.com/robots.txt"
        request = urllib.request.Request(robots_url, headers={"User-Agent": USER_AGENT})
        with urllib.request.urlopen(request, timeout=20) as response:
            raw = response.read(128 * 1024 + 1)
        if len(raw) > 128 * 1024:
            raise ValueError("The robots policy exceeds its size bound")
        _ROBOTS = urllib.robotparser.RobotFileParser(robots_url)
        _ROBOTS.parse(raw.decode("utf-8").splitlines())
    if not _ROBOTS.can_fetch(USER_AGENT, url):
        raise ValueError("Valve's robots policy excludes this request")
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=20) as response:
        if urllib.parse.urlparse(response.url).hostname != "store.steampowered.com":
            raise ValueError("The Store redirected outside its allowed host")
        raw = response.read(MAX_BYTES + 1)
        if len(raw) > MAX_BYTES:
            raise ValueError("The Store response exceeds 4 MiB")
        return raw


def fetch_inventory(path):
    raw = fetch_steam(TAG_URL)
    tags = json.loads(raw)
    if not isinstance(tags, list) or not tags or not all(positive_int(tag.get("tagid")) and isinstance(tag.get("name"), str) for tag in tags):
        raise ValueError("Unexpected Valve tag inventory response")
    write_json(path, {"schema_version": 1, "version": VERSION, "source_url": TAG_URL, "collected_at": now(), "source_sha256": hashlib.sha256(raw).hexdigest(), "tags": sorted(tags, key=lambda tag: tag["tagid"])})


def search_store(names, output):
    if len(names) > 25 or not all(isinstance(name, str) and normalize(name) for name in names):
        raise ValueError("Supply at most 25 specific titles per invocation")
    document = read_json(output) if pathlib.Path(output).exists() else {"schema_version": 1, "version": VERSION, "searches": []}
    cached = {search["name"] for search in document["searches"]}
    for name in names:
        if name in cached:
            continue
        url = "https://store.steampowered.com/api/storesearch/?" + urllib.parse.urlencode({"term": name, "l": "english", "cc": "us"})
        raw = fetch_steam(url)
        items = json.loads(raw).get("items", [])
        candidates = [{"appid": item["id"], "name": item["name"]} for item in items if positive_int(item.get("id")) and isinstance(item.get("name"), str)]
        exact = [item["appid"] for item in candidates if normalize(item["name"]) == normalize(name)]
        document["searches"].append({"name": name, "source_url": url, "collected_at": now(), "source_sha256": hashlib.sha256(raw).hexdigest(), "candidates": candidates, "exact_candidate_appid": exact[0] if len(exact) == 1 else None})
        write_json(output, document)
        time.sleep(0.25)
    return document


def fetch_store(ids, output):
    if len(ids) > 25 or len(set(ids)) != len(ids) or any(not positive_int(appid) for appid in ids):
        raise ValueError("Supply at most 25 unique positive AppIDs per invocation")
    document = read_json(output) if pathlib.Path(output).exists() else {"schema_version": 1, "version": VERSION, "apps": []}
    cached = {app["appid"] for app in document["apps"]}
    for appid in ids:
        if appid in cached:
            continue
        api = f"https://store.steampowered.com/api/appdetails?appids={appid}&l=english&cc=us"
        raw = fetch_steam(api)
        item = json.loads(raw).get(str(appid), {})
        if not item.get("success"):
            document["apps"].append({"appid": appid, "available": False, "source_url": api, "collected_at": now()})
            write_json(output, document)
            continue
        data = item["data"]
        if data.get("steam_appid") != appid:
            raise ValueError("The Store returned a different AppID")
        record = {"appid": appid, "available": True, "name": data["name"], "type": data["type"], "source_url": api, "collected_at": now(), "source_sha256": hashlib.sha256(raw).hexdigest(), "tags": []}
        document["apps"].append(record)
        document["apps"].sort(key=lambda app: app["appid"])
        write_json(output, document)
        page = f"https://store.steampowered.com/app/{appid}/?l=english&cc=us"
        html = fetch_steam(page).decode("utf-8", errors="replace")
        match = re.search(r"InitAppTagModal\(\s*" + str(appid) + r"\s*,\s*(\[.*?\])\s*,", html, re.DOTALL)
        if match:
            parsed = json.loads(match.group(1))
            record["tags"] = [{"tagid": int(tag["tagid"]), "name": tag["name"]} for tag in parsed[:20]]
        record["tags_source_url"] = page
        record["tags_source_sha256"] = hashlib.sha256(html.encode()).hexdigest()
        record["tags_collected_at"] = now()
        write_json(output, document)
        time.sleep(0.25)
    return document


def enrich(document, store):
    names = {}
    for app in store["apps"]:
        if app.get("available") and normalize(app["name"]):
            names.setdefault(normalize(app["name"]), []).append(app)
    for chart in document["charts"]:
        for row in chart["rows"]:
            candidates = names.get(normalize(row["name"]), [])
            if len(candidates) == 1 and row.get("appid_resolution") != "steamdb_export":
                app = candidates[0]
                row.update(appid=app["appid"], appid_resolution="steam_store_exact_title", appid_source_url=app["source_url"], appid_verified_at=app["collected_at"], store_type=app["type"])
    return validate_charts(document)


def apply_store(store):
    tag_names = {int(line.split("\t", 1)[0]) for line in (ROOT / "src/steam_tag_names.tsv").read_text().splitlines()}
    title_path = ROOT / "src/steam_chart_titles.tsv"
    tag_path = ROOT / "src/steam_chart_tags.tsv"
    titles = dict(line.split("\t", 1) for line in title_path.read_text().splitlines())
    base_titles = dict(line.split("\t", 1) for line in (ROOT / "src/game_titles.tsv").read_text().splitlines())
    tags = {int(key): value for key, value in (line.split("\t", 1) for line in tag_path.read_text().splitlines())}
    added_titles, updated_tags = [], []
    for app in store["apps"]:
        if not app.get("available") or app.get("type") != "game" or app.get("appid") in NON_GAME_APPIDS:
            continue
        appid = app["appid"]
        if app.get("source_url") != f"https://store.steampowered.com/api/appdetails?appids={appid}&l=english&cc=us":
            raise ValueError("Only exact primary Store appdetails records can update the bundle")
        title = normalize(app["name"])
        if title:
            previous = titles.get(title, base_titles.get(title))
            if previous and previous != str(appid):
                raise ValueError(f"Ambiguous exact title {title!r} already maps to {previous}")
            if title not in titles and title not in base_titles:
                titles[title] = str(appid)
                added_titles.append(appid)
        app_tags = [int(tag["tagid"]) for tag in app.get("tags", [])]
        if app_tags and len(app_tags) <= 20 and len(set(app_tags)) == len(app_tags) and all(tag in tag_names for tag in app_tags):
            value = ",".join(map(str, app_tags))
            if tags.get(appid) != value:
                tags[appid] = value
                updated_tags.append(appid)
    title_path.write_text("".join(f"{key}\t{value}\n" for key, value in sorted(titles.items())))
    tag_path.write_text("".join(f"{key}\t{value}\n" for key, value in sorted(tags.items())))
    return {"added_title_appids": added_titles, "updated_tag_appids": updated_tags}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    importer = commands.add_parser("import-charts", help="Validate an authorized local JSON export without network access")
    importer.add_argument("input")
    importer.add_argument("output")
    check = commands.add_parser("audit")
    check.add_argument("--charts", required=True)
    check.add_argument("--inventory", required=True)
    check.add_argument("--probe", default=str(ROOT / "tools/coverage/target/debug/bardwidth-coverage"))
    check.add_argument("--report", required=True)
    check.add_argument("--markdown")
    inventory = commands.add_parser("fetch-inventory")
    inventory.add_argument("output")
    search = commands.add_parser("search-store")
    search.add_argument("--names", required=True, help="A local JSON array with at most 25 titles")
    search.add_argument("--output", required=True)
    store = commands.add_parser("fetch-store")
    store.add_argument("--appids", required=True)
    store.add_argument("--output", required=True)
    enrich_command = commands.add_parser("enrich-charts")
    enrich_command.add_argument("--charts", required=True)
    enrich_command.add_argument("--store", required=True)
    enrich_command.add_argument("--output", required=True)
    merge = commands.add_parser("apply-store")
    merge.add_argument("input")
    arguments = parser.parse_args()
    try:
        if arguments.command == "import-charts":
            write_json(arguments.output, validate_charts(read_json(arguments.input)))
        elif arguments.command == "audit":
            report = audit(read_json(arguments.charts), read_json(arguments.inventory), pathlib.Path(arguments.probe))
            write_json(arguments.report, report)
            if arguments.markdown:
                pathlib.Path(arguments.markdown).write_text(markdown_report(report))
            print(json.dumps(report["summary"], indent=2))
        elif arguments.command == "fetch-inventory":
            fetch_inventory(arguments.output)
        elif arguments.command == "fetch-store":
            fetch_store([int(value) for value in arguments.appids.split(",")], arguments.output)
        elif arguments.command == "search-store":
            search_store(read_json(arguments.names), arguments.output)
        elif arguments.command == "enrich-charts":
            write_json(arguments.output, enrich(read_json(arguments.charts), read_json(arguments.store)))
        elif arguments.command == "apply-store":
            print(json.dumps(apply_store(read_json(arguments.input)), indent=2))
    except (ValueError, KeyError, OSError, subprocess.SubprocessError, urllib.error.URLError) as error:
        parser.exit(1, f"Coverage audit stopped: {error}\n")


if __name__ == "__main__":
    main()
