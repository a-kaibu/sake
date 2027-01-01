//! 変えた関数を呼ぶ、同じ crate の関数。証明は呼ぶ側の名前だけを書くことがある: PR 3340 は `parent_answer` を変え、それを呼ぶ `above` の
//! 証明 `user_ancestor_step` が PR で選ばれず、毎朝の全件で落ちた。

use std::collections::{BTreeMap, BTreeSet};

use crate::code::{functions, in_name};

/// 一つの crate の、語 -> それを本体に書く関数の名前。
type Index<'a> = BTreeMap<&'a str, BTreeSet<&'a str>>;

/// ソース (道 -> 中身) の呼び出し元。変えた関数は何百にもなるので、crate のソースは一度だけ読んで索引にする
/// (関数ごとに読み直すと、main の起点が二日古いときに `scope` が 5 分を超え、main の CI が毎回打ち切られた)。
pub struct Callers<'a> {
    sources: &'a BTreeMap<String, String>,
    read: BTreeMap<String, Index<'a>>,
}

impl<'a> Callers<'a> {
    #[must_use]
    /// `sources` はソースの道から中身。
    pub const fn new(sources: &'a BTreeMap<String, String>) -> Self {
        Self { sources, read: BTreeMap::new() }
    }

    /// crate `package` の、`name` を呼ぶ関数の名前。`name` そのものは入れない。呼ぶ側の呼ぶ側は辿らない。
    pub fn of(&mut self, package: &str, name: &str) -> BTreeSet<&'a str> {
        let sources = self.sources;
        let index = self.read.entry(package.to_owned()).or_insert_with(|| index(sources, package));
        index.get(name).into_iter().flatten().copied().filter(|caller| *caller != name).collect()
    }
}

fn index<'a>(sources: &'a BTreeMap<String, String>, package: &str) -> Index<'a> {
    let folder = format!("crates/{package}/src/");
    let mut found = Index::new();
    for (_, text) in sources.iter().filter(|(path, _)| path.starts_with(&folder)) {
        let lines: Vec<&str> = text.lines().collect();
        for function in functions(text) {
            let body = lines.iter().take(*function.lines.end()).skip(function.lines.start().saturating_sub(1)).filter(|line| !line.trim_start().starts_with("//"));
            for word in body.flat_map(|line| line.split(|c: char| !in_name(c))).filter(|word| !word.is_empty()) {
                found.entry(word).or_default().insert(function.name);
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
        let mut callers = Callers::new(&sources);
        assert_eq!(callers.of("a", "answer"), BTreeSet::from(["above"]));
        assert_eq!(callers.of("b", "answer"), BTreeSet::from(["far"]));
    }
}
