//! Rust のソースの、関数とその行。変えた行がどの関数の中かを引く。
//!
//! マクロに渡した中身 (`proptest!` など) にある関数も同じに扱うので、構文木でなく行を読む: 関数の頭の行と同じ字下げの `}` までが
//! その関数。

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use crate::change::File;

/// 一つの関数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function<'a> {
    /// 名前。
    pub name: &'a str,
    /// 頭から閉じるかっこまでの行 (1 から)。
    pub lines: RangeInclusive<usize>,
    /// すぐ上に並ぶ属性。
    pub marks: Vec<&'a str>,
}

/// 名前に使う文字か。
pub(crate) const fn in_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// 1 から数えた行。
fn numbered(text: &str) -> impl Iterator<Item = (usize, &str)> {
    (1..).zip(text.lines())
}

/// 名前の頭の部分。
fn word(text: &str) -> &str {
    text.split(|c: char| !in_name(c)).next().unwrap_or(text)
}

/// 関数の頭の行なら、その名前。
fn head(line: &str) -> Option<&str> {
    let mut rest = line.trim_start();
    if let Some(after) = rest.strip_prefix("pub") {
        rest = after.trim_start();
        if let Some(inner) = rest.strip_prefix('(') {
            rest = inner.split_once(')')?.1.trim_start();
        }
    }
    loop {
        if let Some(name) = rest.strip_prefix("fn ") {
            return Some(word(name)).filter(|name| !name.is_empty());
        }
        rest = if let Some(after) = rest.strip_prefix("extern \"") { after.split_once("\" ")?.1 } else { ["const ", "async ", "unsafe "].iter().find_map(|kind| rest.strip_prefix(kind))? };
    }
}

/// ソースの全ての関数。
#[must_use]
pub fn functions(text: &str) -> Vec<Function<'_>> {
    let mut found = Vec::new();
    let mut marks = Vec::new();
    let last = text.lines().count();
    for (at, line) in numbered(text) {
        let shown = line.trim();
        let Some(name) = head(line) else {
            if shown.starts_with("#[") {
                marks.push(shown);
            } else if !shown.starts_with("//") {
                marks.clear();
            }
            continue;
        };
        let indent = line.strip_suffix(line.trim_start()).unwrap_or("");
        let whole = shown.ends_with(['}', ';']) && shown.matches('{').count() == shown.matches('}').count();
        let closes = |line: &str| line.strip_prefix(indent).is_some_and(|rest| rest == "}" || rest == ");");
        let end = if whole { at } else { numbered(text).skip(at).find(|(_, line)| closes(line)).map_or(last, |(end, _)| end) };
        found.push(Function { name, lines: at..=end, marks: std::mem::take(&mut marks) });
    }
    found
}

/// `line` を囲む一番内側の関数。
#[must_use]
pub fn enclosing<'a, 'b>(found: &'b [Function<'a>], line: usize) -> Option<&'b Function<'a>> {
    found.iter().filter(|function| function.lines.contains(&line)).max_by_key(|function| *function.lines.start())
}

/// 変えても動きの変わらない行 (注釈・属性・`mod` の宣言・かっこだけ)。
pub(crate) fn idle(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("//")
        || line.starts_with('#') && line.ends_with(']')
        || line.ends_with(';') && line.trim_start_matches("pub ").strip_prefix("mod ").is_some_and(|name| word(name) == name.trim_end_matches(';'))
        || line.chars().all(|c| c.is_whitespace() || "{}()[],;".contains(c))
}

/// 一行で閉じる match の腕。足しただけなら、他の腕を通る試験の道は変わらない。
fn arm(line: &str) -> bool {
    line.split_once(" => ").is_some_and(|(pattern, _)| !pattern.contains('=')) && line.trim_end().ends_with(',')
}

/// `use` の文の行 (いくつかの行に渡る文も)。
fn imports(text: &str) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    let mut inside = false;
    for (at, line) in numbered(text) {
        let start = line.trim_start();
        let start = if start.starts_with("pub") { start.split_once(' ').map_or(start, |(_, rest)| rest) } else { start };
        if inside || start.starts_with("use ") {
            found.insert(at);
            inside = !line.trim_end().ends_with(';');
        }
    }
    found
}

/// 変えた所。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Touched {
    /// 中を変えたか、足したか、消した関数の名前。
    pub functions: BTreeSet<String>,
    /// 関数の外を消したか書き換えた。関数の外に足しただけなら、今ある試験の通る道は変わらない。
    pub outside: bool,
}

