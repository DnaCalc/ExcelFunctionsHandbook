//! The page on formulas that hang or crash Excel, and what the function pages say of them. The cases come from
//! `data/excel-hangs.json` (tools/efh-calcfunc/excel_hangs.py), the text around them from `content/excel-hangs/`.
use crate::util::{esc, json, relative, s};
use serde_json::{json, Value};
use std::path::Path;

pub const DEST: &str = "excel-hangs/index.html";
pub const SOURCE: &str = "content/excel-hangs/EXCEL-HANGS.md";
pub const TITLE: &str = "Formulas that hang or crash Excel";

/// What happens, as a heading, an entry of the table and the words of a function page.
const OUTCOMES: [(&str, &str, &str, &str); 6] = [
    ("excel-ended", "Excel crashes", "Crash", "Can crash Excel."),
    ("no-answer", "Excel gives no answer", "No answer", "Can keep Excel busy without an answer."),
    ("slow", "Excel takes very long", "Very slow", "Can take Excel very long."),
    ("program-only", "A program got no answer", "No answer to a program", "Gave our programs no answer in time."),
    ("quick-when-repeated", "Quick when asked again", "Quick later", "Once took Excel long, but was quick when asked again."),
    ("not-a-hang", "It only looks like a hang", "Not a hang", "Can look like a hang."),
];

pub fn load(repo: &Path) -> Result<Vec<Value>, String> {
    let list = json(&repo.join("data/excel-hangs.json"))?;
    let cases = list["cases"].as_array().ok_or("excel-hangs.json: cases")?.clone();
    for case in &cases {
        let known = OUTCOMES.iter().any(|(outcome, ..)| case["outcome"] == *outcome);
        if !known || s(&case["pattern"]).is_empty() || s(&case["title"]).is_empty() || case["readings"].as_array().is_none_or(Vec::is_empty) {
            return Err(format!("excel-hangs.json: {} is incomplete", case["id"]));
        }
        if case["outcome"] == "excel-ended" && !case["formula"].is_null() {
            return Err(format!("excel-hangs.json: {} gives the formula of a crash", case["id"]));
        }
    }
    Ok(cases)
}

/// A case's heading. No answer to a program doesn't show a hang: Excel may be waiting at a message box. Typing the
/// formula into a plain Excel shows it, and for a slow one so does an answer that took seconds.
fn outcome(case: &Value) -> &str {
    let shown = |by: &dyn Fn(&Value) -> bool| case["readings"].as_array().into_iter().flatten().any(by);
    let typed = |reading: &Value| s(&reading["how"]).contains("plain Excel") && reading["outcome"] != "answered";
    let measured = |reading: &Value| reading["seconds"].as_f64().is_some_and(|seconds| seconds > 5.0);
    match s(&case["outcome"]) {
        "no-answer" if !shown(&typed) => "program-only",
        "slow" if !shown(&measured) => "program-only",
        own => own,
    }
}

