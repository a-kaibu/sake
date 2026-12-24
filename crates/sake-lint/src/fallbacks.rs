//! 整数の変換の失敗を、その場で選んだ値で読み替えない (`try_from(..).unwrap_or(..)`)。
//!
//! 変換の失敗を 0 や最大値に読み替えると、ゲストへ書く値や表の添字が黙って変わる。標準の `Result` の書き方なので型では
//! 禁じられない。値の変わらない変換・端で止める変換は sake-num が持ち、それ以外は `?` で拒む。

use crate::{Repo, Report};

/// 失敗を別の値で読み替えるメソッド。
const FALLBACKS: [&str; 3] = [".unwrap_or(", ".unwrap_or_else(", ".unwrap_or_default()"];

/// `try_from(` の閉じ括弧の直後 (空白と改行を挟んでよい) に [`FALLBACKS`] の続く所の、`try_from` の位置。
fn fallbacks(text: &str) -> Vec<usize> {
    let after = |at: usize| {
        let mut depth = 1usize;
        let rest = text.get(at..)?;
        let end = rest.bytes().position(|byte| {
            depth = match byte {
                b'(' => depth.saturating_add(1),
                b')' => depth.saturating_sub(1),
                _ => depth,
            };
            depth == 0
        })?;
        Some(rest.get(end.saturating_add(1)..)?.trim_start())
    };
    text.match_indices("try_from(")
        .filter(|(at, open)| after(at.saturating_add(open.len())).is_some_and(|tail| FALLBACKS.iter().any(|fallback| tail.starts_with(fallback))))
        .map(|(at, _)| at)
        .collect()
}

/// 製品のコード (crates/*/src) に、変換の失敗を読み替える所が無い。
pub(crate) fn silent_fallbacks(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.product() {
        for at in fallbacks(text) {
            let line = text.get(..at).map_or(1, |before| before.matches('\n').count().saturating_add(1));
            report.add(path, line, "変換の失敗を別の値で読み替えない。端で止めるなら sake_num::Clamped、起こらないなら host_len・len64、ゲストへ返す値なら `?` で拒む");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn a_failed_conversion_is_not_replaced_by_a_value() {
        let with = |line: &str| found("silent-fallbacks", &[("crates/a/src/lib.rs", line)]).len();
        assert_eq!(with("let a = u32::try_from(x.len()).unwrap_or(0);"), 1);
        assert_eq!(with("let a = usize::try_from(f(g(1))).unwrap_or_else(|_| 0) + i32::try_from(y)\n    .unwrap_or_default();"), 2);
        assert_eq!(with("let a = u32::try_from(x).ok()?.checked_add(1).unwrap_or(0);"), 0);
        assert_eq!(with("let a = u32::try_from(x).map_err(|_| e)?;"), 0);
        assert_eq!(with("let a = u32::clamped(x);"), 0);
    }
}
