//! 変えた関数を呼ぶ、同じ crate の関数。証明は呼ぶ側の名前だけを書くことがある: PR 3340 は `parent_answer` を変え、それを呼ぶ `above` の
//! 証明 `user_ancestor_step` が PR で選ばれず、毎朝の全件で落ちた。

use std::collections::{BTreeMap, BTreeSet};

use crate::code::{functions, in_name};

/// crate `package` のソース `sources` (道 -> 中身) の、`name` を呼ぶ関数の名前。`name` そのものは入れない。呼ぶ側の呼ぶ側は辿らない。
#[must_use]
pub fn callers<'a>(sources: &'a BTreeMap<String, String>, package: &str, name: &str) -> BTreeSet<&'a str> {
    let folder = format!("crates/{package}/src/");
    let mut found = BTreeSet::new();
    for (_, text) in sources.iter().filter(|(path, _)| path.starts_with(&folder)) {
        let lines: Vec<&str> = text.lines().collect();
        for function in functions(text).into_iter().filter(|function| function.name != name) {
            let body = lines.iter().take(*function.lines.end()).skip(function.lines.start().saturating_sub(1)).filter(|line| !line.trim_start().starts_with("//"));
            if body.flat_map(|line| line.split(|c: char| !in_name(c))).any(|word| word == name) {
                found.insert(function.name);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_functions_of_the_crate_that_name_it_call_it() {
        let text = "fn answer() {}\nfn above() {\n    answer();\n}\nfn other() {\n    // answer\n}\n";
        let sources = BTreeMap::from([("crates/a/src/lib.rs".to_owned(), text.to_owned()), ("crates/b/src/lib.rs".to_owned(), "fn far() {\n    answer();\n}\n".to_owned())]);
        assert_eq!(callers(&sources, "a", "answer"), BTreeSet::from(["above"]));
    }
}
