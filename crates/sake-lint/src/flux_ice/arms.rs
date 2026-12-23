//! 切れ端の先頭と最後の部分を調べる書き方と、match の腕で外の変数へ入れ直す書き方 (どれも PR #233 で Flux が止まった)。
//!
//! - 繰り返しの中の if の中で、`?` で抜ける呼び出しを match で分け、腕の中で外の変数へ入れ直す
//!   (`match ctx.read(..)? { Ok(size) => length = padded(length, size), Err(reply) => return Ok(reply) }`): 同じく infer.rs が
//!   「impossible case reached」で止まった (記述子の長さを足す、advapi32/descriptor.rs)。止まるのは、同じ変数をこの形で入れ直す
//!   繰り返しが一つの関数に二つあるとき (一つだけの形と、if の無い形は止まらない)。値を返す関数へ分け、答えを `let` で受けてから
//!   繰り返しの直下で入れ直す。
//! - 切れ端の先頭を、固定長の配列の型紙で比べる (`matches!(text.get(..4), Some(&[BACKSLASH, BACKSLASH, QUESTION | DOT, BACKSLASH]))`):
//!   flux-refineck の type_env.rs が「unexpected type with free vars」で止まった (ドライブの名前の前置き、
//!   kernel32/volume/place.rs)。`starts_with` で比べるか、配列へ写してから一つずつ比べる。
//! - 後ろからの繰り返しに、閉包の take_while と閉包の any を続ける
//!   (`name.iter().rev().take_while(|unit| !separator(**unit)).any(|unit| *unit == DOT)`): projections.rs が
//!   「impossible case reached」で止まった (最後の部分に点があるか、kernel32/lookup.rs)。`rsplit` で最後の部分を取ってから調べる。

use super::chains::{enclosing, starts_function, starts_loop, variable};
use crate::{Repo, Report};

/// 一つの行だけで決まる形の、止まる理由。
///
/// # 契約
/// - 後: 止まる形の行なら、その理由
fn sliced(line: &str) -> Option<&'static str> {
    if line.split_once(".rev().take_while(|").is_some_and(|(_, rest)| rest.contains(".any(|")) {
        return Some("後ろからの繰り返しに take_while と any を続けると Flux が ICE で止まる (impossible case reached。rsplit で最後の部分を取る)");
    }
    if line.split_once("matches!(").and_then(|(_, rest)| rest.split_once(".get(..")).is_some_and(|(_, rest)| rest.contains("Some(&[")) {
        return Some("切れ端の先頭を固定長の配列の型紙で比べると Flux が ICE で止まる (unexpected type with free vars。starts_with で比べる)");
    }
    None
}

/// 繰り返しの中の if の中で、`?` で抜ける呼び出しを分ける match の腕が、同じ関数で二度目より後に同じ変数へ入れ直す行の番号。
///
/// # 契約
/// - 後: 「型紙 => 名前 = 」の行のうち、すぐ外が「match ..)? {」で、その外に if があり、さらに外に繰り返しがあって、同じ関数の
///   前の行にも同じ名前の同じ形があるものの番号 (0 始まり)
fn reassigned_in_arms(lines: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if starts_function(line) {
            names.clear();
        }
        let Some(name) = line.split_once(" => ").and_then(|(_, rest)| rest.split_once(" = ")).map(|(name, _)| name) else { continue };
        if !variable(name) {
            continue;
        }
        let outer = enclosing(lines, at);
        let Some((split, outer)) = outer.split_first() else { continue };
        let tested = outer.iter().position(|body| body.starts_with("if "));
        if split.starts_with("match ") && split.ends_with(")? {") && tested.is_some_and(|tested| outer.iter().skip(tested).any(|body| starts_loop(body))) {
            if names.contains(&name) {
                found.push(at);
            }
            names.push(name);
        }
    }
    found
}

