#!/usr/bin/env python3
"""Regenerates data/calcfunc/ and the catalogue fields of data/functions/ from a pinned DnaCalc commit.

    python3 tools/efh-calcfunc/regenerate.py --dnacalc PATH [--pin SHA] [--corpus-run DIR]

PATH is a clean clone of https://github.com/DnaCalc/DnaCalc at the pin; the pin lives in
data/calcfunc/pin.json. --corpus-run names the output of

    cargo xtask corpus --oracle --no-capture --cache CACHE --out DIR

at that same commit, and refreshes data/calcfunc/corpus-tally.json; without it the committed tally
is used and must name the pin. Nothing here is edited by hand: state, signatures, arity, admission
and the code excerpts all come from the commit.
"""
import argparse, csv, hashlib, io, json, os, re, subprocess, sys, tempfile, textwrap
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
sys.path.insert(0, str(HERE))
import rustindex  # noqa: E402
import tally as corpus_tally  # noqa: E402

GITHUB = "https://github.com/DnaCalc/DnaCalc"
DATA = REPO / "data"
OUT = DATA / "calcfunc"
SERIES = json.loads((HERE / "non-catalogue.json").read_text(encoding="utf8"))


# What a measurement writes. A commit that changes these alone calculates as the one before it.
MEASURED_LISTS = {"crates/calc-func/witness-status.tsv", "crates/calc-func/class-status.tsv",
                  "crates/calc-func/witness-differences.tsv", "crates/calc-func/differences.tsv", "docs/plan/RELEASES.md"}


def require_corpus_revision(corpus_run, pin, root=None):
    """The run was made at the pin, or at a commit from which only the measured lists changed."""
    run = json.loads((Path(corpus_run) / "summary.json").read_text()).get("run", {}).get("repository") or ""
    if run == pin:
        return
    if root is None or not re.fullmatch("[0-9a-f]{40}", run) or \
            set(git(root, "diff", "--name-only", run, pin).splitlines()) - MEASURED_LISTS:
        raise SystemExit("the corpus run names another commit; run the corpus at the pin")


STATE_LABELS = {
    "matches": "Matches every recorded Excel answer",
    "close": "Close: last-bit deviations remain",
    "explained": "Same as Excel, with known exceptions",
    "differs": "Known larger differences",
    "refuses": "Refuses or not implemented",
    "deferred": "Deferred: its owner has not built it yet",
    "host": "Implemented; needs a host route",
    "absent": "Not in Excel",
    "unmeasured": "Implemented, no recorded answers attributed to it",
}
OPERATORS = {
    "OP_ADD": ("+", "infix"), "OP_SUBTRACT": ("-", "infix"), "OP_MULTIPLY": ("*", "infix"),
    "OP_DIVIDE": ("/", "infix"), "OP_POWER": ("^", "infix"), "OP_NEGATE": ("-", "prefix"),
    "OP_UNARY_PLUS": ("+", "prefix"), "OP_PERCENT": ("%", "postfix"), "OP_EQUAL": ("=", "infix"),
    "OP_NOT_EQUAL": ("<>", "infix"), "OP_LESS_THAN": ("<", "infix"), "OP_LESS_EQUAL": ("<=", "infix"),
    "OP_GREATER_THAN": (">", "infix"), "OP_GREATER_EQUAL": (">=", "infix"), "OP_CONCAT": ("&", "infix"),
}


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args], text=True).strip()


def show(root, pin, path):
    return subprocess.check_output(["git", "-C", str(root), "show", f"{pin}:{path}"]).decode("utf8")


class Dumper:
    """Builds the dump tool against the checkout: the catalogue's own signature help, and calls."""

    def __init__(self, root):
        self.scratch = tempfile.TemporaryDirectory(prefix="efh-calcfunc-")
        scratch = Path(self.scratch.name)
        (scratch / "src").mkdir()
        (scratch / "src/main.rs").write_text((HERE / "dump/src/main.rs").read_text())
        (scratch / "Cargo.toml").write_text((HERE / "dump/Cargo.toml.in").read_text().replace("@DNACALC@", str(root)))
        (scratch / "Cargo.lock").write_text((Path(root) / "Cargo.lock").read_text())
        (scratch / "rust-toolchain.toml").write_text((Path(root) / "rust-toolchain.toml").read_text())
        subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=scratch, check=True)
        self.binary = str(Path(os.environ.get("CARGO_TARGET_DIR", scratch / "target")).resolve() / "release/efh-calcfunc-dump")

    def catalogue(self):
        return json.loads(subprocess.check_output([self.binary]))

    def bank_mismatches(self, path):
        with open(path, "rb") as trace:
            return json.loads(subprocess.run([self.binary, "bank-mismatches"], stdin=trace, stdout=subprocess.PIPE, check=True).stdout)

    def calls(self, lines):
        out = subprocess.run([self.binary, "eval"], input="\n".join(lines) + "\n", text=True, capture_output=True, check=True)
        return out.stdout.split()


def family_regions(text, code):
    regions = []
    for m in re.finditer(r"\bFAMILY\s*:\s*(?:super::)?Family\s*=\s*(?:super::)?Family\s*\{", code):
        regions.append((m.start(), rustindex.matching(code, m.end() - 1)))
    for m in re.finditer(r"\bported_family!\s*\{", code):
        regions.append((m.start(), rustindex.matching(code, m.end() - 1)))
    return regions


def opener(code, position):
    """The bracket that encloses `position`, searching backwards."""
    depth = 0
    for i in range(position - 1, -1, -1):
        c = code[i]
        if c in ")}]":
            depth += 1
        elif c in "({[":
            if depth == 0:
                return i
            depth -= 1
    return -1