fn texts(value: &Value) -> Vec<&str> {
    value.as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

/// A cell's content as a person would type it.
fn typed(form: &str) -> String {
    if let Some(bits) = form.strip_prefix("0x").and_then(|hex| u64::from_str_radix(hex, 16).ok()) {
        let number = f64::from_bits(bits);
        return if number != 0.0 && !(1e-5..1e15).contains(&number.abs()) {
            format!("{number:E}").replace('E', "E+").replace("E+-", "E-")
        } else {
            number.to_string()
        };
    }
    form.strip_prefix("text:").unwrap_or(form).to_owned()
}

fn cells(case: &Value) -> String {
    let Some(cells) = case["cells"].as_object().filter(|cells| !cells.is_empty()) else {
        return String::new();
    };
    let place = |at: &str| {
        let letters = at.trim_end_matches(|c: char| c.is_ascii_digit());
        (letters.to_owned(), at[letters.len()..].parse::<u32>().unwrap_or(0))
    };
    let mut all: Vec<_> = cells.iter().map(|(at, form)| (place(at), at, typed(s(form)))).collect();
    all.sort();
    let list: Vec<String> = all.iter().map(|(_, at, form)| format!("{at} {form}")).collect();
    let list = esc(&list.join(", "));
    if all.len() > 6 {
        format!("<details><summary>The cells</summary><p>{list}</p></details>")
    } else {
        format!("<p>With {list}.</p>")
    }
}

fn reading(reading: &Value) -> String {
    let what = match (s(&reading["outcome"]), reading["limit_seconds"].as_f64()) {
        ("answered", _) if reading["seconds"].is_null() => "answered".to_owned(),
        ("answered", _) => {
            let seconds = reading["seconds"].as_f64().unwrap_or_default();
            if seconds < 0.1 { "answered at once".to_owned() } else { format!("answered in {} s", (seconds * 10.0).round() / 10.0) }
        }
        ("excel-ended", _) => "Excel ended".to_owned(),
        ("not-calculated", _) => "given up, not calculated".to_owned(),
        (_, Some(limit)) => format!("no answer in {limit} s"),
        _ => "no answer".to_owned(),
    };
    let note = reading["note"].as_str().map_or(String::new(), |note| format!(": {note}"));
    format!("<li>{}, Excel {}, asked by {}: {}{}</li>", s(&reading["date"]), esc(s(&reading["excel"])), esc(s(&reading["how"])), what, esc(&note))
}

fn function_links(case: &Value, from: &str) -> String {
    let links = texts(&case["functions"]).into_iter().map(|name| {
        format!("<a href=\"{}\">{name}</a>", esc(&relative(from, &format!("functions/{name}.html"))))
    });
    links.collect::<Vec<_>>().join(", ")
}

/// The page: `prose`, a table of all cases and a section for each.
pub fn page(cases: &[Value], prose: &str) -> String {
    let mut html = format!("<p class=\"eyebrow\">From the measurement record</p><h1>{TITLE}</h1><article>{prose}</article><h2 id=\"cases\">All cases</h2><div class=\"table-scroll\"><table><thead><tr><th>Function</th><th>What sets it off</th><th>Outcome</th><th>How sure</th></tr></thead><tbody>");
    for (kind, _, label, _) in OUTCOMES {
        for case in cases.iter().filter(|case| outcome(case) == kind) {
            html += &format!(
                "<tr><td>{}</td><td><a href=\"#{}\">{}</a></td><td>{label}</td><td>{}</td></tr>",
                esc(&texts(&case["functions"]).join(", ")), s(&case["id"]), esc(&first_up(s(&case["title"]))), status(case)
            );
        }
    }
    html += "</tbody></table></div>";
    for (kind, heading, ..) in OUTCOMES {
        let mine: Vec<_> = cases.iter().filter(|case| outcome(case) == kind).collect();
        if mine.is_empty() {
            continue;
        }
        html += &format!("<h2 id=\"{kind}\">{heading}</h2>");
        for case in mine {
            html += &section(case);
        }
    }
    html + "<p class=\"small\"><a href=\"../api/excel-hangs.json\">The same cases as JSON</a></p>"
}

fn first_up(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

fn status(case: &Value) -> &'static str {
    if case["status"] == "repeated" { "Repeated" } else { "Preliminary" }
}

fn section(case: &Value) -> String {
    let mut html = format!(
        "<section class=\"note\" aria-labelledby=\"{id}\"><h3 id=\"{id}\">{}: {}</h3><p class=\"small\">{} · {}</p>",
        esc(&texts(&case["functions"]).join(", ")), esc(s(&case["title"])), status(case), function_links(case, DEST), id = s(&case["id"])
    );
    if let Some(formula) = case["formula"].as_str() {
        html += &format!("<pre><code>{}</code></pre>{}", esc(formula), cells(case));
    }
    html += &format!("<p>{}</p>", esc(s(&case["pattern"])));
    let nearby = texts(&case["answers_nearby"]);
    if !nearby.is_empty() {
        html += "<p>Excel does answer:</p><ul>";
        for one in nearby {
            html += &format!("<li>{}</li>", esc(one));
        }
        html += "</ul>";
    }
    if let Some(cause) = case["likely_cause"].as_str() {
        html += &format!("<p><strong>Likely cause.</strong> {}</p>", esc(cause));
    }
    html += &format!("<p><strong>To avoid it.</strong> {}</p><details><summary>When and how Excel was asked</summary><ul>", esc(s(&case["avoid"])));
    html.extend(case["readings"].as_array().into_iter().flatten().map(reading));
    html + "</ul></details></section>"
}

/// What a function's page says about the cases it is in.
pub fn of_function(cases: &[Value], name: &str, dest: &str) -> String {
    let mine = cases.iter().filter(|case| texts(&case["functions"]).contains(&name));
    mine.map(|case| {
        let words = OUTCOMES.iter().find(|(kind, ..)| outcome(case) == *kind).map_or("", |outcome| outcome.3);
        // A plain Excel, or a second asking, has not shown these to fail.
        let words = if case["outcome"] == "excel-ended" && case["status"] != "repeated" { "Crashed Excel in some of our runs." } else { words };
        let sure = if outcome(case) == "program-only" {
            " We have not typed it into a plain Excel yet, so our test setup may be the cause."
        } else if status(case) == "Repeated" { "" } else { " Seen only once or in passing, or not confirmed in a plain Excel, so our test setup may be the cause." };
        format!(
            "<section class=\"note\"><h3>{words}</h3><p>{} {}{sure} <a href=\"{}#{}\">The full record</a></p></section>",
            esc(s(&case["pattern"])), esc(s(&case["avoid"])), esc(&relative(dest, DEST)), s(&case["id"])
        )
    })
    .collect()
}

/// The list as the site serves it.
pub fn api(cases: &[Value]) -> Value {
    json!({"schema": "efh.excel-hangs-api/v1", "url": "https://handbook.dnacalc.com/excel-hangs/index.html", "cases": cases})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_is_described_without_its_formula() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cases = load(&repo).unwrap();
        let html = page(&cases, "");
        for case in &cases {
            assert!(html.contains(&format!("id=\"{}\"", s(&case["id"]))));
            assert!(case["outcome"] != "excel-ended" || case["formula"].is_null() && case["cells"].is_null());
        }
        assert!(of_function(&cases, "PIVOTBY", "functions/PIVOTBY.html").contains("Can crash Excel."));
        assert!(of_function(&cases, "UNIQUE", "functions/UNIQUE.html").contains("Crashed Excel in some of our runs."));
        assert!(of_function(&cases, "GAMMA.DIST", "functions/GAMMA.DIST.html").contains("Can keep Excel busy"));
        assert!(of_function(&cases, "RANDARRAY", "functions/RANDARRAY.html").contains("Can look like a hang."));
        assert!(of_function(&cases, "VDB", "functions/VDB.html").contains("our test setup may be the cause"));
        assert!(of_function(&cases, "HYPGEOM.DIST", "functions/HYPGEOM.DIST.html").contains("Can take Excel very long."));
        assert!(of_function(&cases, "SUM", "functions/SUM.html").is_empty());
    }

    #[test]
    fn a_cell_is_shown_as_typed() {
        assert_eq!(typed("0x4000000000000000"), "2");
        assert_eq!(typed("0x7fefffffffffffff"), "1.7976931348623157E+308");
        assert_eq!(typed("=ROUND(1,2)"), "=ROUND(1,2)");
    }
}
