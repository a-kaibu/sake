//! 同じ関数の名前を一つの呼び出しの二つの引数に渡す書き方 (Flux の rty/mod.rs の assertion が止まる)。

use crate::Report;

/// 同じファイルの関数の名前を続けて二つ渡す行 (`exchange(ctx, target, increased, increased)`) の番号。
///
/// # 契約
/// - 後: 行の中に「(」か「,」で区切って並ぶ同じ名前があり、その名前の字下げの無い関数がファイルにある行の番号 (0 始まり)
fn passed_twice(text: &str) -> Vec<usize> {
    let functions: Vec<&str> = text
        .lines()
        .filter(|line| !line.starts_with([' ', '/', '#']))
        .filter_map(|line| line.split_once("fn ").and_then(|(_, rest)| rest.split_once(['(', '<'])).map(|(name, _)| name))
        .collect();
    let twice = |line: &str| {
        let arguments: Vec<&str> = line.split(['(', ',', ')']).map(str::trim).collect();
        arguments.windows(2).any(|pair| matches!(pair, [first, second] if first == second && functions.contains(first)))
    };
    text.lines().enumerate().filter(|(_, line)| twice(line)).map(|(at, _)| at).collect()
}

/// `text` の、同じ関数の名前を二つの引数に渡す呼び出しを報告する。
///
/// # 契約
/// - 後: [`passed_twice`] の行ごとに違反を一つ足す
pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    for at in passed_twice(text) {
        report.add(path, at.saturating_add(1), "同じ関数の名前を一つの呼び出しの二つの引数に渡すと Flux が ICE で止まる (rty/mod.rs の assertion。書き換え方を列挙で渡す)");
    }
}

/// 自己試験: 同じ関数の名前を二つ続けて渡す。
pub(super) fn function_twice(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/kernel32/interlocked.rs", "\nconst fn increased(value: u32) -> u32 {\n    value.wrapping_add(1)\n}\nfn broken(target: u32) -> u32 {\n    exchange(target, increased, increased)\n}\n");
}

#[cfg(test)]
mod tests {
    use super::passed_twice;

    #[test]
    fn only_free_functions_passed_twice_are_found() {
        assert_eq!(passed_twice("const fn up(v: u32) {}\nfn a() {\n    call(v, up, up);\n}"), [2]);
        assert_eq!(passed_twice("const fn up(v: u32) {}\nfn a() {\n    call(v, up, down);\n    call(v, v);\n}"), [0usize; 0]);
        assert_eq!(passed_twice("impl A {\n    fn len(&self) {}\n}\nfn a(len: u32) {\n    call(len, len);\n}"), [0usize; 0]);
    }
}