def shared_entry_item(index, root, target):
    """Follow the shared catalogue family and member ID to its attached kernel."""
    family, member = divmod(target["id"], 65536)
    for relative, (text, code) in index.files.items():
        if not relative.startswith("catalogue/"):
            continue
        # rustfmt sorts and wraps the braced list, so CODE need not come first on one line.
        imported = next((m for m in re.finditer(r"use\s+calc_catalogue::([\w:]+)::\{([^}]*)\}", code)
                         if re.search(r"\bCODE\b", m.group(2)) and re.search(r"\bENTRIES\s+as\s+DECLARATIONS\b", m.group(2))), None)
        if not imported:
            continue
        parts = imported.group(1).split("::")
        source = root / "crates/calc-catalogue/src" / (parts[0] + ".rs")
        declaration = source.read_text(encoding="utf8")
        if len(parts) > 1:
            masked = rustindex.mask(declaration)
            module = re.search(r"\bpub\s+mod\s+" + re.escape(parts[1]) + r"\s*\{", masked)
            if not module:
                raise SystemExit(f"shared catalogue module missing: {parts}")
            declaration = declaration[module.end():rustindex.matching(masked, module.end() - 1)]
        code_number = re.search(r"\bconst\s+CODE\s*:\s*u16\s*=\s*(\d+)", declaration)
        if not code_number or int(code_number.group(1)) != family:
            continue
        modname = relative[:-3]
        ported = re.search(r"(?m)^[ \t]*" + str(member) + r"\s+([a-z_]\w*)\s*(?:resume\s+\w+\s*=>\s*[\w:]+;\s*)?\|[^|]*\|\s*\{", code)
        if ported:
            brace = code.index("{", ported.start(), ported.end())
            return row_item(index, relative, modname, target["spelling"], text, code, ported.start(), rustindex.matching(code, brace)), []
        # `5 bycol_resume => bycol_start;`: the macro makes the first name, the second is the kernel.
        started = re.search(r"(?m)^[ \t]*" + str(member) + r"\s+[a-z_]\w*\s*=>\s*([a-z_]\w*)\s*;", code)
        if started:
            roots = [item for item in index.by_name.get(started.group(1), []) if item.module == modname and not item.owner]
            if not roots:
                raise SystemExit(f"missing kernel {started.group(1)} for {target['spelling']}")
            return row_item(index, relative, modname, target["spelling"], text, code, started.start(), started.end()), roots
        constant = re.search(r"\bconst\s+(\w+)\s*:\s*FunctionId\s*=\s*FunctionId::new\(CODE,\s*" + str(member) + r"\s*\)", declaration)
        if constant:
            ident = constant.group(1)
            attach = re.search(r"(?m)^[ \t]*(?:" + re.escape(ident) + r"\s*=>\s*(?:\w+\()?|x\s+if\s+x\s*==\s*" + re.escape(ident) + r"\.raw\(\)\s*=>\s*Kernel::\w+\()(\w+)", code)
            if attach:
                kernel = attach.group(1)
                roots = [item for item in index.by_name.get(kernel, []) if item.module == modname and not item.owner]
                if not roots:
                    raise SystemExit(f"missing kernel {kernel} for {target['spelling']}")
                end = code.find("\n", attach.end())
                return row_item(index, relative, modname, target["spelling"], text, code, attach.start(), end if end >= 0 else len(code)), roots
        raise SystemExit(f"shared catalogue attachment not found for {target['spelling']} ({family}.{member})")
    return None


def entry_item(index, root, target):
    """The declaration of one catalogue entry and the kernels it names."""
    spelling, notation = target["spelling"], target["notation"]
    shared = shared_entry_item(index, root, target)
    if shared:
        return shared
    for relative, (text, code) in index.files.items():
        if not relative.startswith("catalogue/"):
            continue
        module = relative[:-3]
        for start, end in family_regions(text, code):
            region = text[start:end]
            if notation == "call":
                row = re.search(r'^[ \t]*\d+\s+\w+\s+"' + re.escape(spelling) + r'"\s*\(\d+,\s*\d+\)', region, re.M)
                if row:
                    at = start + row.start()
                    bar = code.index("|", at)
                    open_brace = code.index("{", code.index("|", bar + 1))
                    stop = rustindex.matching(code, open_brace)
                    first = at
                    return row_item(index, relative, module, spelling, text, code, first, stop), []
                for m in re.finditer(r'"' + re.escape(spelling) + r'"', region):
                    item = literal_item(index, relative, module, spelling, text, code, start + m.start())
                    if item:
                        return item
            else:
                kind = notation.capitalize()
                for m in re.finditer(r'"' + re.escape(spelling) + r'"\s*,\s*Notation::' + kind, region):
                    item = literal_item(index, relative, module, spelling + " " + notation, text, code, start + m.start())
                    if item:
                        return item
    # RTD: declared with the entries no kernel answers, and attached there by its own arm.
    for relative, (text, code) in index.files.items():
        arm = re.search(r"\bUnheldKind::" + re.escape(spelling.capitalize()) + r"\b[^=;]*=>\s*Kernel::Eager\((\w+)\)", code)
        if notation == "call" and relative.startswith("catalogue/") and arm:
            roots = [i for i in index.by_name.get(arm.group(1), []) if i.module == relative[:-3] and not i.owner]
            if roots:
                return row_item(index, relative, relative[:-3], spelling, text, code, arm.start(), arm.end()), roots
    raise SystemExit(f"no declaration found for {spelling} ({notation})")


def row_item(index, relative, module, name, text, code, start, stop):
    line = text.rfind("\n", 0, start) + 1
    item = rustindex.Item(key=f"{module}::entry::{name}", module=module, file=relative, name=name, owner="",
                          start=line, end=stop, start_line=text.count("\n", 0, line) + 1,
                          end_line=text.count("\n", 0, stop) + 1, text=text[line:stop], code=code[line:stop])
    return item


def literal_item(index, relative, module, name, text, code, position):
    bracket = opener(code, position)
    if bracket < 0:
        return None
    if code[bracket] == "{":
        stop = rustindex.matching(code, bracket)
        head = text.rfind("\n", 0, bracket) + 1
        block = code[head:stop]
        kernels = re.findall(r"Kernel::(?:Eager|Lazy)\((\w+)\)", block) + re.findall(r"(?:run|start):\s*(\w+)", block)
    elif code[bracket] == "(":
        stop = rustindex.matching(code, bracket, "(", ")")
        head = text.rfind("\n", 0, bracket) + 1
        block = code[head:stop]
        arguments = re.findall(r"([a-z_][a-z0-9_]*)\s*,?\s*\)\s*$", block.rstrip())
        kernels = arguments[:1]
    else:
        return None
    item = row_item(index, relative, module, name, text, code, bracket, stop)
    roots = [i for k in kernels for i in index.by_name.get(k, []) if i.module == module and not i.owner]
    return item, roots


