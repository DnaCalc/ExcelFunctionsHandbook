# data/ — machine projections

This is the Handbook's only mechanically synchronized organ (see `OPERATIONS.md` section 2).
Never hand-edit it.

- `calcfunc/` is written by `tools/efh-calcfunc/regenerate.py` from the DnaCalc commit in
  `calcfunc/pin.json`: the state of our implementation, quoted Rust, Excel-environment variants and
  the per-function corpus tally.
- `functions/<function_id>.json` holds one file per entry. Signature, arity and admission come from
  that same commit, or from a named Microsoft page for an entry the catalogue does not describe.
- `index.json` holds provenance, counts and the row list.
- `localization/microsoft-support-function-index.json` is the complete 20,360-row, 40-locale
  Microsoft Support alphabetical-index harvest, without its localized one-line description column
  (removed 2026-12-01, owner decision, `docs/plan/CLEAN_ROOM.md` in DnaCalc). The seven columns that
  remain (locale, list article GUID, function article GUID, localized name, localized article URL,
  version marker, localized category) are preserved as harvested; only relative Microsoft Support
  links are made absolute. Nothing in this repository reads or writes the removed column.
- Identity, category and localization fields are a frozen spine: their earlier source is retired.

## Microsoft's text

Some fields hold Microsoft's own words, as harvested from Microsoft's support site
(support.microsoft.com) and kept verbatim with their source; they are Microsoft's text, copyright
Microsoft Corporation, not Handbook content, and not under the Handbook's CC BY 4.0 licence:

- `functions/<id>.json` `docs.english_description`: Microsoft's English one-line description of
  the function; its source is the same object's `docs.microsoft_url`.
- `localization/microsoft-support-function-index.json` `rows[].localized_name` and
  `rows[].localized_category`: the function names and category names Microsoft's index uses in 40
  languages, kept as interface names and links; each row's source is its `localized_function_url`,
  from the list article `list_article_guid`. The localized one-line descriptions are not kept.

`descriptions.short` is the Handbook's own one-line description (`short_source`
`dna-calc-own`, from `content/descriptions/dna-calc-own.json`), not Microsoft's.

## The spine, and the 534 → 554 reconciliation

The row spine is OxFunc's published snapshot export (534 rows: 511 functions + 23 operators).
Seven of those rows are combined byte-variant documentation rows (`FIND, FINDB`; `LEFT, LEFTB`;
`LEN, LENB`; `MID, MIDB`; `REPLACE, REPLACEB`; `RIGHT, RIGHTB`; `SEARCH, SEARCHB`) — an
artifact of Microsoft documenting each pair in one article. The OxFunc runtime registry (the
canonical metadata source) models the variants as distinct functions with distinct semantics,
and so does the Handbook: each combined row is split into per-function entries, giving
541 entries covering the 534 published rows, and thirteen added functions make 554. Every entry's `published_row_id` records which
published row it came from.

## Field notes

- `registry_backed` says the entry has a row in the calc-func catalogue at the pin.
- `signature_placeholder` is false on every entry; the site build fails otherwise.
- `admission.label` is `implemented`, `formula_layer`, `not_modelled`, `not_implemented`,
  `deferred` or `host`, with a reason for the last four.
- `localized_names` contains only function-resolved names from the 40-locale harvest. Article GUID
  is not treated as function identity: the ten IS functions share one article, seven byte-function
  pairs have combined source rows, and FORECAST.LINEAR and IMAGINARY have no distinct W28 row.
  Those pages leave
  `localized_names` empty and explain the source relationship in `localization`; every raw name,
  category, version marker, and link remains in the localization organ (the localized one-line
  help strings do not: they were removed 2026-12-01).
- `localization` is an object for all 518 functions and `null` for all 23 operators. Its honest
  association states are `function/article_unique` (491 pages),
  `shared_article/english_name_match` (FORECAST, whose sole en-US W28 row names FORECAST even
  though its article GUID is also used by FORECAST.LINEAR),
  `shared_published_row/combined_row` (14 pages),
  `shared_article/unresolved_shared_guid` (10 pages), and
  `function/missing_source_row` (FORECAST.LINEAR and IMAGINARY).
- The localization organ holds no localized descriptions and is not a localized help article: it has
  names, categories, version markers and article links only.
- When the live registry has no short description, the official English documentation description
  supplies `descriptions.short`. COPILOT and JIS take their complete English docs object (URL plus
  description) from the W28 en-US row because the baseline catalog descriptions are blank; their
  `vintage.docs` and `vintage.descriptions` both name that W28 basis.

## Excel environment differences

