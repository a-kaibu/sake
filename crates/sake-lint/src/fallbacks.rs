//! 整数の変換の失敗を、その場で選んだ値で読み替えない (`try_from(..).unwrap_or(..)`)。あふれた足し算と掛け算を 0 と
//! 読み替えない (`checked_mul(..).unwrap_or(0)`)。
//!
//! 変換の失敗を 0 や最大値に読み替えると、ゲストへ書く値や表の添字が黙って変わる。標準の `Result` の書き方なので型では
//! 禁じられない。値の変わらない変換・端で止める変換は sake-num が持ち、それ以外は `?` で拒む。

use crate::{Repo, Report};

/// 失敗を別の値で読み替えるメソッド。
const FALLBACKS: [&str; 3] = [".unwrap_or(", ".unwrap_or_else(", ".unwrap_or_default()"];
/// 失敗を 0 で読み替えるメソッド。
const ZEROS: [&str; 2] = [".unwrap_or(0)", ".unwrap_or_default()"];

/// 呼び出し `call` の閉じ括弧の直後 (空白と改行を挟んでよい) に `endings` のどれかの続く所の、`call` の位置。
fn fallbacks(text: &str, call: &str, endings: &[&str]) -> Vec<usize> {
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
    text.match_indices(call)
        .filter(|(at, open)| after(at.saturating_add(open.len())).is_some_and(|tail| endings.iter().any(|ending| tail.starts_with(ending))))
        .map(|(at, _)| at)
        .collect()
}

/// 製品のコード (crates/*/src) に、変換の失敗を読み替える所と、あふれを 0 と読み替える所が無い。
pub(crate) fn silent_fallbacks(repo: &Repo, report: &mut Report) {
    let converted = "変換の失敗を別の値で読み替えない。端で止めるなら sake_num::Clamped、起こらないなら host_len・len64、ゲストへ返す値なら `?` で拒む";
    let overflowed = "あふれを 0 と読み替えない。端で止めるなら saturating_mul・saturating_add、ゲストの値から決まるなら `?` で拒む";
    let rules: [(&str, &[&str], &str); 3] = [("try_from(", &FALLBACKS, converted), ("checked_mul(", &ZEROS, overflowed), ("checked_add(", &ZEROS, overflowed)];
    for (path, text) in repo.product() {
        for (call, endings, why) in rules {
            for at in fallbacks(text, call, endings) {
                let line = text.get(..at).map_or(1, |before| before.matches('\n').count().saturating_add(1));
                report.add(path, line, why);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn a_failure_is_not_replaced_by_a_value() {
        let with = |line: &str| found("silent-fallbacks", &[("crates/a/src/lib.rs", line)]).len();
        let expected = [
            ("let a = u32::try_from(x.len()).unwrap_or(0);", 1),
            ("let a = usize::try_from(f(g(1))).unwrap_or_else(|_| 0) + i32::try_from(y)\n    .unwrap_or_default();", 2),
            ("let a = u32::try_from(x).ok()?.wrapping_add(1);", 0),
            ("let a = u32::try_from(x).map_err(|_| e)?;", 0),
            ("let a = u32::clamped(x);", 0),
            ("let a = count.checked_mul(size(b)).unwrap_or(0);", 1),
            ("let a = x.checked_add(1)\n    .unwrap_or_default() + y.checked_mul(2).unwrap_or(0);", 2),
            ("let a = now.checked_add(wait).unwrap_or(LAST);", 0),
        ];
        for (line, count) in expected {
            assert_eq!(with(line), count, "{line}");
        }
    }
}