def extract_code(index, root, dump, formula_index, formula_roots):
    """Each entry's declaration, its own kernels and the kernels it shares."""
    reached = {}
    for target in dump:
        found = entry_item(index, root, target)
        item, roots = found
        items, plumbing = index.closure([item] + roots)
        name = target["spelling"] if target["notation"] == "call" else f'{target["spelling"]} {target["notation"]}'
        reached[name] = (item, items, plumbing)
    for name, keys in formula_roots.items():
        roots = [formula_index.items[k] for k in keys]
        items, plumbing = formula_index.closure(roots)
        reached[name] = (roots[0], items, plumbing)
    users = Counter()
    for _, items, _ in reached.values():
        for key in items:
            users[key] += 1
    fragments, entries = {}, {}

    def keep(item, prefix):
        key = item.key
        if key not in fragments:
            fragments[key] = dict(file=prefix + item.file, start_line=item.start_line, end_line=item.end_line,
                                  name=(f"{item.owner}::{item.name}" if item.owner else item.name),
                                  module=item.module, users=users.get(key, 0), text=textwrap.dedent(item.text).rstrip() + "\n")
        return key

    for name, (item, items, plumbing) in sorted(reached.items()):
        prefix = "crates/calc-fml/src/" if name in formula_roots else "crates/calc-func/src/"
        own, shared = [], []
        for key, value in sorted(items.items(), key=lambda kv: (kv[1].file, kv[1].start_line)):
            (own if users[key] == 1 else shared).append(keep(value, prefix))
        order = [item.key] + [k for k in own if k != item.key]
        entries[name] = dict(own=order, shared=shared, plumbing=[keep(v, "crates/calc-func/src/") for _, v in sorted(plumbing.items())])
    return dict(fragments=fragments, entries=entries)


def read_bank(root, pin):
    rows = {}
    for row in csv.DictReader(io.StringIO(show(root, pin, "crates/calc-func/witness-status.tsv")), delimiter="\t"):
        if row["bank"] == "full":
            rows[row["function"]] = row
    return rows


DEFERRAL_TEXT = {
    "external_service": ("Deferred: needs an outside service", "Deferred by policy: the answer needs an outside service that DNA Calc does not run. The catalogue declares this entry deferred (owner {owner})."),
    "python": ("Deferred: needs an outside service", "Deferred by policy: the answer needs Python run by an outside service. The catalogue declares this entry deferred (owner {owner})."),
    "lists_in_cells": ("Deferred: lists in cells", "Deferred: the catalogue declares this a lists-in-cells function (Insider Beta, workbook compatibility version 3), owned by {owner}. DNA Calc does not run it until lists in cells land."),
}


def declared_group(row, spec):
    """The group of a catalogue entry that holds no kernel or reaches its answer through a host,
    read from the entry's own declaration; None for any other entry. The hand-held text in
    non-catalogue.json is used only when it names the same kind."""
    kind, implementation = row["kind"], row["implementation"]

    def pick(group_kind, summary, reason):
        same = spec.get("kind") == group_kind
        return {"kind": group_kind, "summary": spec.get("summary") if same and spec.get("summary") else summary,
                "reason": spec.get("reason") if same and spec.get("reason") else reason}
    if row["availability"] == "absent_on_windows":
        return pick("not_in_excel", "Not in Excel: recorded Windows Excel does not have it",
                    "The catalogue declares this entry absent on Windows: Excel 16.0 build 20527 gives #NAME? for it, the answer a missing name gets, and the kernel returns the same.")
    if implementation["state"] == "deferred":
        summary, reason = DEFERRAL_TEXT[implementation["class"]]
        return pick("deferred", summary, reason.format(owner=implementation["owner"]))
    if kind["type"] == "host_route":
        route = kind["route"]
        if route == "rtd":
            return pick("host", "Implemented; needs a real-time data connector",
                        "The formula layer evaluates RTD over the host's real-time connector (read_topic in calc-fml); the answer comes from a COM server the host starts. The catalogue entry is a host route and declares no kernel (owner " + implementation.get("owner", "none") + ").")
        return pick("host", "Implemented; needs a host fetch route",
                    "The catalogue entry is a host route (" + route + "): the answer is what the host's fetch provider returns for the URL, and the entry gives what Excel gives when the fetch fails.")
    if implementation["state"] == "not_held":
        return pick("host", "Implemented; needs a host add-in route",
                    "The catalogue declares this entry not held (owner " + implementation["owner"] + "); the host that loads code provides the route.")
    return None


def host_evidence(root, pin):
    """Comparisons made through host routes, kept separate from bank and workbook totals."""
    # These qualitative conclusions must be reviewed if their supporting tests or notes change.
    evidence_hashes = {
        # Reviewed at a2dd58f8b: the import comparison now runs under the settings Excel's answers were taken in (en-ZA),
        # and the other changes add tests, read IMAGE's arguments as the worksheet does, and extend the add-ins note.
        "crates/calc-func/tests/import_excel.rs": "cc8a6d52d90892000a338876d13b25aa136db9f2b1d7a84f40546ba4dd9f2571",
        "crates/calc-host/tests/fetch.rs": "bbc343bfc7d0bd2123b17f7629bd25dd9ec8a55f9e8ed49d704341b1cf531f28",
        "crates/calc-func/src/fetch.rs": "c2bc5d5dca7a0d7eaa6f9e87d2d1a74fd230e0bbe686f8f43651d18a9c151ba5",
        "docs/architecture/ONECALC_ADDINS.md": "9d348b087b8a38951ac09b3f7ae2e47a6b572cccb67223174d4e2bfd56000974",
    }
    for path, expected in evidence_hashes.items():
        # A change there is a reason to look again, not to hold back every other function's figures.
        if hashlib.sha256(show(root, pin, path).encode("utf8")).hexdigest() != expected:
            print(f"REVIEW: {path} changed since the host comparison was read; look at host_evidence() again", file=sys.stderr)
    imports = json.loads(show(root, pin, "crates/calc-func/tests/fixtures/import/excel-answers.json"))
    counts = Counter(case["function"] for case in imports["cases"])
    trace = json.loads(show(root, pin, "crates/calc-xll-reference/traces/2026-11-08-x1-call/summary.json"))
    if trace["formula_cases"] != trace["formula_matches_each_host"] or not trace["ordered_callback_sequence_matches"]:
        raise SystemExit("the add-in comparison no longer matches")
    callbacks = Counter()
    for row in trace["callback_return_codes"]:
        callbacks[row["function"]] += row["calls_each_host"]
    file_route = "The answer needs the host's file-read route, provided by DNA Calc desktop; the browser worker has no file route."
    network_route = "The answer needs the host's network route, provided by DNA Calc desktop and the browser worker (subject to browser cross-origin rules)."
    addin_route = "The answer needs the add-in route through the C API of an .xll, provided by OneCalc and DNA Calc desktop on Windows; it is not a worksheet call."
    source_import = "crates/calc-func/tests/fixtures/import/excel-answers.json"
    source_xll = "crates/calc-xll-reference/traces/2026-11-08-x1-call/summary.json"
    source_fetch = "crates/calc-host/tests/fetch.rs"
    records = {}
    for name in ("IMPORTCSV", "IMPORTTEXT"):
        n = counts[name]
        if not n:
            raise SystemExit(f"no recorded import cases for {name}")
        records[name] = dict(state="matches", summary=f"Matches {n} recorded Excel answers",
            detail=f"The DnaCalc import test compares {n} calls with Excel 16.0.20527 on 64-bit Windows. {file_route}", source=source_import)
    for name, number in (("CALL", 150), ("REGISTER.ID", 267)):
        n = callbacks[number]
        if not n:
            raise SystemExit(f"no recorded add-in callbacks for {name}")
        records[name] = dict(state="matches", summary=f"Matches the recorded add-in comparison ({n} callbacks)",
            detail=f"The X1 comparison matched {trace['formula_cases']} formulas and {trace['c_api_calls_each_host']} callbacks overall, including {n} {name} callbacks, against Excel {trace['excel_file_version']} on Windows. {addin_route}", source=source_xll)
    records["RTD"] = dict(state="matches", summary="Matches both recorded typed RTD values",
        detail="In Excel 16.0.20527 on Windows, the typed RTD comparison matched both values and all 6 ordered client calls. Other measured add-in real-time cases had differing client call order. The answer needs the host's real-time connector, provided by OneCalc and DNA Calc desktop on Windows; browsers have no connector.", source="docs/architecture/ONECALC_ADDINS.md")
    records["WEBSERVICE"] = dict(state="differs", summary="Some recorded binary responses differ from Excel",
        detail=f"The local mock tests compare results with Excel 16.0.20527 on 64-bit Windows. Some binary bodies return an error in Excel but text in DNA Calc. {network_route}", source=source_fetch)
    records["IMAGE"] = dict(state="matches", summary="Matches the recorded picture and error cases",
        detail=f"The local mock tests compare picture values and 15 error cases with Excel 16.0.20527 on 64-bit Windows. Excel converts some picture formats when saving; DNA Calc retains the fetched bytes. {network_route}", source=source_fetch)
    return records


