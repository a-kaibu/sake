//! Flux が止まった、選んだ値の分け方と、繰り返しの実装 (OpenGL の形を描く計算、sake-gl の shape)。
//!
//! - 二重の並びを flat_map と map で組にして、組の形の閉包の filter で絞る: projections.rs が「ambiguous substitution」で
//!   止まった (円の標本を数える、dot.rs)。二重の for 文と if で数える。
//! - `Option` の組の並びを let else の型紙で一度に分ける (`let [Some((a, p)), Some((b, q))] = .. else`): fold_unfold.rs が
//!   「invalid downcast」で止まった (角を並べ替える、polygon.rs)。並べ替える関数が組のまま返す。
//! - 欄の `Option` の組を、条件付きの腕で分ける (`match self.held { Some((from, value)) if from == y => ..`): 「error jumping to
//!   join point」で止まった (前の行の値、fill.rs)。欄を構造体にし、filter で選んでから if let で分ける。
//! - 欄を進める `Iterator` を自分の型に実装する: Iterator の事後条件を証明できず止まった (三角形の行、fill.rs)。
//!   `Option` を返すメソッドにして while let で回す。

use crate::{Repo, Report};

/// 行 `line` と次の行 `after` の形の、止まる理由。
///
/// # 契約
/// - 後: 止まる形なら、その理由
fn stuck(line: &str, after: &str) -> Option<&'static str> {
    let code = line.trim_start();
    if code.split_once(".flat_map(|").is_some_and(|(_, rest)| rest.split_once(".map(move |").is_some_and(|(_, rest)| rest.contains(".filter(|("))) {
        return Some("flat_map と map で組にした並びを組の形の閉包の filter で絞ると Flux が ICE で止まる (ambiguous substitution。二重の for 文と if で書く)");
    }
    if code.starts_with("let [Some((") && code.contains(" else {") {
        return Some("Option の組の並びを let else の型紙で一度に分けると Flux が ICE で止まる (invalid downcast。組のまま返す関数にする)");
    }
    let field = code.split_once("match self.").and_then(|(_, rest)| rest.strip_suffix(" {")).is_some_and(|path| path.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.'));
    // 組の値を見る条件だけ。組と関わらない一つの名前の条件は止まらない (sake-win64 の unwind/info.rs)。
    let tests = after.split_once(")) if ").and_then(|(_, rest)| rest.split_once(" =>")).is_some_and(|(guard, _)| guard.contains(' '));
    if field && after.trim_start().starts_with("Some((") && tests {
        return Some("欄の Option の組を条件付きの腕で分けると Flux が止まる (error jumping to join point。欄を構造体にし、filter で選んでから if let で分ける)");
    }
    if code.starts_with("impl Iterator for ") {
        return Some("Iterator を自分の型に実装すると Flux が事後条件を証明できずに止まる (Option を返すメソッドにして while let で回す)");
    }
    None
}

/// `lines` の、Flux が止まる分け方を報告する。
///
/// # 契約
/// - 後: 止まる形の行ごとに違反を一つ足す
pub(super) fn check(path: &str, lines: &[&str], report: &mut Report) {
    for (at, (line, after)) in lines.iter().zip(lines.iter().skip(1).chain([&""])).enumerate() {
        if let Some(why) = stuck(line, after) {
            report.add(path, at.saturating_add(1), why);
        }
    }
}

/// 足す先。
const TARGET: &str = "crates/sake-gl/src/shape/dot.rs";

/// 自己試験: 二重の標本を組にして filter で絞る。
pub(super) fn paired_samples(repo: &mut Repo) {
    repo.edit(TARGET, |text| format!("{text}\nfn broken(all: &[i64]) -> usize {{ all.iter(){}a| all.iter().map(move |b| (*a, *b))).filter(|(a, b)| a < b).count() }}\n", ".flat_map(|"));
}

/// 自己試験: 組の Option の並びを let else で分ける。
pub(super) fn taken_apart(repo: &mut Repo) {
    repo.edit(TARGET, |text| format!("{text}\nfn broken(all: [Option<(u8, u8)>; 2]) -> u8 {{\n    {}(a, _)), Some((b, _))] = all else {{ return 0 }};\n    a.max(b)\n}}\n", "let [Some("));
}

/// 自己試験: 欄の組を条件付きの腕で分ける。
pub(super) fn guarded_field(repo: &mut Repo) {
    repo.edit(TARGET, |text| format!("{text}\nimpl Disc {{\n    fn broken(&self) -> u8 {{\n        {}held {{\n            Some((at, value)) if at == 0 => value,\n            _ => 0,\n        }}\n    }}\n}}\n", "match self."));
}

/// 自己試験: 自分の型の Iterator。
pub(super) fn own_iterator(repo: &mut Repo) {
    repo.edit(TARGET, |text| format!("{text}\n{} Disc {{\n    type Item = u8;\n    fn next(&mut self) -> Option<u8> {{ None }}\n}}\n", "impl Iterator for"));
}

#[cfg(test)]
mod tests {
    use super::stuck;

    #[test]
    fn only_the_stuck_shapes_are_found() {
        for (first, second, is_stuck) in [
            ("match self.held {", "Some((a, b)) if a == 1 => b,", true),
            ("match self.held {", "Some((a, b)) => b,", false),
            ("match self.held {", "Some((a, b)) if set => b,", false),
            ("match self.held.map(double) {", "Some((a, b)) if a == 1 => b,", false),
            ("match held {", "Some((a, b)) if a == 1 => b,", false),
        ] {
            assert_eq!(stuck(first, second).is_some(), is_stuck, "{first} {second}");
        }
        assert!(stuck("let [Some(a), Some(b)] = all else { return };", "").is_none());
        assert!(stuck("all.iter().flat_map(|a| a.iter().map(move |b| (a, b))).collect()", "").is_none());
    }
}
