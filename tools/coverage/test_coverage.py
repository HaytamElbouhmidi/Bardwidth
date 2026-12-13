"""Bardwidth 0.14.0 | Regression tests for strict evidence boundaries."""

import pathlib
import tempfile
import unittest
from unittest.mock import patch

import coverage


def chart(rows=50):
    return {"schema_version": 1, "charts": [{
        "tag_id": 19, "tag_name": "Action", "metric": "current_concurrent_players",
        "source_url": "https://steamdb.info/charts/?tagid=19",
        "collected_at": coverage.now(), "source_updated_at": coverage.now(),
        "source_exhausted": False,
        "rows": [{"rank": rank, "appid": rank, "appid_resolution": "steamdb_export", "name": f"Game {rank}", "current_players": 1000 - rank} for rank in range(1, rows + 1)],
    }]}


def probe(charts, executable):
    return iter({"name": row["name"], "title_appid": row["appid"], "metadata_available": True, "specific_genre": True, "gameplay_verified": False} for item in charts for row in item["rows"] if row["rank"] <= 50)


class ChartImportTests(unittest.TestCase):
    def test_global_chart_cannot_satisfy_a_tag(self):
        document = chart()
        document["charts"][0]["source_url"] = "https://steamdb.info/charts/"
        with self.assertRaisesRegex(ValueError, "exact tag_id"):
            coverage.validate_charts(document)

    def test_wrong_tag_peak_ranking_and_duplicate_identifiers_are_rejected(self):
        for field, value in [("source_url", "https://steamdb.info/charts/?tagid=699"), ("metric", "peak_24h")]:
            with self.subTest(field=field):
                document = chart()
                document["charts"][0][field] = value
                with self.assertRaises(ValueError):
                    coverage.validate_charts(document)
        for field in ["rank", "appid"]:
            document = chart()
            document["charts"][0]["rows"][1][field] = 1
            with self.assertRaises(ValueError):
                coverage.validate_charts(document)

    def test_bad_counts_and_unsourced_identity_are_rejected(self):
        for field, value in [("current_players", -1), ("current_players", 1.5), ("appid_resolution", "guessed")]:
            document = chart()
            document["charts"][0]["rows"][0][field] = value
            with self.assertRaises(ValueError):
                coverage.validate_charts(document)
        document = chart()
        document["charts"][0]["rows"][1]["current_players"] = 2000
        with self.assertRaisesRegex(ValueError, "ordered"):
            coverage.validate_charts(document)

    @patch("coverage.probe_metadata", side_effect=probe)
    def test_missing_ranks_and_unobserved_tags_are_exhaustive(self, _):
        inventory = {"tags": [{"tagid": 19, "name": "Action"}, {"tagid": 699, "name": "Racing"}], "collected_at": coverage.now()}
        report = coverage.audit(chart(48), inventory, "unused")
        self.assertEqual(report["tags"][0]["missing_ranks"], [49, 50])
        self.assertEqual(report["tags"][1]["missing_ranks"], list(range(1, 51)))
        self.assertEqual(report["summary"]["missing_rank_slots"], 52)
        self.assertFalse(report["summary"]["complete_current_top50_coverage"])
        self.assertEqual(report["summary"]["gameplay_verified_rows"], 0)

    @patch("coverage.probe_metadata", side_effect=probe)
    def test_old_or_unknown_source_time_never_claims_current_coverage(self, _):
        inventory = {"tags": [{"tagid": 19, "name": "Action"}], "collected_at": coverage.now()}
        for source_time in [None, "2020-01-01T00:00:00Z"]:
            document = chart()
            document["charts"][0]["source_updated_at"] = source_time
            report = coverage.audit(document, inventory, "unused")
            self.assertEqual(report["summary"]["complete_rank_and_identity_tags"], 1)
            self.assertFalse(report["summary"]["complete_current_top50_coverage"])

    @patch("coverage.probe_metadata", side_effect=probe)
    def test_short_chart_needs_exhaustion_evidence_and_no_rank_gaps(self, _):
        inventory = {"tags": [{"tagid": 19, "name": "Action"}], "collected_at": coverage.now()}
        document = chart(2)
        document["charts"][0]["source_exhausted"] = True
        self.assertEqual(coverage.audit(document, inventory, "unused")["summary"]["missing_rank_slots"], 48)
        document["charts"][0]["source_exhausted_evidence"] = "Permitted export confirms a total of 2 matching apps"
        self.assertEqual(coverage.audit(document, inventory, "unused")["summary"]["missing_rank_slots"], 0)
        document["charts"][0]["rows"][1]["rank"] = 3
        self.assertGreater(coverage.audit(document, inventory, "unused")["summary"]["missing_rank_slots"], 0)

    @patch("coverage.probe_metadata", side_effect=probe)
    def test_unknown_appids_remain_unresolved_even_when_title_lookup_works(self, _):
        document = chart(1)
        document["charts"][0]["rows"][0].update(appid=None, appid_resolution="unresolved")
        report = coverage.audit(document, {"tags": [{"tagid": 19, "name": "Action"}]}, "unused")
        self.assertEqual(report["tags"][0]["unresolved_appid_ranks"], [1])
        self.assertFalse(report["tags"][0]["complete_rank_and_identity_evidence"])

    def test_ambiguous_store_names_do_not_resolve_identity(self):
        document = chart(1)
        document["charts"][0]["rows"][0].update(appid=None, appid_resolution="unresolved")
        apps = [{"appid": appid, "available": True, "name": "Game 1", "type": "game", "collected_at": coverage.now(), "source_url": f"https://store.steampowered.com/api/appdetails?appids={appid}&l=english&cc=us"} for appid in [10, 20]]
        result = coverage.enrich(document, {"apps": apps})
        self.assertIsNone(result["charts"][0]["rows"][0]["appid"])
        result = coverage.enrich(document, {"apps": apps[:1]})
        self.assertEqual(result["charts"][0]["rows"][0]["appid"], 10)
        self.assertEqual(result["charts"][0]["rows"][0]["appid_resolution"], "steam_store_exact_title")

    def test_network_boundary_rejects_steamdb_and_other_hosts(self):
        for url in ["https://steamdb.info/charts/?tagid=19", "https://example.com/", "http://store.steampowered.com/api/appdetails"]:
            with self.assertRaisesRegex(ValueError, "Valve"):
                coverage.fetch_steam(url)

    def test_store_updates_exclude_software_and_preserve_ambiguous_titles(self):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            source = root / "src"
            source.mkdir()
            (source / "steam_tag_names.tsv").write_text("19\tAction\n699\tRacing\n")
            (source / "game_titles.tsv").write_text("existing title\t10\n")
            (source / "steam_chart_titles.tsv").write_text("")
            (source / "steam_chart_tags.tsv").write_text("")
            apps = [{"appid": appid, "available": True, "name": name, "type": app_type, "source_url": f"https://store.steampowered.com/api/appdetails?appids={appid}&l=english&cc=us", "tags": [{"tagid": 699}]} for appid, name, app_type in [(30, "Useful Game", "game"), (40, "Desktop Utility", "application"), (4484970, "Wallpaper Animator", "game")]]
            with patch.object(coverage, "ROOT", root):
                result = coverage.apply_store({"apps": apps})
                self.assertEqual(result["added_title_appids"], [30])
                self.assertEqual((source / "steam_chart_titles.tsv").read_text(), "useful game\t30\n")
                self.assertEqual((source / "steam_chart_tags.tsv").read_text(), "30\t699\n")
                apps[0]["name"] = "Existing Title"
                with self.assertRaisesRegex(ValueError, "Ambiguous"):
                    coverage.apply_store({"apps": apps})
                self.assertEqual((source / "steam_chart_titles.tsv").read_text(), "useful game\t30\n")


if __name__ == "__main__":
    unittest.main()