def corpus_for(name, rows):
    # The upstream labeller also emits the spelling without the leading underscore.
    keys = (name, "XLFN." + name)
    selected = [rows[k] for k in keys if k in rows]
    if not selected:
        return None
    merged = Counter()
    for row in selected:
        merged.update({k: v for k, v in row.items() if k != "worst_ulp"})
    merged["worst_ulp"] = max(row.get("worst_ulp", 0) for row in selected)
    return dict(merged)

def read_known(root, pin):
    """DnaCalc's own list of what differs, by function: each cause with its decision, its sentence for readers and its
    number of cases. DnaCalc's docs/maintenance/RESULTS.md says how the list is kept."""
    try:
        causes = json.loads(show(root, pin, "crates/calc-func/difference-causes.json"))["causes"]
        rows = csv.DictReader(io.StringIO(show(root, pin, "crates/calc-func/differences.tsv")), delimiter="\t", quoting=csv.QUOTE_NONE)
    except subprocess.CalledProcessError:
        return {}
    causes = {cause["id"]: cause for cause in causes}
    cases, last_bit = Counter(), Counter()
    for row in rows:
        cases[row["function"], row["cause"]] += 1
        last_bit[row["function"], row["cause"]] += row["kind"] == "last-bit"
    known = {}
    for (function, id), count in sorted(cases.items()):
        cause = causes.get(id, {"decision": "new", "reader": "Found recently, and not looked into yet."})
        if cause["decision"] == "recording":
            continue  # the recorded answer was at fault: asked again, Excel agrees
        known.setdefault(function, []).append(dict(cause=id, decision=cause["decision"], reader=cause["reader"], cases=count,
                                                   last_bit=last_bit[function, id] == count))
    return known


def charge_at_fault(counted, root, pin):
    """A workbook cell belongs to the outermost function of its formula. Where DnaCalc's list says that another function is at
    fault, the cell is no difference of this one: `=ROWS(FIELDVALUE(A1,"x"))` says nothing about ROWS."""
    at_fault = {}
    try:
        rows = csv.DictReader(io.StringIO(show(root, pin, "crates/calc-func/differences.tsv")), delimiter="\t", quoting=csv.QUOTE_NONE)
        at_fault = {row["case"]: row["function"] for row in rows if row["source"] == "workbook" and row["cause"] != "new"}
    except subprocess.CalledProcessError:
        pass
    functions = {name: dict(row) for name, row in counted["functions"].items()}
    for label, kind, case in counted.get("differing", []):
        if at_fault.get(case, label) not in (label, "XLFN." + label):
            functions[label][kind] -= 1
            functions[label]["elsewhere"] = functions[label].get("elsewhere", 0) + 1
    return functions


