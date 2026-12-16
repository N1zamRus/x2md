"""Checks for scoring and aggregation errors that could change the conclusion."""

import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import run


class QualityTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        (self.root / "reference.txt").write_text("RECORD00001 alpha alpha RECORD00002 beta")
        self.case = {"reference": "reference.txt", "sections": 2, "structure_checks": {}}
        self.patcher = patch.object(run, "CORPUS", self.root)
        self.patcher.start()
        self.addCleanup(self.patcher.stop)

    def test_missing_word_occurrences_and_marker_are_detected(self):
        result = run.quality(self.case, "RECORD00001 alpha beta")
        self.assertEqual(result["token_recall"], 3 / 5)
        self.assertEqual(result["markers_found"], 1)

    def test_reordering_and_duplicates_are_detected_even_with_full_recall(self):
        result = run.quality(self.case, "RECORD00002 beta RECORD00001 alpha alpha RECORD00001")
        self.assertEqual(result["token_recall"], 1)
        self.assertFalse(result["markers_in_order"])
        self.assertEqual(result["duplicate_markers"], 1)

    def test_structure_accepts_inline_formatting_and_requires_real_constructs(self):
        self.case["structure_checks"] = {
            "heading": "Section 00001",
            "table": ["Item", "Units", "Cost"],
            "link": {"text": "Reference guide", "url": "https://example.org/reference"},
        }
        for heading in ["Section 00001", "**Section 00001**", "<strong>Section 00001</strong>"]:
            with self.subTest(heading=heading):
                output = (
                    f"# {heading}\n\n| Item | Units | Cost |\n| --- | --- | --- |\n"
                    "| sensor | 7 | 12.50 |\n\n[Reference guide](https://example.org/reference)"
                )
                self.assertTrue(all(run.quality(self.case, output)["structure"].values()))
        output = "Section 00001\n\nItem Units Cost\n\nReference guide https://example.org/reference"
        self.assertFalse(any(run.quality(self.case, output)["structure"].values()))


class MeasurementTests(unittest.TestCase):
    def sample(self, times, output_hash="same"):
        return {
            "status": "success",
            "warm_ns": times,
            "output_sha256": output_hash,
            "quality": {},
            "output": "sample.md",
        }

    def test_aggregate_uses_median_of_workers_and_exposes_output_changes(self):
        result = run.summarize(
            [
                self.sample([1_000_000, 3_000_000]),
                self.sample([10_000_000], "different"),
            ]
        )
        self.assertEqual(result["warm_median_ms"], 6)
        self.assertFalse(result["output_stable_across_samples"])

    def test_failed_workers_cannot_make_a_successful_comparison(self):
        result = run.summarize([self.sample([100]), {"status": "error", "error": "timeout"}])
        self.assertEqual(result["status"], "partial")
        self.assertEqual(result["successful_samples"], 1)

    def test_committed_inputs_match_manifest(self):
        manifest = json.loads((run.CORPUS / "manifest.json").read_text())
        self.assertEqual(len(manifest["cases"]), 21)
        for case in manifest["cases"]:
            with self.subTest(case=case["id"]):
                data = (run.CORPUS / case["file"]).read_bytes()
                self.assertEqual(len(data), case["bytes"])
                self.assertEqual(run.sha256(data), case["sha256"])
                self.assertTrue((run.CORPUS / case["reference"]).is_file())


if __name__ == "__main__":
    unittest.main()
