//! 作品で分岐しない。回避策は compat/ の設定だけが持つ。

use crate::{Repo, Report};

/// 文字列が実行ファイルの名前 (`.exe` の前に名前の文字のあるもの) を含むか。拡張子だけなら名前でない。
fn names_executable(literal: &str) -> bool {
    let lower = literal.to_ascii_lowercase();
    lower.match_indices(".exe").any(|(at, _)| lower.get(..at).and_then(|head| head.chars().next_back()).is_some_and(|c| !c.is_ascii() || c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '$')))
}

/// 製品の crate のコードに、実行ファイルの名前が無い。
pub(crate) fn no_titles(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.product().filter(|(path, _)| path.starts_with("crates/sake/")) {
        for (line, code) in crate::numbered(text).filter(|(_, line)| !line.trim_start().starts_with("//")) {
            if code.split('"').skip(1).step_by(2).any(names_executable) {
                report.add(path, line, "実行ファイルの名前を製品のコードに書いている。作品ごとの回避策は compat/ の設定に置く");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn executable_names_are_found_but_the_extension_alone_is_not() {
        let src = "fn a(n: &str) -> bool { n == \"Game.EXE\" }\nfn b(n: &str) -> bool { n.ends_with(\".exe\") }\n// \"game.exe\"\n";
        assert_eq!(found("no-titles", &[("crates/sake/src/run.rs", src), ("crates/sake-cli/src/main.rs", src)]), ["crates/sake/src/run.rs:1"]);
    }
}
