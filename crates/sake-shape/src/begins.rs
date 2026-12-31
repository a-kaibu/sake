//! 詰める組の左に立ちうるグリフか。
//!
//! Windows 実機 (guest/dwkern.golden): レイアウトのどれかのグリフが書体の kern の組の初めになれる (GPOS の kern の特徴の組の調整の収める範囲、
//! 特徴の無い書体は kern の表の左の字) 時、DrawGlyphRun に位置ずれの配列を渡す。詰め幅が 0 の並びでも同じ。

use read_fonts::tables::gpos::{Gpos, PairPos, PositionSubtables};
use read_fonts::tables::kern::{Kern, SubtableKind};
use read_fonts::types::{GlyphId, Tag};
use read_fonts::{FontData, FontRead};

use crate::Positioning;

/// グリフの並び `glyphs` のどれかが、詰める組の初めになれるか。
///
/// # 契約
/// - 拒む: 表が読めなければ `None`
/// - 後: GPOS の kern の特徴があればその組の調整の収める範囲に、無ければ kern の表の左の字に、どれかが入るか @test(only_the_first_glyph_of_a_pair_begins_one) @test(sake::guests dwkern::the_default_host_matches_windows)
#[must_use]
pub fn begins_pair(tables: Positioning<'_>, glyphs: &[u16]) -> Option<bool> {
    if let Some(table) = tables.gpos.filter(|table| !table.is_empty()) {
        match by_positioning(table, glyphs)? {
            Positioned::Covered => return Some(true),
            Positioned::Uncovered => return Some(false),
            Positioned::Featureless => {}
        }
    }
    match tables.kern {
        Some(table) => by_pairs(table, glyphs),
        None => Some(false),
    }
}

/// kern の表の形式 0 の組の左の字に、どれかが入るか。
fn by_pairs(table: &[u8], glyphs: &[u16]) -> Option<bool> {
    let kern = Kern::read(FontData::new(table)).ok()?;
    let mut found = false;
    for subtable in kern.subtables() {
        let subtable = subtable.ok()?;
        if !subtable.is_horizontal() {
            continue;
        }
        let SubtableKind::Format0(pairs) = subtable.kind().ok()? else { continue };
        for pair in pairs.pairs() {
            if glyphs.contains(&pair.left().to_u16()) {
                found = true;
            }
        }
    }
    Some(found)
}

/// GPOS の kern の特徴から分かること。
enum Positioned {
    /// どれかのグリフが組の調整の範囲に入る。
    Covered,
    /// 特徴はあるが、どれも入らない。
    Uncovered,
    /// kern の特徴が無い (kern の表を見る)。
    Featureless,
}

/// GPOS の kern の特徴の組の調整の範囲に入るグリフがあるか。
fn by_positioning(table: &[u8], glyphs: &[u16]) -> Option<Positioned> {
    let table = Gpos::read(FontData::new(table)).ok()?;
    let features = table.feature_list().ok()?;
    let lookups = table.lookup_list().ok()?;
    let mut listed = false;
    for record in features.feature_records() {
        if record.feature_tag() != Tag::new(b"kern") {
            continue;
        }
        let feature = record.feature(features.offset_data()).ok()?;
        for index in feature.lookup_list_indices() {
            listed = true;
            let lookup = lookups.lookups().get(usize::from(index.get())).ok()?;
            let PositionSubtables::Pair(subtables) = lookup.subtables().ok()? else { continue };
            for subtable in subtables.iter() {
                let coverage = match subtable.ok()? {
                    PairPos::Format1(found) => found.coverage(),
                    PairPos::Format2(found) => found.coverage(),
                    PairPos::Format3(found) => found.coverage(),
                    PairPos::Format4(found) => found.coverage(),
                }
                .ok()?;
                for glyph in glyphs {
                    if coverage.get(GlyphId::from(*glyph)).is_some() {
                        return Some(Positioned::Covered);
                    }
                }
            }
        }
    }
    Some(if listed { Positioned::Uncovered } else { Positioned::Featureless })
}