def state_of(name, group, bank, corpus, conflicts, known=()):
    """The plain conclusion for one entry, from its measured counts and DnaCalc's list of known differences.
    A recorded answer that could not be compared is no difference: it is counted and named, and decides nothing."""
    b = bank or {}
    c = corpus or {}
    rows = b.get("rows", 0)
    read = rows
    cells = c.get("cells", 0)
    pending = c.get("pending", 0)
    total = read + cells
    last = b.get("last_bit", 0) + c.get("last_bit", 0)
    larger = b.get("larger_numeric", 0) + c.get("larger_numeric", 0)
    other = b.get("other_mismatch", 0) + c.get("other_mismatch", 0)
    refused = b.get("refused", 0) + c.get("refused", 0)
    unread = b.get("unread", 0)
    excluded = b.get("excluded", 0)
    failed = c.get("failed", 0)
    worst = max(b.get("worst_ulp", 0) if b.get("larger_numeric", 0) == 0 else 0, c.get("worst_ulp", 0))
    sources = " and ".join(x for x in (f"{read:,} in the answer bank" if read else "", f"{cells:,} workbook cells" if cells else "") if x)
    if group["kind"] in ("deferred", "host"):
        return group["kind"], group["summary"], group["reason"]
    if group["kind"] == "not_in_excel":
        return "absent", group["summary"], group["reason"]
    if group["kind"] == "absent":
        return "refuses", group["summary"], group["reason"]
    if total == 0:
        return "unmeasured", "Implemented; no recorded answers are attributed to this entry", group.get("reason") or ""
    if refused == total:
        return "refuses", f"Refuses all {total:,} recorded calls", group.get("reason") or "The catalogue row declines the call as not modelled."
    aside = excluded + pending + unread + c.get("elsewhere", 0)
    wrong = larger + last + other + refused + failed
    compared = total - aside
    skipped = f" {aside:,} more could not be compared." if aside else ""
    if compared == 0:
        return "unmeasured", f"Implemented; none of its {total:,} recorded answers could be compared yet", group.get("reason") or ""
    settled = known and all(cause["decision"] in ("version", "varies") for cause in known)
    if settled:
        return "explained", f"Same as Excel on {compared - wrong:,} of {compared:,} answers compared; the rest are explained", \
            f"Recorded: {sources}.{skipped}"
    if larger or other or refused or failed or any(not cause["last_bit"] for cause in known):
        parts = []
        if larger:
            parts.append(f"{larger:,} differ by more than 16 ULP")
        if last:
            parts.append(f"{last:,} differ by at most 16 ULP")
        if other:
            parts.append(f"{other:,} differ in kind or value")
        if refused:
            parts.append(f"{refused:,} are refused")
        if failed:
            parts.append(f"{failed:,} failed or were missing")
        if not wrong:
            return "differs", f"Matches all {compared:,} recorded answers compared here; other formulas show a known difference", \
                f"Recorded: {sources}.{skipped}"
        detail = f"Of {compared:,} recorded answers compared ({sources}), {wrong:,} do not match: {', '.join(parts)}.{skipped}"
        if conflicts:
            detail += f" Excel's own recorded readings disagree with each other on {conflicts:,} of these inputs."
        if refused == wrong:
            return "differs", f"Refuses {refused:,} of {compared:,} recorded calls; the rest match", detail
        if not larger and not other and not failed and refused:
            return "differs", f"{last:,} last-bit differences and {refused:,} refusals in {compared:,} recorded answers", detail
        return "differs", f"Known differences on {wrong:,} of {compared:,} recorded answers", detail
    if last:
        return "close", f"Close: {last:,} of {compared:,} recorded answers differ in the last bits, worst {worst} ULP", \
            f"Everything else matches ({sources}). Last-bit means a finite number within 16 ULP of Excel's.{skipped}"
    return "matches", f"Matches all {compared:,} recorded answers compared", f"Recorded: {sources}.{skipped}"


def ulps(a, b):
    def ordered(bits):
        n = int(bits, 16)
        return (~n & ((1 << 64) - 1)) if n >> 63 else n | (1 << 63)
    return abs(ordered(a) - ordered(b))


def host_cpu():
    for line in Path("/proc/cpuinfo").read_text().splitlines():
        if line.startswith("model name"):
            return line.split(":", 1)[1].strip()
    return "an unnamed CPU"


def environment_label(env):
    cpu = " ".join(x for x in (env["cpu_vendor"], env["cpu_microarchitecture"]) if x != "not-recorded") or "CPU not recorded"
    bits = "" if env["excel_bitness"] == "not-recorded" else f", {env['excel_bitness']}"
    return f"{env['excel_version']} build {env['excel_build']}", f"{cpu} ({env['platform'].capitalize()}{bits})"


def environment_variants(dumper, state, code, fragments, github, pin):
    """One record per Excel environment with recorded differences, and what our Rust answers there."""
    result = {}
    for path in sorted((REPO / "content/evidence/environments").glob("FUNC.*.json")):
        record = json.loads(path.read_text(encoding="utf8"))
        if not record["differences"]:
            continue
        fid, name = record["function_id"], record["surface_name"]
        environments = {e["env_id"]: e for e in record["environments"]}
        rows = {}
        for difference in record["differences"]:
            inputs = [i["bits"] for i in difference["inputs"]]
            for observation in difference["observations"]:
                rows.setdefault(observation["env_id"], []).append((inputs, observation, difference))
        calls = sorted({" ".join([name] + inputs) for items in rows.values() for inputs, _, _ in items})
        answers = dict(zip(calls, dumper.calls(calls)))
        entry = state[fid]
        first = code["entries"][entry["code"]]["own"][1 if len(code["entries"][entry["code"]]["own"]) > 1 else 0]
        host = host_cpu()
        variants = []
        ranges = {env_id: environment_label(environments[env_id]) for env_id in rows}
        for env_id, items in sorted(rows.items()):
            build, cpu = ranges[env_id]
            others = sorted(ranges[e][0] + ", " + ranges[e][1] for e in rows if e != env_id)
            matched = sum(answers[" ".join([name] + inputs)] == o["result"]["bits"] for inputs, o, _ in items)
            distance = max(ulps(o["result"]["bits"], other["result"]["bits"]) for _, o, d in items for other in d["observations"] if other is not o)
            evidence = {}
            for _, o, d in items:
                source = o["evidence"]
                evidence[source["path"]] = {k: source.get(k) for k in ("repository", "commit", "path")} | {"locator": ",".join(sorted({x["difference_id"] for _, _, x in items})), "note": "not rechecked" if d["recheck"]["status"] == "not-rechecked" else d["recheck"]["status"]}
            reproduced = matched == len(items)
            vendor = environments[env_id]["cpu_vendor"]
            same_vendor = vendor.lower() in host.lower()
            variants.append({
                "kind": "environment",
                "name": f"{name} on Excel {build}, {cpu}",
                "key": {"excel_build_range": build, "cpu": cpu, "env_id": env_id},
                "difference": f"On {len(items)} recorded inputs this environment's answer is {distance} ULP from the answer recorded in {'; '.join(others)}. CPU, Excel build and operating system all differ between the two machines, so the cause is not isolated.",
                "state": ("matches" if reproduced else "differs") if same_vendor else "not-run",
                "state_summary": (f"Run on {host}: gives this answer on {matched} of {len(items)} of these inputs." if same_vendor else
                                  f"Not run on this CPU. On x86_64 the kernel executes the CPU's own x87 instructions, so its answer follows the machine; on {host} it gave this answer on {matched} of {len(items)}."),
                "evaluated_on": host,
                "code": github(first),
                "evidence": list(evidence.values()),
                "error_bound": None,
                "onecalc_udf": None,
            })
        result[fid] = variants
    for fid, variants in SERIES.get("variants", {}).items():
        for variant in variants:
            entry = state[fid]
            own = code["entries"][entry["code"]]["own"]
            result.setdefault(fid, []).append({**variant, "kind": "environment", "code": github(own[0]), "error_bound": None, "onecalc_udf": None})
    return result


def split_pair(name):
    parts = [p.strip(" *") for p in re.split(r"\s*[,،、，;]\s*|\s+و\s*|\s+(?:and|en|und|et|y|e|i|и|ve|và|ja|och|og|in|si|și|és)\s+", name) if p.strip(" *")]
    return parts if len(parts) == 2 else None


