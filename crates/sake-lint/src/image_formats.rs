//! WIC の画素の形式は、全て Windows 実機の測定を持つ。
//!
//! 形式の間の変換は、値の丸めや透明度の扱いが形式の組ごとに違い、公開の文書からは決まらない。crates/sake-image の
//! `Format::ALL` へ形式を足すだけでは、その形式の変換は Windows と照らさないまま動く。ここは、`Format::ALL` の数と
//! 測定のゲストの形式の表 (guest/wic.h の `FORMATS` と表の行) の数が同じで、guest/wicconvert.golden が、表の全ての形式について
//! 変換できるかの行 (先の形式の数だけの 0 と 1) を持つことを確かめる。

use crate::{Repo, Report, Rule};

/// 形式の一覧。
const FORMAT: &str = "crates/sake-image/src/format.rs";
/// 測定のゲストの形式の表。
const TABLE: &str = "guest/wic.h";
/// 変換を実機で測った出力。
const GOLDEN: &str = "guest/wicconvert.golden";

/// `text` の `head` で始まる行の、`head` の後の数。
fn number(text: &str, head: &str) -> Option<usize> {
    let rest = text.lines().find_map(|line| line.trim_start().strip_prefix(head))?;
    rest.split(|unit: char| !unit.is_ascii_digit()).next()?.parse().ok()
}

/// 形式の表の行の名前 (`{"名前", GUID, ビット数},`)。
fn names(text: &str) -> Vec<&str> {
    let Some((_, table)) = text.split_once("formats[FORMATS] = {") else { return Vec::new() };
    let table = table.split("\n};").next().unwrap_or_default();
    table.lines().filter_map(|line| line.trim_start().strip_prefix("{\"")?.split_once('"').map(|(name, _)| name)).collect()
}

/// 形式の数がそろい、全ての形式を実機で測っている。
fn image_formats(repo: &Repo, report: &mut Report) {
    for path in [FORMAT, TABLE, GOLDEN] {
        if !repo.has(path) {
            report.add(path, 1, "WIC の形式の一覧と測定がそろわない (ファイルが無い)");
            return;
        }
    }
    let Some(count) = number(repo.text(FORMAT), "pub const ALL: [Format; ") else {
        report.add(FORMAT, 1, "`Format::ALL` の数が読めない");
        return;
    };
    let table = names(repo.text(TABLE));
    if number(repo.text(TABLE), "#define FORMATS ") != Some(count) || table.len() != count {
        report.add(TABLE, 1, format!("測定のゲストの形式は {} 個で、`Format::ALL` の {count} 個と違う (測っていない形式がある)", table.len()));
    }
    let golden = repo.text(GOLDEN);
    for name in table {
        let head = format!("{name}=");
        let measured = golden.lines().any(|line| line.trim_end().strip_prefix(&head).is_some_and(|bits| bits.len() == count && bits.bytes().all(|bit| matches!(bit, b'0' | b'1'))));
        if !measured {
            report.add(GOLDEN, 1, format!("形式 `{name}` から {count} 個の形式への変換を測った行が無い"));
        }
    }
}

/// 自己試験: 測らないまま形式を足す。
fn unmeasured(repo: &mut Repo) {
    repo.edit(FORMAT, |text| text.replace("pub const ALL: [Format; 23] = [", "pub const ALL: [Format; 24] = [\n        Format::Bgr101010,"));
}

/// 自己試験: 測定のゲストの表から形式を落とす。
fn dropped(repo: &mut Repo) {
    repo.edit(TABLE, |text| text.replace("    {\"rgb48\", WIC_FORMAT(0x15), 48},\n", ""));
}

/// 自己試験: 実機の記録が、一つの形式の行を欠く。
fn unrecorded(repo: &mut Repo) {
    repo.edit(GOLDEN, |text| text.replace("\npbgra=1", "\nother=1"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "image-formats",
    kind: crate::Kind::Ledger,
    about: "WIC の画素の形式 (sake-image の Format::ALL) は全て、測定のゲストの表 (guest/wic.h) と Windows 実機の記録 (guest/wicconvert.golden) を持つ",
    check: image_formats,
    breaks: &[unmeasured, dropped, unrecorded],
};
