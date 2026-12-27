"""Checks the attribution and presentation of independently recorded comparisons."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import rustindex

from regenerate import charge_at_fault, corpus_for, require_corpus_revision, shared_entry_item, state_of


class EvidenceTests(unittest.TestCase):
    def test_corpus_revision_must_match_pin(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "summary.json").write_text(json.dumps({"run": {"repository": "old"}}))
            require_corpus_revision(tmp, "old")
            with self.assertRaises(SystemExit):
                require_corpus_revision(tmp, "new")

    def test_prefixed_and_plain_corpus_counts_are_combined(self):
        rows = {
            "FORECAST.ETS.STAT": {"cells": 3, "matched": 3, "worst_ulp": 0},
            "XLFN.FORECAST.ETS.STAT": {"cells": 105, "last_bit": 9, "refused": 96, "worst_ulp": 2},
        }
        corpus = corpus_for("FORECAST.ETS.STAT", rows)
        self.assertEqual(corpus["cells"], 108)
        self.assertEqual(corpus["matched"], 3)
        self.assertEqual(corpus["worst_ulp"], 2)
        label, _, detail = state_of("FORECAST.ETS.STAT", {"kind": "implemented"}, None, corpus, 0)
        self.assertEqual(label, "differs")
        self.assertIn("9 differ by at most 16 ULP", detail)
        self.assertIn("96 are refused", detail)

    def test_answers_that_could_not_be_compared_are_no_difference(self):
        bank = {"rows": 10, "matched": 7, "unread": 1, "excluded": 2}
        corpus = {"cells": 4, "matched": 3, "pending": 1}
        label, summary, detail = state_of("EXAMPLE", {"kind": "implemented"}, bank, corpus, 0)
        self.assertEqual((label, summary), ("matches", "Matches all 10 recorded answers compared"))
        self.assertIn("4 more could not be compared", detail)
        label, _, _ = state_of("EXAMPLE", {"kind": "implemented"}, None, {"cells": 1, "pending": 1}, 0)
        self.assertEqual(label, "unmeasured")

    def test_a_difference_is_charged_to_the_function_at_fault(self):
        listed = "cause\tfunction\tsource\tcase\na\tFIELDVALUE\tworkbook\tbook Sheet R1C1\n"
        rows = {"ROWS": {"cells": 2, "matched": 1, "other_mismatch": 1}, "SUM": {"cells": 1, "other_mismatch": 1}}
        counted = {"functions": rows, "differing": [["ROWS", "other_mismatch", "book Sheet R1C1"], ["SUM", "other_mismatch", "book Sheet R2C1"]]}
        with mock.patch("regenerate.show", return_value=listed):
            charged = charge_at_fault(counted, "", "")
        self.assertEqual(charged["ROWS"], {"cells": 2, "matched": 1, "other_mismatch": 0, "elsewhere": 1})
        self.assertEqual(charged["SUM"], rows["SUM"])
        self.assertEqual(state_of("ROWS", {"kind": "implemented"}, None, charged["ROWS"], 0)[0], "matches")

    def test_a_known_cause_decides_the_label(self):
        bank = {"rows": 10, "matched": 9, "other_mismatch": 1}
        known = {"decision": "varies", "last_bit": False}
        state = lambda bank, *causes: state_of("EXAMPLE", {"kind": "implemented"}, bank, None, 0, causes)[0]
        self.assertEqual(state(bank, known), "explained")
        self.assertEqual(state(bank), "differs")
        self.assertEqual(state(bank, known, {"decision": "repair", "last_bit": False}), "differs")
        # A case kept outside the bank counts as much.
        self.assertEqual(state({"rows": 10, "matched": 10}, {"decision": "new", "last_bit": False}), "differs")
        self.assertEqual(state({"rows": 10, "matched": 9, "last_bit": 1}, {"decision": "documented", "last_bit": True}), "close")

    def test_missing_workbook_result_is_not_called_a_refusal(self):
        corpus = {"cells": 4, "matched": 3, "failed": 1}
        label, summary, detail = state_of("EXAMPLE", {"kind": "implemented"}, None, corpus, 0)
        self.assertEqual(label, "differs")
        self.assertIn("1 of 4", summary)
        self.assertIn("1 failed or were missing", detail)
        self.assertNotIn("refused", detail)

    def test_shared_family_id_selects_the_attached_kernel(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "crates/calc-func/src/catalogue"
            src.mkdir(parents=True)
            (src / "demo.rs").write_text("""use calc_catalogue::ported::demo::{CODE, ENTRIES as DECLARATIONS};
ported_shared_family! {
  1 first |s, a, sv| { first_kernel(s, a) }
  2 second |s, a, sv| { second_kernel(s, a) }
}
""")
            declarations = root / "crates/calc-catalogue/src"
            declarations.mkdir(parents=True)
            (declarations / "ported.rs").write_text("pub mod demo { pub const CODE: u16 = 123; }")
            index = rustindex.Index(src.parent)
            item, _ = shared_entry_item(index, root, {"id": (123 << 16) | 2, "spelling": "SECOND"})
            self.assertIn("second_kernel", item.text)
            self.assertNotIn("first_kernel", item.text)

    def test_shared_family_id_selects_the_kernel_of_a_resumable_function(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "crates/calc-func/src/catalogue"
            src.mkdir(parents=True)
            (src / "demo.rs").write_text("""use calc_catalogue::ported::demo::{CODE, ENTRIES as DECLARATIONS};
fn first_start() {}
fn second_start() {}
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 first_resume => first_start;
    2 second_resume => second_start;
}
""")
            declarations = root / "crates/calc-catalogue/src"
            declarations.mkdir(parents=True)
            (declarations / "ported.rs").write_text("pub mod demo { pub const CODE: u16 = 123; }")
            index = rustindex.Index(src.parent)
            item, roots = shared_entry_item(index, root, {"id": (123 << 16) | 2, "spelling": "SECOND"})
            self.assertIn("second_resume => second_start;", item.text)
            self.assertNotIn("first", item.text)
            self.assertEqual([root.name for root in roots], ["second_start"])

    def test_missing_attribution_does_not_create_measurements(self):
        self.assertIsNone(corpus_for("ABS", {"XLFN.ABSENT": {"cells": 1}}))


if __name__ == "__main__":
    unittest.main()
