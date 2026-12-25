//! The page on the x87, `content/x87/X87.md`, with its box to try a number. The counts for Intel
//! come from the library's README, so that they stand in one place.
use crate::util::read;
use std::path::Path;

pub const DEST: &str = "x87/index.html";
pub const SOURCE: &str = "content/x87/X87.md";
pub const TITLE: &str = "The x87: where Intel and AMD differ";
pub const JS: &str = include_str!("x87.js");
pub const WASM: &str = "libraries/x87-models/web/x87_models.wasm";

/// The page's Markdown with the counts in place.
pub fn markdown(repo: &Path) -> Result<String, String> {
    let readme = read(&repo.join("libraries/x87-models/README.md"))?.replace("\r\n", "\n");
    let counts = readme
        .split_once("<!-- counts -->\n")
        .and_then(|(_, rest)| rest.split_once("<!-- end of counts -->"))
        .ok_or("x87-models/README.md: the counts are not marked")?
        .0;
    Ok(read(&repo.join(SOURCE))?.replace("\r\n", "\n").replace("[[intel counts]]\n", counts))
}

pub fn page(prose: &str) -> String {
    format!(
        "<p class=\"eyebrow\">An addendum to the Handbook</p><h1>{TITLE}</h1><article>{}</article><script src=\"../assets/x87.js\" defer></script>",
        prose.replace("<p>[[try it]]</p>", TRY_IT)
    )
}

const TRY_IT: &str = r#"<form class="try-it" data-x87><label for="x87-instruction">Calculate</label><select id="x87-instruction" name="instruction"><option value="ln">ln x, with FYL2X</option><option value="fyl2x">y · log2(x), with FYL2X</option><option value="f2xm1">2^x − 1, with F2XM1</option><option value="fpatan">the arctangent of y / x, with FPATAN</option><option value="fptan">tan x, with FPTAN</option></select><div data-y hidden><label for="x87-y">y</label><input id="x87-y" name="y" value="1" inputmode="decimal" autocomplete="off" spellcheck="false"></div><label for="x87-x">x</label><input id="x87-x" name="x" value="121.78" inputmode="decimal" autocomplete="off" spellcheck="false"><button type="submit" disabled>Compare</button><p class="small">Try: <button type="button" data-example="ln 121.78">ln 121.78</button> <button type="button" data-example="ln 100">ln 100</button> <button type="button" data-example="fptan 1E+15">tan 1E+15</button></p><div class="table-scroll"><table hidden><thead><tr><th>As</th><th>The 80-bit answer, to 21 digits</th><th>Stored in a cell, to 17 digits</th></tr></thead><tbody></tbody></table></div><output role="status" aria-live="polite"></output><p class="small">Runs the library described below in your browser, whatever processor you have. Numbers are read as a cell holds them, and answers are rounded to nearest.</p><noscript><p>Enable JavaScript to try a number. The page is readable without it.</p></noscript></form>"#;
