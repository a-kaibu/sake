//! 列挙への変種の追加。関数は一つも変わらないのに、列挙を受ける関数の答えが変わる (PR 1797 は `gl_enum!` に変種を足し、合わせ方は
//! 四つだけとする証明を壊したまま緑だった)。

use crate::change::File;
use crate::code::{enclosing, functions, in_name};

/// `line` が、列挙の変種の一行か: 大文字で始まり、`,` で終わるか、`名前 {` だけの行。
fn variant(line: &str) -> bool {
    let line = line.trim();
    let record = line.strip_suffix(" {").is_some_and(|name| name.chars().all(in_name));
    line.starts_with(|first: char| first.is_ascii_uppercase()) && (line.ends_with(',') && !line.contains("=>") || record)
}

/// `file` が、関数の外に変種の行を足すか。
#[must_use]
pub fn added(file: &File) -> bool {
    let Some(new) = file.new.as_deref() else { return false };
    let lines: Vec<&str> = new.lines().collect();
    let inside = functions(new);
    file.hunks.iter().flat_map(|hunk| hunk.new.clone()).any(|number| {
        number.checked_sub(1).and_then(|at| lines.get(at)).is_some_and(|line| variant(line)) && enclosing(&inside, number).is_none()
    })
}

/// `text` で宣言する型の名前: `struct`・`enum` の後の語と、マクロの中の `名前 {` の行の名前。
pub fn declared(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let after = words.iter().position(|word| matches!(*word, "struct" | "enum")).and_then(|at| words.get(at.saturating_add(1)));
        let name = match (after, words.as_slice()) {
            (Some(name), _) => name.split(|c: char| !in_name(c)).next(),
            (None, [name, "{"]) => Some(*name),
            _ => None,
        };
        name.filter(|name| name.starts_with(|first: char| first.is_ascii_uppercase()) && name.chars().all(in_name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::edit;

    const OLD: &str = "gl_enum! {\n    Blend {\n        Decal = 1,\n    }\n}\npub struct Env {\n    mode: Blend,\n}\nfn f() {\n    g(\n        A,\n    );\n}\n";

    #[test]
    fn a_new_variant_is_seen_outside_functions_only() {
        let of = |new: &str| added(&edit("a.rs", Some(OLD), Some(new)));
        assert!(of(&OLD.replace("Decal = 1,\n", "Decal = 1,\n        Add = 2,\n")));
        assert!(!of(&OLD.replace("        A,\n", "        A,\n        B,\n")));
        assert!(!of(&OLD.replace("    mode: Blend,\n", "    mode: Blend,\n    color: u32,\n")));
        assert_eq!(declared(OLD).collect::<Vec<_>>(), ["Blend", "Env"]);
    }
}
