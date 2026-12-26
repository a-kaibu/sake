//! 整数の変換の失敗を、その場で選んだ値で読み替えない (`try_from(..).unwrap_or(..)`)。あふれた足し算と掛け算を 0 と
//! 読み替えない (`checked_mul(..).unwrap_or(0)`)。
//!
//! 変換の失敗を 0 や最大値に読み替えると、ゲストへ書く値や表の添字が黙って変わる。標準の `Result` の書き方なので型では
//! 禁じられない。値の変わらない変換・端で止める変換は sake-num が持ち、それ以外は `?` で拒む。

use crate::arch;
use crate::syntax::Fallback;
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

/// 配る wasm に入る crate は、値が無いときの代わりの値を、無い理由 (`sake_num::Absent`) と一緒に書く。
///
/// `unwrap_or(0)` は、無いのが正しい所でも、起きてはならない所でも同じに見える。`Option` の標準の書き方なので型では
/// 禁じられない。まだ移していない crate は、表の `unexplained` に今の数を上限として持ち、増やせない。
pub(crate) fn absent_reasons(repo: &Repo, report: &mut Report) {
    const HOW: &str = "代わりの値は sake_num::OrAbsent の absent(無い理由, 値) で書く。起こらないはずの所は、誤りとして `?` で返す";
    // 言葉を定める sake-num の中だけは、標準の書き方で作る。
    for component in arch::shipped(repo, report).into_iter().filter(|component| component.name != "sake-num") {
        let mut unexplained = Vec::new();
        for (relative, path) in arch::sources(repo, &component) {
            if relative == "build.rs" || relative.ends_with("/tests.rs") || relative.contains("/tests/") || relative.ends_with("/proofs.rs") {
                continue;
            }
            let Some(facts) = repo.facts(path, report) else { continue };
            for (line, fallback) in &facts.fallbacks {
                match fallback {
                    Fallback::Unexplained(name) => unexplained.push((path, *line, name)),
                    Fallback::Dropped => report.add(path, *line, "`.ok()` で失敗を捨ててから理由を書いている。どの失敗をどの値にするかを `match` に書く"),
                    Fallback::Golden(name) if !repo.has(&format!("guest/{name}.golden")) => {
                        report.add(path, *line, format!("Absent::Windows(\"{name}\"): guest/{name}.golden が無い"));
                    }
                    Fallback::Golden(_) => {}
                }
            }
        }
        if component.unexplained == 0 {
            for (path, line, name) in unexplained {
                report.add(path, line, format!("`{name}` は無い理由が読めない。{HOW}"));
            }
        } else if unexplained.is_empty() {
            report.add(arch::ARCHITECTURE, component.line, format!("{}: 理由の無い代わりの値はもう無い。unexplained を消す", component.name));
        } else if unexplained.len() > component.unexplained {
            let (now, most) = (unexplained.len(), component.unexplained);
            report.add(arch::ARCHITECTURE, component.line, format!("{}: 理由の無い代わりの値が {now} か所あり、上限の {most} を超えた。{HOW}", component.name));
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

    /// 配る crate の `text` に、上限の行 `ceiling` で absent-reasons を当てて見つけた所。
    fn unexplained(ceiling: &str, text: &str) -> Vec<String> {
        let empty = ["dependencies", "host_io", "io_paths", "real_time", "thread_locals", "process_globals"].map(|key| format!("{key} = []\n")).concat();
        let table = format!("[component.sake-node]\nabout = \"a\"\nunsafe = false\n{ceiling}{empty}");
        found("absent-reasons", &[("architecture.toml", &table), ("crates/sake-node/Cargo.toml", "[package]\n"), ("crates/sake-node/src/a.rs", text), ("guest/known.golden", "")])
    }

    #[test]
    fn a_fallback_without_a_reason_is_found_up_to_the_ceiling() {
        let two = "fn f() { a.unwrap_or(0); }\nfn g() { m!(b.map_or(1, h) => c); }\n#[cfg(test)]\nmod tests { fn t() { a.unwrap_or_default(); } }\n";
        assert_eq!(unexplained("", two), ["crates/sake-node/src/a.rs:1", "crates/sake-node/src/a.rs:2"]);
        assert_eq!(unexplained("unexplained = 1\n", two), ["architecture.toml:1"]);
        assert_eq!(unexplained("unexplained = 2\n", two), [""; 0]);
        assert_eq!(unexplained("unexplained = 1\n", ""), ["architecture.toml:1"]);
        let explained = "fn f() { a.absent(Absent::PastEnd, 0); }\nfn g() { a.ok()\n.absent(Absent::Empty, 0); }\nfn h() { a.absent(Absent::Windows(\"known\"), 0); }\nfn i() { a.absent(Absent::Windows(\"gone\"), 0); }\nfn j() { x.map(Option::unwrap_or_default); }\n";
        assert_eq!(unexplained("", explained), ["crates/sake-node/src/a.rs:3", "crates/sake-node/src/a.rs:5", "crates/sake-node/src/a.rs:6"]);
    }

    #[test]
    fn a_match_that_hides_the_reason_is_found() {
        let expected = [
            ("match a { Some(x) => x, None => 0 }", 1),
            ("match a { Err(_) => 0, Ok(x) => { x } }", 1),
            ("if let Some(x) = a { x } else { 0 }", 1),
            ("match a { Some(x) => x, _ => return 1 }", 0),
            ("match a { Some(x) => x, None => match f()? { Ok(x) => x, Err(why) => return why } }", 0),
            ("match a { Some(x) => x, None => match b { Some(x) => x, None => 0 } }", 2),
            ("if let Some(x) = a { x } else { let y = f()?; g(y); y }", 0),
            ("match a { Some(x) => x, None => run(|| f()?) }", 1),
            ("match a { Some(x) => x, None => panic!() }", 0),
            ("match a { Some(x) => x, None => { panic!(); } }", 0),
            ("match a { Ok(x) => x, Err(ParseIntError { .. }) => 0 }", 0),
            ("match a { Ok(x) => x, Err(why) => other(why) }", 0),
            ("match a { Some(x) => f(x), None => 0 }", 0),
            ("match a { Some(x) if x > 1 => x, _ => 0 }", 0),
        ];
        for (text, count) in expected {
            assert_eq!(unexplained("", &format!("fn f() {{ {text} }}")).len(), count, "{text}");
        }
    }
}