Excel's function results are assumed to be the same in every Excel build, on every platform
(Windows, Mac, web; 32- or 64-bit) and on every CPU. Every reading records the build, platform and
CPU it was taken in where these are known; a difference, once found, is rechecked and recorded. The
record of that is family **F19**, one file per function at
`content/evidence/environments/<function_id>.json` (schema
`tools/schemas/f19-excel-environments.schema.json`, checked by `efh-validate check-organ`; cross
references checked by the rubric tests). It lives in the curated evidence organ beside the F5
records, not in `data/`, because it is measurement evidence rather than a projection of OxFunc, and
`efh-calcfunc` never writes it. `efh environments render` (in `tools/efh`) generates
`content/evidence/EXCEL-ENVIRONMENTS.md` (every known difference, every same-input comparison, the
untested sensitivities, and where each function's readings come from) and a section
"Excel versions, platforms and CPUs" on each affected page in `content/functions/`;
`efh environments check` fails when either is stale.

A record holds, for one function:

- `environments[]`: each Excel environment the record names: `excel_version`, `excel_build`,
  `platform` (`windows`, `mac`, `web`, ...), `os`, `excel_bitness`, `cpu`, `cpu_vendor`,
  `cpu_microarchitecture`, `workbook_compatibility`, `update_channel`, each `not-recorded` when
  the capture did not record it, and `basis` (where the fields come from). `env_id` is
  `<platform>-<bitness>-<version>.<build>-<cpu>` with `nr` for an unrecorded part.
- `readings[]`: which environments the readings come from, with the number of distinct inputs read,
  first and last observation date, and the evidence. One environment and no comparison means
  "only measured on one build", which the pages never present as "no difference".
- `comparisons[]`: checks that read the same inputs in two or more environments: axis (which
  environment fields differ), inputs compared, inputs with different results, method, evidence.
  "No difference known" rests on these.
- `differences[]`: one entry per input whose result differs: the inputs (`kind`, `display`, and the
  exact binary64 `bits` for numbers), each observed result with its environment, date and evidence,
  the recheck state (`not-rechecked`, `confirmed`, `not-reproduced`) and a one-sentence note.
- `sensitivities[]`: reasons to expect a difference that no Excel-to-Excel comparison has settled
  (for example a result that follows x87 microcode, which differs by CPU vendor in principle).

Every evidence entry names `repository` (OxFunc, CalcFunc-Evidence, ExcelFunctionsHandbook or
DnaCalc), the full `commit`, the `path` (a file or a folder), an optional `locator` and the raw
`sha256` where one file is cited.

### Seed (2026-10-30, DnaCalc dc-dfl.1)

The seed was harvested from the Excel answers in CalcFunc-Evidence (`cache/`, `runs/` and the W109
banks under `work/w109/`) and OxFunc's committed `docs/function-lane/evidence/`, keyed by function
and exact argument bits. Accepted as readings: `oracle-cache-v1` records, cell-reference
`*_excel_comparison*` records, and `answers-*.json` files whose environment is recorded (in the
file's `capture_provenance`, a `capture_provenance.json` beside it, the run's rollup, DnaCalc's
folder label in `migration/evidence/oxfunc-smart-fuzzer.json`, or a `build<NNNNN>` file name).
Excluded: formula-literal runs (Excel reads a typed number literal to 15 significant digits, so
their inputs are not the bits the record names; the two cross-build "differences" the first pass
found were exactly this), model or prediction files, and answers whose build is not recorded.
Prose comparisons in OxFunc's notes (COMBIN, builds 20131 and 20228) and the CPU-scoped counts of
the F5 records are seeded as comparisons and sensitivities with their citations.

### Future feed: the DnaCalc witness judge

DnaCalc's witness judge (`cargo xtask witness judge`, DnaCalc dc-ymjf.2, with the build-drift
recapture of dc-ymjf.3) is to hand over environment conflicts as one JSON file per run, which a
Handbook ingest step maps onto F19 without inference. Format `dnacalc-excel-environment-report/1`:

```json
{
  "format": "dnacalc-excel-environment-report/1",
  "producer": {"repository": "DnaCalc", "commit": "<40 hex>", "command": "cargo xtask witness judge --bank full"},
  "environments": [
    {"env_key": "<producer's own id>", "excel_version": "16.0", "excel_build": "20527",
     "platform": "windows", "os": "Windows (64-bit) NT 10.00", "excel_bitness": "64-bit",
     "cpu": "<processor name as Windows reports it>", "workbook_compatibility": "2",
     "update_channel": "<or not-recorded>", "input_plumbing": "cell_value2_bulk"}
  ],
  "functions": [
    {
      "function": "EXP",
      "readings": [
        {"env_key": "...", "rows": 1224, "first_captured_utc": "...", "last_captured_utc": "...",
         "sources": [{"repository": "...", "commit": "<40 hex>", "path": "...", "sha256": "<64 hex>"}]}
      ],
      "comparisons": [
        {"env_keys": ["...", "..."], "rows_compared": 200, "rows_differing": 1,
         "sources": [{"repository": "...", "commit": "...", "path": "...", "sha256": "..."}]}
      ],
      "conflicts": [
        {"args": [{"kind": "number", "bits": "0x3ff0000000000001"}],
         "observations": [
           {"env_key": "...", "result": {"kind": "number", "bits": "0x4005bf0a8b14576a"},
            "captured_utc": "...", "source": {"repository": "...", "commit": "...", "path": "...",
            "sha256": "...", "row_id": "<witness id>"}}
         ],
         "recaptured": {"status": "not-rechecked | confirmed | not-reproduced", "captured_utc": null}}
      ]
    }
  ]
}
```

Rules for the producer: one report covers whole banks (a function absent from `functions[]` was not
judged); every row is keyed by exact argument bits, never by formula text; a result is typed
(`number` with bits, `text`, `logical`, `error` with Excel's literal, `blank`, `array`); a conflict
lists every environment that read the input, including those that agree; a conflict is reported
when found, with `recaptured.status` `not-rechecked` until the input has been read again in each
environment involved; nothing is dropped as noise. The ingest step adds `display` (shortest round-trip decimal),
derives `axis` from the environment fields that differ, mints `XC-`/`XD-` ids, merges readings by
environment, and never edits a conflict once recorded: a later recapture appends to its recheck.
