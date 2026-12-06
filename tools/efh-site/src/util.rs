use serde_json::Value;
use std::path::{Component, Path, PathBuf};

pub const RECONCILIATION: &str = "554 entries = 531 functions + 23 operators = 534 published Excel rows + 7 split byte-variant rows + 13 added functions";
pub const ENTRIES: usize = 554;
pub const FUNCTIONS: usize = 531;
pub const PUBLISHED_ROWS_AND_ADDED: usize = 547;
pub const SOURCE: &str = "https://github.com/DnaCalc/ExcelFunctionsHandbook";

/// The retired project's name stays in source records; readers see what it was.
pub fn reader_words(text: &str) -> String {
    text.replace(
        "crates/oxfunc_core/src/functions/",
        "earlier-implementation/",
    )
    .replace("crates/oxfunc_core/", "earlier-implementation/")
    .replace("oxfunc_core", "the earlier implementation")
    .replace("crates/oxfunc_", "earlier-implementation/")
    .replace("oxfunc_", "earlier_")
    .replace("the OxFunc project", "an earlier DNA Calc project")
    .replace("The reference engine", "The earlier implementation")
    .replace("the reference engine", "the earlier implementation")
    .replace("OxFunc-Evidence", "CalcFunc-Evidence")
    .replace("OxFunc's", "the earlier implementation's")
    .replace("OxFunc", "the earlier implementation")
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
/// Percent-encodes UTF-8 bytes for a URL fragment value: only the unreserved characters
/// `A-Z a-z 0-9 - _ . ~` stay literal; every other byte becomes `%XX` in uppercase hex.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out += &format!("%{byte:02X}");
        }
    }
    out
}
pub fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
pub fn read(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}
pub fn json(p: &Path) -> Result<Value, String> {
    serde_json::from_str(&read(p)?).map_err(|e| format!("{}: {e}", p.display()))
}
pub fn write(root: &Path, path: &str, text: &str) -> Result<(), String> {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
}
pub fn files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_symlink() {
            return Err(format!("symlink input: {}", entry.path().display()));
        }
        if entry.path().is_dir() {
            paths.extend(files(&entry.path())?);
        } else {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}
pub fn normalize(p: &Path) -> Option<PathBuf> {
    let mut result = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(x) => result.push(x),
            Component::ParentDir => {
                if !result.pop() {
                    return None;
                }
            }
            Component::CurDir => (),
            _ => return None,
        }
    }
    Some(result)
}
pub fn relative(from: &str, to: &str) -> String {
    let a: Vec<_> = from.split('/').collect();
    let b: Vec<_> = to.split('/').collect();
    let dirs = &a[..a.len() - 1];
    let common = dirs.iter().zip(&b).take_while(|(x, y)| x == y).count();
    format!(
        "{}{}",
        "../".repeat(dirs.len() - common),
        b[common..].join("/")
    )
}
pub fn slug(text: &str) -> String {
    text.chars()
        .filter_map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                Some(c.to_ascii_lowercase())
            } else if c.is_whitespace() {
                Some('-')
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn percent_encoding_keeps_only_unreserved_characters_literal() {
        assert_eq!(percent_encode("=ROUND(-7.25,1)"), "%3DROUND%28-7.25%2C1%29");
        assert_eq!(percent_encode("NORM.S.INV"), "NORM.S.INV");
        assert_eq!(percent_encode("a-z_A-Z.0~9"), "a-z_A-Z.0~9");
        assert_eq!(
            percent_encode("=A1+1&\"x\"#\n"),
            "%3DA1%2B1%26%22x%22%23%0A"
        );
        assert_eq!(percent_encode("a b/c?d%"), "a%20b%2Fc%3Fd%25");
        // UTF-8 bytes, not code points: é is C3 A9, the euro sign E2 82 AC.
        assert_eq!(
            percent_encode("=LEN(\"é€\")"),
            "%3DLEN%28%22%C3%A9%E2%82%AC%22%29"
        );
    }
}
