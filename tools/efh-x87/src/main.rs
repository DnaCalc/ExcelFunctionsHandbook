//! Copies DnaCalc's software x87 into `libraries/x87-models`, so that the models have one source.
//!
//! `efh-x87 sync --dnacalc PATH [--commit REV]` writes `src/soft87.rs` and `src/soft87.commit`
//! and builds `web/x87_models.wasm`.
//! `efh-x87 check --dnacalc PATH` fails if the copy is not what that commit gives.
//!
//! Only comments change: tracker ids, worker names and machine names mean nothing to a reader of
//! the library. The tests against DnaCalc's own hardware routes stay behind.
use regex::{Captures, Regex};
use std::{path::{Path, PathBuf}, process::Command};

const SOURCE: &str = "crates/calc-func/src/ported/excel_numeric/soft87.rs";
/// The last part of the source, which needs DnaCalc's own module `x87`.
const HARDWARE_TESTS: &str = "/// The software x87 against the x87 hardware it stands in for.\n#[cfg(all(test";

/// The comment rewrites, in order.
const REWRITES: [(&str, &str); 9] = [
    (r"\blane [a-z]+[0-9]+ fitted", "fitted"),
    (r",? ?\bhosts dna-[a-z]+ and [a-z]+-[a-z]+", ""),
    (r",? ?\blane [a-z]+[0-9]+[a-z]?\b", ""),
    (r",? ?`?\bdc-[0-9a-z]+(\.[0-9]+)?\b`?", ""),
    (r"\bdna-[a-z]+\b", ""),
    (r"\(([,;:] ?)+", "("),
    (r" ?\(\)", ""),
    (r"\( +", "("),
    (r"([^ ])  +", "$1 "),
];

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let (mut dnacalc, mut commit) = (None, None);
    while let Some(arg) = args.next() {
        let value = args.next().ok_or(format!("{arg} needs a value"))?;
        match arg.as_str() {
            "--dnacalc" => dnacalc = Some(PathBuf::from(value)),
            "--commit" => commit = Some(value),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    let dnacalc = dnacalc.ok_or("--dnacalc needs the path of a DnaCalc clone")?;
    let library = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../libraries/x87-models/src");
    let (copy, pin) = (library.join("soft87.rs"), library.join("soft87.commit"));
    match command.as_str() {
        "sync" => {
            let commit = git(&dnacalc, &["rev-parse", commit.as_deref().unwrap_or("HEAD")])?;
            let commit = commit.trim();
            std::fs::write(&copy, derive(&dnacalc, commit)?).map_err(|e| e.to_string())?;
            std::fs::write(&pin, format!("{commit}\n")).map_err(|e| e.to_string())?;
            build_wasm(&library.join(".."))?;
            println!("soft87.rs is DnaCalc {commit}, and web/x87_models.wasm is built from it");
        }
        "check" => {
            let commit = std::fs::read_to_string(&pin).map_err(|e| e.to_string())?;
            if std::fs::read_to_string(&copy).map_err(|e| e.to_string())? != derive(&dnacalc, commit.trim())? {
                return Err(format!("soft87.rs differs from DnaCalc {}: run sync, never edit the copy", commit.trim()));
            }
            println!("soft87.rs is DnaCalc {}", commit.trim());
        }
        _ => return Err("efh-x87 sync|check --dnacalc PATH [--commit REV]".into()),
    }
    Ok(())
}

fn build_wasm(library: &Path) -> Result<(), String> {
    let done = Command::new("cargo").current_dir(library)
        .args(["build", "--release", "--locked", "--lib", "--target", "wasm32-unknown-unknown"])
        .status().map_err(|e| e.to_string())?;
    if !done.success() {
        return Err("the WebAssembly build failed".into());
    }
    std::fs::create_dir_all(library.join("web")).map_err(|e| e.to_string())?;
    let built = library.join("target/wasm32-unknown-unknown/release/x87_models.wasm");
    std::fs::copy(built, library.join("web/x87_models.wasm")).map_err(|e| e.to_string())?;
    Ok(())
}

fn git(repo: &PathBuf, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git").arg("-C").arg(repo).args(args).output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

fn derive(dnacalc: &PathBuf, commit: &str) -> Result<String, String> {
    rewrite(&git(dnacalc, &["show", &format!("{commit}:{SOURCE}")])?, commit)
}

fn rewrite(source: &str, commit: &str) -> Result<String, String> {
    let (kept, _) = source.split_once(HARDWARE_TESTS).ok_or("soft87.rs: the hardware tests moved")?;
    let rules: Vec<_> = REWRITES.iter().map(|(from, to)| (Regex::new(from).unwrap(), *to)).collect();
    let comment = Regex::new(r"(?m)^(\s*//[/!]?)(.*)$").unwrap();
    let text = comment.replace_all(kept.trim_end(), |line: &Captures| {
        let mut words = line[2].to_owned();
        for (from, to) in &rules {
            words = from.replace_all(&words, *to).into_owned();
        }
        format!("{}{}", &line[1], words.trim_end())
    });
    let left = Regex::new(r"\bdc-[0-9a-z]|\blane [a-z]+[0-9]|\bdna-[a-z]|\bhosts? [a-z]+-").unwrap();
    if let Some((at, line)) = text.lines().enumerate().find(|(_, line)| left.is_match(line)) {
        return Err(format!("line {}: a name only we know is left: {line}", at + 1));
    }
    Ok(format!(
        "// Copied by tools/efh-x87 from DnaCalc {commit}, {SOURCE}.\n// Do not edit: change it there and copy it again.\n{text}\n"
    ))
}

fn main() {
    if let Err(problem) = run() {
        eprintln!("efh-x87: {problem}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_comments_change() {
        let source = format!("/// A fit (dc-gj1cr.4), read on AMD (dna-example, 2026).\nlet x = \"dc\"; // same\n{HARDWARE_TESTS}");
        let text = rewrite(&source, "abc").unwrap();
        assert!(text.contains("/// A fit, read on AMD (2026).\nlet x = \"dc\"; // same\n"));
        assert!(rewrite(&format!("// on host one-two\n{HARDWARE_TESTS}"), "abc").is_err());
    }
}