/// `lines` の、この module の形を報告する。
///
/// # 契約
/// - 後: 止まる形ごとに違反を一つ足す @test(each_shape_is_found_once)
/// - 変える: report
pub(super) fn check(path: &str, lines: &[&str], report: &mut Report) {
    for (at, reason) in lines.iter().enumerate().filter_map(|(at, line)| sliced(line).map(|reason| (at, reason))) {
        report.add(path, at.saturating_add(1), reason);
    }
    for at in reassigned_in_arms(lines) {
        report.add(path, at.saturating_add(1), "繰り返しの中の if の中で、`?` で抜ける呼び出しを分ける match の腕が、一つの関数で二度、同じ変数へ入れ直すと Flux が ICE で止まる (impossible case reached。値を返す関数へ分け、let で受けてから入れる)");
    }
}

const SUMMED: &str = "
fn broken(ctx: &mut Ctx<'_, '_, Advapi32>, sids: [u32; 2], lists: [u32; 2]) -> Result<Reply, End> {
    let mut length = 0;
    for sid in sids {
        if sid != 0 {
            match ctx.read_or_raise::<[u8; 2]>(Va::new(sid))? {
                Ok([_, parts]) => length = padded(length, u32::from(parts)),
                Err(reply) => return Ok(reply),
            }
        }
    }
    for list in lists {
        if list != 0 {
            match ctx.read_or_raise::<[u8; 2]>(Va::new(list))? {
                Ok([size, _]) => length = padded(length, u32::from(size)),
                Err(reply) => return Ok(reply),
            }
        }
    }
    Ok(Reply::Return(length))
}
";

const HEADED: &str = "
fn broken(text: &[u16]) -> bool {
    matches!(text.get(..2), Some(&[0x5C, 0x5C | 0x2F]))
}
";

/// 最後の部分に点があるかを、後ろからの繰り返しで調べる形。
const DOTTED: &str = "
fn dotted(name: &[u16]) -> bool {
    name.iter().rev().take_while(|unit| **unit != 0x5C).any(|unit| *unit == 0x2E)
}
";

/// 自己試験: 名前の最後の部分に点があるかを、後ろからの繰り返しで調べる (PR #233 の flux の失敗)。
pub(super) fn dotted(repo: &mut Repo) {
    repo.append("crates/sake/src/win/kernel32/lookup.rs", DOTTED);
}

/// 自己試験: 名前の前置きを、固定長の配列の型紙で比べる (PR #233 の flux の失敗)。
pub(super) fn headed(repo: &mut Repo) {
    repo.append("crates/sake/src/win/kernel32/volume/place.rs", HEADED);
}

/// 自己試験: 記述子の長さを、繰り返しの中の match の腕で足す (PR #233 の flux の失敗)。
pub(super) fn summed(repo: &mut Repo) {
    repo.append("crates/sake/src/win/advapi32/descriptor.rs", SUMMED);
}

#[cfg(test)]
mod tests {
    use super::{DOTTED, HEADED, SUMMED, check};
    use crate::Report;

    fn count(text: &str) -> usize {
        let mut report = Report::new("flux-ice");
        check("sample.rs", &text.lines().collect::<Vec<_>>(), &mut report);
        report.findings.len()
    }

    #[test]
    fn each_shape_is_found_once() {
        for text in [HEADED, SUMMED, DOTTED] {
            assert_eq!(count(text), 1, "{text}");
        }
    }

    #[test]
    fn shapes_flux_accepts_are_left_alone() {
        assert_eq!(count(&HEADED.replace("matches!(text.get(..2), Some(&[0x5C, 0x5C | 0x2F]))", "text.starts_with(&[0x5C, 0x5C])")), 0);
        assert_eq!(count(&DOTTED.replace(".any(|unit| *unit == 0x2E)", ".count() > 0")), 0);
        assert_eq!(count("    if data.get(..2) != Some(&[0xFF, 0xD8]) {"), 0);
        // 腕が値を返す形、if の無い形、別の変数、別の関数。
        assert_eq!(count(&SUMMED.replace("length = padded", "other = padded").replace("Ok([_, parts]) => other", "Ok([_, parts]) => length")), 0);
        assert_eq!(count(&SUMMED.replace("=> length = padded(length, u32::from(size))", "=> drop(size)")), 0);
        assert_eq!(count(&SUMMED.replace("if list != 0 {", "{")), 0);
        assert_eq!(count(&SUMMED.replace("    for list in lists {", "}\n\nfn other() {\n    for list in lists {")), 0);
    }
}
