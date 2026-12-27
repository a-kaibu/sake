//! 字と結合する記号の並びを、合成した一つの字に替える規則。
//!
//! Windows 実機 (guest/dwcluster.golden) に一致する規則: ラテン・ギリシャ・キリル文字の字に続く記号の全てが、書いた順に一つずつ合成でき、
//! 終わりの字を書体が持つときだけ、一つのグリフになる。一つでも合成できなければ、字も記号も別々のグリフのまま。

use super::units::is_selector;

/// 合成の表 (build/compositions.rs が作る、字・記号・合成した字の 2 バイトずつの組)。
static COMPOSITIONS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dwcompositions.bin"));

/// 合成する字と記号の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 字。
    pub base: u32,
    /// 記号。
    pub mark: u32,
}

/// 組の並び `rows` (字と記号の順) の中の、字 `base` と記号 `mark` を合成した字。
///
/// # 契約
/// - 拒む: 組が並びに無ければ `None`
/// - 後: 字と記号の同じ組の、合成した字 @kani(dwrite_compositions)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[must_use]
pub fn made_of(rows: &[[u8; 6]], Pair { base, mark }: Pair) -> Option<u32> {
    let halves = |[a, b, c, d, e, f]: [u8; 6]| (u32::from(u16::from_le_bytes([a, b])), u32::from(u16::from_le_bytes([c, d])), u32::from(u16::from_le_bytes([e, f])));
    let place = rows.partition_point(|row| {
        let (first, second, _) = halves(*row);
        (first, second) < (base, mark)
    });
    let (first, second, made) = halves(*rows.get(place)?);
    (first == base && second == mark).then_some(made)
}

/// 一つのまとまりの文字 `points` を合成した字。異体字の選択は飛ばす。
///
/// # 契約
/// - 拒む: 記号が無いか、合成できない記号が一つでも在れば `None`
/// - 後: 記号を書いた順に全て合成した字 @test(marks_are_composed_in_order) @test(sake::guests dwcluster::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの並びでも (合成できなければ `None`)
#[must_use]
pub fn composed(points: &[u32]) -> Option<u32> {
    let (first, marks) = points.split_first()?;
    let (mut whole, mut any) = (*first, false);
    for mark in marks {
        if !is_selector(*mark) {
            whole = made_of(COMPOSITIONS.as_chunks().0, Pair { base: whole, mark: *mark })?;
            any = true;
        }
    }
    any.then_some(whole)
}

#[cfg(test)]
mod tests;
