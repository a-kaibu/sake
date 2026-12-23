//! Flux が止まった、数の範囲の続け方。
//!
//! - 数の範囲に、閉包の filter と map を一つの行で続ける (`(0..6).filter(|plane| ..).map(|plane| ..)`): projections.rs が
//!   「impossible case reached」で止まった (立っているビットの面を集める、d3d8/pipeline.rs)。一つの filter_map で書く。
//! - スライスの要素ごとに、逆順の範囲を写して広げる (`line.iter().flat_map(|byte| (0..8u32).rev().map(move |bit| ..))`): projections.rs が
//!   「ambiguous substitution」で止まった (白黒の面のビットを並べる、user32/iconinfo.rs)。入れ子の for 文で積む。

use crate::Repo;

/// 一つの行だけで決まる形の、止まる理由。
///
/// # 契約
/// - 後: 止まる形の行なら、その理由
pub(super) fn chained(line: &str) -> Option<&'static str> {
    if line.split_once(".flat_map(|").is_some_and(|(_, rest)| rest.contains(").rev().map(move |")) {
        return Some("要素ごとに逆順の範囲を写して広げると Flux が ICE で止まる (ambiguous substitution。入れ子の for 文で積む)");
    }
    if ranged(line) {
        return Some("数の範囲の閉包の filter の後に map を続けると Flux が ICE で止まる (impossible case reached。一つの filter_map で書く)");
    }
    None
}

/// 数の範囲の filter の後に map を続ける行か。
///
/// # 契約
/// - 後: 括弧に入れた範囲 (関数の引数でない) のすぐ後に「.filter(|」、その後に「.map(|」があるか
fn ranged(line: &str) -> bool {
    let Some((range, rest)) = line.split_once(").filter(|") else { return false };
    range.rsplit_once('(').is_some_and(|(before, range)| range.contains("..") && !before.ends_with(|last: char| last.is_ascii_alphanumeric())) && rest.contains(").map(|")
}

const SPREAD: &str = "
fn broken(line: &[u8]) -> Vec<bool> {
    line.iter().flat_map(|byte| (0..8u32).rev().map(move |bit| byte >> bit & 1 == 1)).collect()
}
";

/// 自己試験: 白黒の面のビットを、要素ごとの逆順の範囲で並べる。
pub(super) fn spread_bits(repo: &mut Repo) {
    repo.append("crates/sake/src/win/user32/iconinfo.rs", SPREAD);
}

const RANGED: &str = "
fn broken(word: u32) -> Vec<u32> {
    (0..6).filter(|plane| word >> plane & 1 != 0).map(|plane| plane * 4).collect()
}
";

/// 自己試験: 立っているビットの面を、範囲の filter と map で集める。
pub(super) fn picked_bits(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3d8/pipeline.rs", RANGED);
}

#[cfg(test)]
mod tests {
    use super::{RANGED, SPREAD, chained};

    #[test]
    fn each_shape_is_found_once() {
        for text in [RANGED, SPREAD] {
            assert_eq!(text.lines().filter_map(chained).count(), 1, "{text}");
        }
    }

    #[test]
    fn shapes_flux_accepts_are_left_alone() {
        // 一つの filter_map、関数の引数の範囲、値を書式にして並べる形。
        assert_eq!(chained("(0..6).filter_map(|plane| (word >> plane & 1 != 0).then(|| plane * 4)).collect()"), None);
        assert_eq!(chained("picture.bytes().zip(0i64..).filter(|(mark, _)| *mark == 1).map(|(_, at)| at)"), None);
        assert_eq!(chained(&["data.iter().map(|byte| format!(\"{byte", ":08b}\")).collect()"].concat()), None);
    }
}
