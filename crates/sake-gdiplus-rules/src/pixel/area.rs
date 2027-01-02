//! `GdipCloneBitmapArea` の長方形と、写しの印の決まり (guest/gdipcba.golden)。

use sake_geom::Size;
use sake_vector::real::Real;

use super::format::PixelFormat;
use crate::loaded::RawFormat;

/// 写したい長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// 左端。
    pub x: i32,
    /// 上端。
    pub y: i32,
    /// 幅。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

/// 実数の左上と大きさを画素の数にする。非数があれば `None`。
///
/// # 契約
/// - 後: それぞれ 0.5 を足して切り下げた値 @proptest(sake_gdiplus_rules::pixel::area::tests::a_side_rounds_half_up)
#[must_use]
pub fn rounded(values: [Real; 4]) -> Option<Wanted> {
    let round = |value: Real| (value + Real::of(0.5)).floored();
    values.into_iter().all(Real::is_finite).then(|| {
        let [x, y, width, height] = values.map(round);
        Wanted { x, y, width, height }
    })
}

/// 大きさ `size` の絵の中の長方形 `wanted` の `[x, y, 幅, 高さ]`。はみ出すか空なら `None`。
///
/// # 契約
/// - 後: 答えは絵に収まる空でない長方形 @proptest(sake_gdiplus_rules::pixel::area::tests::a_kept_area_is_inside)
#[must_use]
pub fn within(size: Size<u32>, Wanted { x, y, width, height }: Wanted) -> Option<[u32; 4]> {
    let [x, y, width, height] = [u32::try_from(x).ok()?, u32::try_from(y).ok()?, u32::try_from(width).ok()?, u32::try_from(height).ok()?];
    let fits = |at: u32, side: u32, most: u32| side > 0 && at.checked_add(side).is_some_and(|end| end <= most);
    (fits(x, width, size.width) && fits(y, height, size.height)).then_some([x, y, width, height])
}

/// 写す元の絵。
#[derive(Clone, Copy, Debug)]
pub struct Copied {
    /// 元の画素の形式。
    pub from: PixelFormat,
    /// 写しの画素の形式。
    pub to: PixelFormat,
    /// 元の `GdipGetImageFlags`。
    pub flags: u32,
    /// 元の形式の GUID の種類。
    pub raw: RawFormat,
    /// ファイルか流れから読んだ絵か。
    pub loaded: bool,
    /// 読んだ後に画素かパレットを書いたか。
    pub written: bool,
    /// 絵の全体を写すか。
    pub whole: bool,
}

/// 写しの作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duplicate {
    /// 画素を分け合う写し。印も元の形式も同じ。
    Shared,
    /// 画素を形式 `to` へ直した新しい絵。
    Turned {
        /// 写しの `GdipGetImageFlags`。
        flags: u32,
        /// 写しの元の形式。
        raw: RawFormat,
    },
}

/// 写しの作り方。測っていない組み合わせは `None`。
///
/// # 契約
/// - 後: 全体を同じ形式で写せば分け合う。他は 24 ビットと 32 ビットの色へだけ直す。読んだ絵は、全体なら印と元の形式を引き継ぎ、
///   一部なら写しの形式の印でメモリの絵。作った絵は元の形式の印でメモリの絵 (guest/gdipcba.golden) @proptest(sake_gdiplus_rules::pixel::area::tests::a_duplicate_follows_the_origin)
#[must_use]
pub fn duplicate(source: Copied) -> Option<Duplicate> {
    let Copied { from, to, flags, raw, loaded, written, whole } = source;
    if whole && from == to {
        return Some(Duplicate::Shared);
    }
    let colors = matches!(to, PixelFormat::Rgb24 | PixelFormat::Rgb32 | PixelFormat::Argb32 | PixelFormat::Pargb32);
    let measured = matches!(from, PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8 | PixelFormat::Rgb24 | PixelFormat::Rgb32 | PixelFormat::Argb32 | PixelFormat::Pargb32);
    if !colors || !measured {
        return None;
    }
    match (loaded, written) {
        (true, false) if whole => Some(Duplicate::Turned { flags, raw }),
        (true, false) => Some(Duplicate::Turned { flags: to.image_flags(), raw: RawFormat::Memory }),
        (false, _) if flags == from.image_flags() => Some(Duplicate::Turned { flags, raw: RawFormat::Memory }),
        (true, true) | (false, _) => None,
    }
}

#[cfg(test)]
mod tests;
