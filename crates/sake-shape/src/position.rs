//! GPOS と古い kern の表による、グリフの詰めと、結合する記号の付く位置。

use harfrust::font::{Blob, Font};
use harfrust::{Feature, ShapeOptions, ShaperFont, Script, Tag};

use crate::{Positioning, file_of, filled};

/// 書体の横の寸法の表。記号の位置は前のグリフの送り幅から数える。
#[derive(Clone, Copy, Debug)]
pub struct Horizontal<'a> {
    /// hhea の表。
    pub hhea: Option<&'a [u8]>,
    /// hmtx の表。
    pub hmtx: Option<&'a [u8]>,
}

/// グリフ一つの位置の調整。設計の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// 送り幅へ足す詰め幅。
    pub kern: i32,
    /// 描く位置の、右へのずれ。
    pub right: i32,
    /// 描く位置の、上へのずれ。
    pub up: i32,
}

/// グリフの並び `glyphs` の、用字系 `script` (ISO 15924 の 4 文字) の詰めと記号の位置。
///
/// # 契約
/// - 拒む: harfrust が組み立てられなければ `None`
/// - 後: グリフと同じ数。詰めは kern を掛けた送り幅と掛けない送り幅の差 @test(kerning_and_offsets_keep_the_length) @test(sake::guests dwglyphs::the_default_host_matches_windows)
#[must_use]
pub fn placed(tables: Positioning<'_>, metrics: Horizontal<'_>, script: [u8; 4], glyphs: &[u16]) -> Option<Vec<Placed>> {
    let held = [(*b"GDEF", tables.gdef), (*b"GPOS", tables.gpos), (*b"kern", tables.kern), (*b"hhea", metrics.hhea), (*b"hmtx", metrics.hmtx)];
    let font = Font::new(Blob::from(file_of(&held)?), 0)?;
    let shaper = ShaperFont::new(&font);
    let positions = |features: &[Feature]| {
        let mut buffer = filled(glyphs)?;
        buffer.set_script(Script::from_iso15924_tag(Tag::new(&script)));
        harfrust::shape(&shaper, &mut buffer, ShapeOptions::new().features(features)).ok()?;
        Some(buffer.glyph_positions().to_vec())
    };
    let (with, without) = (positions(&[])?, positions(&[Feature::new(Tag::new(b"kern"), 0, ..)])?);
    (with.len() == glyphs.len() && without.len() == glyphs.len())
        .then(|| with.iter().zip(&without).map(|(on, off)| Placed { kern: on.x_advance.saturating_sub(off.x_advance), right: on.x_offset, up: on.y_offset }).collect())
}

#[cfg(test)]
mod tests;