def localize(functions):
    """Fills what the harvest holds but the old projection left out: split byte-function pairs,
    and the shared list of the IS family, which the source does not assign name by name."""
    raw = json.loads((DATA / "localization/microsoft-support-function-index.json").read_text(encoding="utf8"))["rows"]
    by_guid = {}
    for row in raw:
        by_guid.setdefault(row["function_article_guid"], []).append(row)
    for f in functions.values():
        info = f.get("localization") or {}
        rows = by_guid.get(info.get("function_article_guid"), [])
        if info.get("status") == "combined_row" and not f["localized_names"]:
            english = next((split_pair(r["localized_name"]) for r in rows if r["locale_tag"] == "en-US"), None)
            if not english or f["surface_name"] not in english:
                continue
            at = english.index(f["surface_name"])
            names = []
            for row in rows:
                pair = split_pair(row["localized_name"])
                if pair:
                    names.append({"locale": row["locale_tag"], "name": pair[at]})
            f["localized_names"] = names
            info["resolved_name_count"] = len(names)
            info["status"] = "split_combined_row"
        if info.get("status") == "unresolved_shared_guid":
            family = {}
            for row in rows:
                family.setdefault(row["locale_tag"], []).append(row["localized_name"].rstrip(" *"))
            f["localized_family_names"] = [{"locale": k, "names": v} for k, v in sorted(family.items())]


def signature_of(target, previous):
    described = {p["name"]: p.get("description") for p in ((previous or {}).get("parameters") or [])}
    return {
        "display": target["display"],
        "trailing_repeats": any(p["repeats"] for p in target["parameters"]),
        "parameters": [{"name": p["name"], "optional": p["optional"], "repeats": p["repeats"],
                        "description": described.get(p["name"])} for p in target["parameters"]],
    }


def parse_signature(display):
    inner = display[display.index("(") + 1:display.rindex(")")]
    names = [p.strip() for p in inner.split(",") if p.strip()]
    repeats = bool(names) and names[-1] in ("...", "…")
    if repeats:
        names = names[:-1]
    parameters = []
    for index, name in enumerate(names):
        optional = name.startswith("[")
        parameters.append({"name": name.strip("[] "), "optional": optional,
                           "repeats": repeats and index == len(names) - 1, "description": None})
    return {"display": display, "trailing_repeats": repeats, "parameters": parameters}


