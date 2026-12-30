//! 置き方と拾い方が決まった後で、測っていない組み合わせを断る。

use sake_gdiplus_rules::paint::fraction::at_least_half;
use sake_gdiplus_rules::paint::sample::Span;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_geom::Size;
use sake_vector::real::Real;

use super::placed::Sampling;
use sake_gdiplus_rules::attributes::Adjust;
use crate::cases::GdiplusCase;

/// 描こうとしている絵の形。
#[derive(Clone, Copy)]
pub(super) struct Drawn<'a> {
    /// 絵の画素。
    pub(super) plane: Plane,
    /// 元の範囲の大きさ。
    pub(super) extent: Size<u32>,
    /// 色の変え方。
    pub(super) adjust: Option<&'a Adjust>,
    /// 画素の拾い方。
    pub(super) sampling: Sampling,
    /// 軸に沿って置くときの、横と縦の対応。
    pub(super) spans: Option<(Span, Span)>,
    /// 元の範囲が絵の全体か。
    pub(super) whole: bool,
    /// 整数でない大きさで描くなら、幅と高さ。
    pub(super) fraction: Option<[Real; 2]>,
}

/// 測っていない組み合わせなら、断る理由。
pub(super) fn refused(Drawn { plane, extent, adjust, sampling, spans, whole, fraction }: Drawn<'_>) -> Option<GdiplusCase> {
    // 色の変え方を指定できるのは、指定と一緒に測った並びだけ。番号の色の絵と 555・48・64 ビットの絵は測っていない。
    let adjustable = matches!(plane.format, PixelFormat::Argb32 | PixelFormat::Pargb32 | PixelFormat::Rgb32 | PixelFormat::Rgb24 | PixelFormat::Rgb565 | PixelFormat::Argb1555);
    let plain = matches!(plane.format, PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8 | PixelFormat::Rgb555 | PixelFormat::Rgb48 | PixelFormat::Argb64 | PixelFormat::Pargb64);
    if !(adjustable || plain && adjust.is_none()) {
        return Some(GdiplusCase::ImageSource);
    }
    // 最近傍の折り返しで元の範囲の外の行に出る形は、元の範囲が絵の全体のときだけ測れた規則に合う。
    let folds = adjust.is_some_and(|adjust| adjust.wrap().is_some());
    let strays = folds && sampling == Sampling::Nearest && !whole && spans.is_some_and(|(_, down)| down.strays());
    // 整数でない大きさの双線形で半分より小さく縮める形は、記録と合わない。
    let shrunk = sampling == Sampling::Bilinear && fraction.is_some_and(|size| !at_least_half(size, extent));
    (strays || shrunk).then_some(GdiplusCase::ImageSampling)
}
