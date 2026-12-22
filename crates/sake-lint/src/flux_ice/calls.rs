//! 同じ関数の名前を一つの呼び出しの二つの引数に渡す書き方 (Flux の rty/mod.rs の assertion が止まる)。

use crate::Report;

/// 同じファイルの関数の名前を続けて二つ渡す行 (`exchange(ctx, target, increased, increased)`) の番号。
///
/// # 契約
/// - 後: 行の中に「(」か「,」で区切って並ぶ同じ名前があり、その名前の字下げの無い関数がファイルにあり、同じ関数の中のそこまでの行が
///   その名前を変数や引数に付けていない行の番号 (0 始まり)
fn passed_twice(text: &str) -> Vec<usize> {
    let functions: Vec<&str> = text
        .lines()
        .filter(|line| !line.starts_with([' ', '/', '#']))
        .filter_map(|line| line.split_once("fn ").and_then(|(_, rest)| rest.split_once(['(', '<'])).map(|(name, _)| name))
        .collect();
    let lines: Vec<&str> = text.lines().collect();
    let twice = |at: usize, line: &str| {
        // 後に「(」の続く名前は渡す引数ではなく呼び出し (`minus(minus(b, c), d)`)。
        let arguments: Vec<&str> = line.split_inclusive(['(', ',', ')']).map(|piece| piece.trim_end_matches([',', ')']).trim()).collect();
        arguments.windows(2).any(|pair| matches!(pair, [first, second] if first == second && functions.contains(first) && !shadowed(&lines, at, first)))
    };
    lines.iter().enumerate().filter(|(at, line)| twice(*at, line)).map(|(at, _)| at).collect()
}

/// `at` 行目までに、同じ関数の変数か引数が `name` を名乗るか (関数ではなくその値を渡している)。
///
/// # 契約
/// - 後: 字下げの無い関数の頭から `at` 行目までに `let name` か `name:` があるか
fn shadowed(lines: &[&str], at: usize, name: &str) -> bool {
    let (variable, changing, parameter) = (format!("let {name} "), format!("let mut {name} "), format!("{name}: "));
    let before = lines.get(..=at).unwrap_or_default().iter().rev();
    for line in before {
        if line.contains(&variable) || line.contains(&changing) || line.contains(&parameter) {
            return true;
        }
        if !line.starts_with([' ', '/', '#']) && line.contains("fn ") {
            return false;
        }
    }
    false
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
        assert_eq!(passed_twice("fn up(v: u32) {}\nfn a() {\n    let up = 1;\n    call(up, up);\n}\nfn b() {\n    call(up, up);\n}"), [6]);
        assert_eq!(passed_twice("fn up(v: u32) {}\nfn a() {\n    call(up(up(v)), up(1), up(2));\n}"), [0usize; 0]);
        assert_eq!(passed_twice("impl A {\n    fn len(&self) {}\n}\nfn a(len: u32) {\n    call(len, len);\n}"), [0usize; 0]);
    }
}