def blank_entry(name, spec):
    fid = f"FUNC.{name}"
    return {
        "function_id": fid, "surface_name": name, "published_row_id": fid, "entry_kind": "built_in_function",
        "category": spec["category"], "admission": {"label": "", "reason": None},
        "metadata_status": "added_from_catalogue_or_public_source", "xlcall": None,
        "arity": {"min": None, "max": None}, "classification": {}, "axes": None, "axis_provenance": {},
        "signature": None, "signature_placeholder": False,
        "descriptions": {"short": spec["short"], "short_source": "dna-calc-own", "long": None},
        "docs": {"microsoft_url": spec.get("source"), "english_description": None} if spec.get("source") else None,
        "localized_names": [], "localization": None, "artifacts": None, "version_marker": None,
        "special_interface_kind": None, "admission_interface_kind": None, "registry_backed": False,
        "vintage": {},
    }


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dnacalc", required=True)
    parser.add_argument("--pin")
    parser.add_argument("--corpus-run")
    parser.add_argument("--bank-trace", help="full judge trace JSONL, for measured mismatch categories")
    parser.add_argument("--stragglers", help="TSV of functions above 256 ULP and their investigation notes")
    args = parser.parse_args()
    root = Path(args.dnacalc).resolve()
    pin_path = OUT / "pin.json"
    pin = args.pin or json.loads(pin_path.read_text())["commit"]
    if git(root, "rev-parse", "HEAD") != pin or git(root, "status", "--porcelain", "--", "crates", "docs"):
        raise SystemExit(f"{root} must be a clean checkout of the pin {pin}")

    dumper = Dumper(root)
    everything = dumper.catalogue()
    # Entries that hold a kernel (the add-in's excepted) carry code; the rest are declarations.
    dump = [t for t in everything if t["implementation"]["state"] == "held" and t["kind"]["type"] in ("worksheet", "operator", "host_route")]
    declared = [t for t in everything if t not in dump]
    by_call = {t["spelling"]: t for t in dump if t["notation"] == "call"}
    by_operator = {(t["spelling"], t["notation"]): t for t in dump if t["notation"] != "call"}
    # Declarations by the name a workbook uses: an add-in entry by its export name.
    by_declared = {(t["kind"]["export"] if t["kind"]["type"] == "addin" else t["spelling"]): t
                   for t in declared if t["notation"] == "call" and t["kind"]["type"] != "binding"}
    index = rustindex.Index(root / "crates/calc-func/src")
    formula_index = rustindex.Index(root / "crates/calc-fml/src", "crates/calc-fml/src/")
    formula_roots = {name: spec["code"] for name, spec in SERIES["entries"].items() if spec.get("code")}
    code = extract_code(index, root, dump, formula_index, formula_roots)

    problems = json.loads(show(root, pin, "docs/generated/problem-functions.json"))
    bank = read_bank(root, pin)
    tally_path = OUT / "corpus-tally.json"
    if args.corpus_run:
        require_corpus_revision(args.corpus_run, pin, root)
        counted = corpus_tally.tally(args.corpus_run)
        counted["commit"] = pin
        write_json(tally_path, counted)
    counted = json.loads(tally_path.read_text())
    if counted["commit"] != pin:
        raise SystemExit("the corpus tally names another commit; run with --corpus-run")
    failing = {r["function"]: r for r in problems["functions"]}
    corpus_rows = charge_at_fault(counted, root, pin)
    host_records = host_evidence(root, pin)
    known = read_known(root, pin)
    for name, row in failing.items():
        c = corpus_rows.get(name, {})
        if (row["corpus"]["larger_numeric"], row["corpus"]["last_bit"], row["corpus"]["other_mismatch"]) != \
                (c.get("larger_numeric", 0), c.get("last_bit", 0), c.get("other_mismatch", 0)):
            # The problem list is generated at some earlier corpus run; the tally was counted at
            # this pin from the run named on the command line, and is the count of record.
            print(f"note: problem-functions.json lists corpus mismatches for {name} that differ from the corpus run at the pin; using the corpus run", file=sys.stderr)
    # The detailed report can predate witness-status.tsv. Preserve a measured breakdown
    # keyed by the exact status content instead of estimating categories from old counts.
    breakdown_path = OUT / "bank-breakdown.json"
    status_hash = hashlib.sha256(show(root, pin, "crates/calc-func/witness-status.tsv").encode()).hexdigest()
    if args.bank_trace:
        measured_detail = dumper.bank_mismatches(args.bank_trace)
        write_json(breakdown_path, dict(status_sha256=status_hash, functions=measured_detail))
    elif breakdown_path.exists() and json.loads(breakdown_path.read_text()).get("status_sha256") == status_hash:
        measured_detail = json.loads(breakdown_path.read_text())["functions"]
    else:
        measured_detail = None
    stragglers = []
    prior_state = OUT / "state.json"
    if not args.stragglers and prior_state.exists():
        prior = json.loads(prior_state.read_text())
        if prior.get("commit") == pin:
            stragglers = prior.get("stragglers", [])
    if args.stragglers:
        with open(args.stragglers, newline="", encoding="utf8") as source:
            stragglers = list(csv.DictReader(source, delimiter="\t"))
        for item in stragglers:
            row = bank[item["function"]]
            if int(item["worst_ulp"]) != int(row["worst_ulp"]) or int(item["rows_open"]) != int(row["rows"]) - int(row["matched"]):
                raise SystemExit(f"straggler does not match bank: {item['function']}")
        expected = {name for name, row in bank.items() if row["worst_ulp"] != "-" and int(row["worst_ulp"]) > 256}
        if {item["function"] for item in stragglers} != expected:
            raise SystemExit("straggler list does not cover the functions above 256 ULP")
    measured_bank = {}
    for name, row in bank.items():
        detail = failing.get(name, {"bank": {}})["bank"]
        merged = {k: detail.get(k, 0) for k in ("larger_numeric", "last_bit", "other_mismatch", "refused", "unread")}
        rows, matched = int(row["rows"]), int(row["matched"])
        if measured_detail is not None:
            detail = measured_detail.get(name, {})
            merged = {k: detail.get(k, 0) for k in ("larger_numeric", "last_bit", "other_mismatch", "refused", "excluded")}
            merged["unread"] = rows - detail.get("trace_rows", 0)
            # The judge leaves some excluded rows out of its trace (four of POISSON.DIST); the table counts them.
            if merged["excluded"] + merged["unread"] == int(row.get("excluded", 0)):
                merged["excluded"], merged["unread"] = merged["excluded"] + merged["unread"], 0
            if merged["excluded"] != int(row.get("excluded", 0)):
                raise SystemExit(f"excluded rows do not reconcile for {name}")
            if merged["unread"] < 0 or detail.get("matched", 0) != matched:
                raise SystemExit(f"trace counts do not match status for {name}")
        if measured_detail is None and rows - matched != sum(merged.values()):
            raise SystemExit(f"bank details for {name} differ from status; supply --bank-trace")
        if rows - matched != sum(merged.values()):
            raise SystemExit(f"bank counts do not reconcile for {name}")
        ulp = 0 if row["worst_ulp"] == "-" else int(row["worst_ulp"])
        measured_bank[name] = dict(rows=rows, matched=matched, worst_ulp=ulp, excel_builds=row["excel_builds"].split(","), **merged)
    conflicts = Counter(r["function"] for r in csv.DictReader(
        io.StringIO(show(root, pin, "crates/calc-func/witness-differences.tsv")), delimiter="\t"))

    functions = {}
    for path in sorted((DATA / "functions").glob("FUNC.*.json")):
        f = json.loads(path.read_text(encoding="utf8"))
        functions[f["function_id"]] = f
    for name, spec in SERIES["added"].items():
        functions.setdefault(f"FUNC.{name}", blank_entry(name, spec))
    localize(functions)
    descriptions_path = REPO / "content/descriptions/dna-calc-own.json"
    descriptions = json.loads(descriptions_path.read_text(encoding="utf8"))
    for name, spec in SERIES["added"].items():
        fid = f"FUNC.{name}"
        descriptions["descriptions"].setdefault(fid, spec["short"])
        reference = REPO / f"content/reference/{fid}.json"
        if not reference.exists():
            try_it = {"formula": spec["try_it"]}
            if spec.get("kind"):
                try_it.update(preview_status="worksheet-error", note="The OneCalc preview has no answer for this function: see the state above.")
            write_json(reference, {"schema": "efh.reference/v1", "function_id": fid, "try_it": try_it,
                                   "versions": [], "implementations": [], "variants": []})
    descriptions["descriptions"] = dict(sorted(descriptions["descriptions"].items()))
    write_json(descriptions_path, descriptions)

    state = {}
    counts = Counter({label: 0 for label in STATE_LABELS})
    for fid, f in sorted(functions.items()):
        name = f["surface_name"]
        spec = {**SERIES["entries"].get(name, {}), **SERIES["added"].get(name, {})}
        target = None
        if f["entry_kind"] == "built_in_operator":
            key = OPERATORS.get(name)
            target = by_operator.get(key) if key else None
            corpus = None
            if key and key[1] == "infix":
                merged = Counter()
                for label in (f"Infix {key[0]}", key[0]):
                    merged.update(corpus_rows.get(label, {}))
                worst = max((corpus_rows.get(l, {}).get("worst_ulp", 0) for l in (f"Infix {key[0]}", key[0])), default=0)
                corpus = dict(merged, worst_ulp=worst) if merged else None
            else:
                # Prefix, postfix and reference operators: uses read from the parsed formulas.
                corpus = counted.get("operators", {}).get(name)
            group = {"kind": "implemented"}
            code_key = f"{key[0]} {key[1]}" if key else None
            if not target:
                group = {"kind": "formula-layer", "reason": spec.get("reason") or "Written in the formula language itself and handled by the formula layer, not by a catalogue row."}
                code_key = name if name in code["entries"] else None
            measured = None
        else:
            target = by_call.get(name) or by_declared.get(name)
            corpus = corpus_for(name, corpus_rows)
            measured = measured_bank.get(name)
            code_key = name if name in code["entries"] else None
            # A catalogue row at the pin always wins, so a function that lands changes state alone.
            # Its own declaration (deferred, not held, host route) decides those states.
            group = declared_group(target, spec) if target else None
            if group:
                pass
            elif target:
                group = {"kind": "implemented", "reason": spec.get("reason")}
            elif spec.get("kind"):
                group = {"kind": spec["kind"], "summary": spec.get("summary"), "reason": spec.get("reason")}
            else:
                raise SystemExit(f"{name}: neither in the catalogue nor listed in non-catalogue.json")
        evidence = host_records.get(name)
        if evidence:
            label, summary, detail = evidence["state"], evidence["summary"], evidence["detail"]
        else:
            label, summary, detail = state_of(name, group, measured, corpus, conflicts.get(name, 0), known.get(name, []))
        counts[label] += 1
        if spec.get("note"):
            detail = f"{detail} {spec['note']}".strip()
        state[fid] = dict(state=label, state_label=STATE_LABELS[label], summary=summary, detail=detail,
                          bank=measured, corpus=corpus, host_evidence=evidence, in_catalogue=bool(target), code=code_key,
                          known=known.get(name, []))
        # Signature, arity and admission come from the commit, never from an older registry.
        if target:
            f["signature"] = signature_of(target, f.get("signature"))
            f["arity"] = {"min": target["min"], "max": target["max"]}
        elif spec.get("signature"):
            f["signature"] = parse_signature(spec["signature"])
            required = sum(1 for p in f["signature"]["parameters"] if not p["optional"])
            f["arity"] = {"min": required, "max": spec.get("max_arity", len(f["signature"]["parameters"]))}
        if spec.get("operator_signature"):
            f["signature"] = {"display": spec["operator_signature"], "trailing_repeats": False, "parameters": (f.get("signature") or {}).get("parameters") or []}
        f["signature_placeholder"] = False
        f["registry_backed"] = bool(target)
        f["admission"] = {
            "label": {"matches": "implemented", "close": "implemented", "explained": "implemented", "differs": "implemented", "unmeasured": "implemented",
                      "refuses": "not_modelled" if target else "not_implemented"}.get(label, group["kind"]),
            "reason": group.get("reason") if label in ("refuses", "deferred", "host", "absent") else None,
        }
        if group["kind"] == "not_in_excel":
            f["admission"]["label"] = "absent"
        if group["kind"] == "formula-layer":
            f["admission"]["label"] = "formula_layer"
        f.pop("oxfunc_tree_clean", None)
        vintage = f.get("vintage") or {}
        vintage.pop("oxfunc_tree_clean", None)
        source = f"calcfunc-catalogue:{pin[:12]}"
        for field in ("arity", "signature", "signature_placeholder", "admission", "registry_backed"):
            vintage[field] = source
        f["vintage"] = dict(sorted(vintage.items()))
        write_json(DATA / "functions" / f"{fid}.json", f)

    missing = [fid for fid, f in functions.items() if not (f.get("signature") or {}).get("display")]
    if missing:
        raise SystemExit(f"entries without a signature: {missing}")

    index_doc = json.loads((DATA / "index.json").read_text(encoding="utf8"))
    rows = {r["function_id"]: r for r in index_doc["rows"]}
    for fid, f in functions.items():
        rows[fid] = {"function_id": fid, "surface_name": f["surface_name"], "entry_kind": f["entry_kind"],
                     "category": f["category"], "admission": f["admission"]["label"]}
    index_doc["rows"] = [rows[k] for k in sorted(rows)]
    c = index_doc["counts"]
    c.update(total_entries=len(rows), added_entries=len(SERIES["added"]),
             functions=sum(f["entry_kind"] == "built_in_function" for f in functions.values()),
             registry_backed=sum(bool(f["registry_backed"]) for f in functions.values()),
             export_only=sum(not f["registry_backed"] for f in functions.values()),
             deferred=0, placeholder_signatures=0)
    provenance = index_doc["provenance"]
    provenance.pop("oxfunc_tree_clean", None)
    provenance["calcfunc_commit"] = pin
    index_doc["vintage_states"] = {k: {x: y for x, y in v.items()} for k, v in index_doc["vintage_states"].items()}
    write_json(DATA / "index.json", index_doc)

    fragments = code.pop("fragments")
    github = lambda key: f"{GITHUB}/blob/{pin}/{fragments[key]['file']}#L{fragments[key]['start_line']}-L{fragments[key]['end_line']}"
    write_json(OUT / "variants.json", environment_variants(dumper, state, code, fragments, github, pin))
    report_commit = git(root, "log", "-1", "--format=%H", pin, "--", "docs/generated/problem-functions.json")
    # Processor-dependent functions are judged on their reference machine, perhaps at a later commit.
    status_revisions = Counter(row["calc_func_commit"] for row in bank.values())
    main_revision = status_revisions.most_common(1)[0][0]
    if any("+" in revision or git(root, "diff", "--stat", main_revision, revision, "--", "crates/calc-func/src") != ""
           for revision in status_revisions):
        raise SystemExit("full bank status must name committed revisions with the same calculation code")
    measured_revision = git(root, "rev-parse", main_revision)
    unchanged = git(root, "diff", "--stat", measured_revision, pin, "--", "crates/calc-func/src") == ""
    bank_counts = {kind: sum(row.get(kind, 0) for row in measured_bank.values())
                   for kind in ("last_bit", "larger_numeric", "other_mismatch", "refused", "unread", "excluded")}
    bank_rows = sum(row["rows"] for row in measured_bank.values())
    bank_matched = sum(row["matched"] for row in measured_bank.values())
    bank_summary = dict(rows=bank_rows, matched=bank_matched, failed=bank_rows-bank_matched,
                        counts=bank_counts, pass_rate=bank_matched/bank_rows if bank_rows else 0)
    corpus_summary = dict(formula_cells=counted["totals"]["formula_cells"],
                          matched=counted["totals"]["pass"], inclusive_failed=counted["totals"]["fail"],
                          pass_rate=counted["totals"]["pass_rate"])
    write_json(OUT / "code.json", dict(commit=pin, repository=GITHUB, entries=code["entries"]))
    write_json(OUT / "fragments.json", fragments)
    write_json(OUT / "state.json", dict(commit=pin, counts=dict(sorted(counts.items())), functions=state, stragglers=stragglers))
    write_json(pin_path, dict(
        repository=GITHUB, commit=pin, commit_date=git(root, "show", "-s", "--format=%cs", pin),
        measured_application_revision=measured_revision,
        report_commit=report_commit, calc_func_unchanged_since_report=unchanged,
        answer_bank=bank_summary, corpus=corpus_summary, rule=problems["rule"],
        sources={p: hashlib.sha256(show(root, pin, p).encode("utf8")).hexdigest()
                 for p in ("docs/generated/problem-functions.json", "docs/generated/numeric-fingerprints.json",
                           "crates/calc-func/witness-status.tsv", "crates/calc-func/witness-differences.tsv",
                           "crates/calc-fml/src/eval/builtins.rs")},
    ))
    print(json.dumps(dict(counts=dict(counts), entries=len(rows), catalogue=len(dump), declared=len(declared),
                          fragments=len(fragments), code_bytes=sum(len(v["text"]) for v in fragments.values())), indent=1))


if __name__ == "__main__":
    main()