/// `file` の変えた所。
#[must_use]
pub fn touched(file: &File) -> Touched {
    let mut found = Touched::default();
    let sides = [(&file.old, true), (&file.new, false)].map(|(text, removed)| {
        let text = text.as_deref().unwrap_or("");
        let lines: Vec<&str> = text.lines().collect();
        let used = imports(text);
        (lines, functions(text), used, removed)
    });
    for hunk in &file.hunks {
        let fresh: Vec<&str> = sides[1].0.get(hunk.new.start.saturating_sub(1)..hunk.new.end.saturating_sub(1)).unwrap_or(&[]).iter().copied().filter(|line| !idle(line)).collect();
        if hunk.old.is_empty() && !fresh.is_empty() && fresh.iter().all(|line| arm(line)) {
            continue;
        }
        for ((lines, inside, used, removed), range) in sides.iter().zip([&hunk.old, &hunk.new]) {
            for line in range.clone().filter(|line| !used.contains(line) && line.checked_sub(1).and_then(|at| lines.get(at)).is_some_and(|text| !idle(text))) {
                match enclosing(inside, line) {
                    Some(function) => {
                        found.functions.insert(function.name.to_owned());
                    }
                    None => found.outside |= removed,
                }
            }
        }
    }
    found
}

/// 製品のソース `crates/<crate>/src/…` のモジュールの道 (`win::menu`)。頂のファイルなら空。
#[must_use]
pub fn module(path: &str) -> Option<(&str, String)> {
    let (package, inside) = path.strip_prefix("crates/")?.split_once("/src/")?;
    let mut parts: Vec<&str> = inside.strip_suffix(".rs")?.split('/').collect();
    if matches!(parts.last(), Some(&("lib" | "main" | "mod"))) {
        parts.pop();
    }
    Some((package, parts.join("::")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::edit;

    const SOURCE: &str = "use std::fmt;\n\nconst LIMIT: u32 = 4;\n\npub fn draw(x: u32) -> u32 {\n    x + LIMIT\n}\n\nfn pick(x: u32) -> u32 {\n    match x {\n        0 => 1,\n        _ => 2,\n    }\n}\n";

    fn of(new: &str) -> (Vec<String>, bool) {
        let found = touched(&edit("crates/a/src/b.rs", Some(SOURCE), Some(new)));
        (found.functions.into_iter().collect(), found.outside)
    }

    #[test]
    fn functions_are_found_with_their_marks_and_lines() {
        let text = "impl A {\n    #[test]\n    // 注釈\n    pub(crate) const unsafe extern \"C\" fn long(\n        x: u32,\n    ) {\n        fn short() {}\n    }\n}\nfnord\nfn end();\n";
        let found = functions(text);
        assert_eq!(found.iter().map(|function| (function.name, function.lines.clone(), function.marks.len())).collect::<Vec<_>>(), [("long", 4..=8, 1), ("short", 7..=7, 0), ("end", 11..=11, 0)]);
        assert_eq!(enclosing(&found, 7).map(|function| function.name), Some("short"));
        assert_eq!(enclosing(&found, 5).map(|function| function.name), Some("long"));
        assert_eq!(enclosing(&found, 9), None);
    }

    #[test]
    fn a_change_touches_the_functions_around_it() {
        assert_eq!(of(&SOURCE.replace("x + LIMIT", "x - LIMIT")), (vec!["draw".to_owned()], false));
        assert_eq!(of(&SOURCE.replace("= 4", "= 5")), (vec![], true));
        assert_eq!(of(&SOURCE.replace("0 => 1", "0 => 3")), (vec!["pick".to_owned()], false));
        assert_eq!(of(""), (vec!["draw".to_owned(), "pick".to_owned()], true));
    }

    #[test]
    fn added_imports_arms_and_comments_touch_nothing() {
        for new in [format!("use std::mem;\n{SOURCE}"), format!("// 説明\n{SOURCE}"), format!("mod more;\n{SOURCE}"), SOURCE.replace("0 => 1,", "0 => 1,\n        1 => 5,"), format!("{SOURCE}\nconst MORE: u32 = 1;\n")] {
            assert_eq!(of(&new), (vec![], false), "{new}");
        }
    }

    #[test]
    fn a_source_names_its_module() {
        for (path, name) in [("crates/sake/src/lib.rs", ("sake", "")), ("crates/sake/src/win/menu.rs", ("sake", "win::menu")), ("crates/sake/src/win/mod.rs", ("sake", "win"))] {
            assert_eq!(module(path), Some((name.0, name.1.to_owned())));
        }
        assert_eq!(module("crates/sake/tests/menu.rs"), None);
    }
}
