//! 整数の位置へ置いたビットマップの画素を、描画先の画素と重ねる (ID2D1DeviceContext::DrawImage)。
//!
//! 絵の外は透けた黒で、範囲の全ての画素を重ね方の式に通す (guest/d2dimage.golden)。BOUNDED_SOURCE_COPY だけは、描く範囲の外の
//! 画素を通さない (guest/d2dcomposite.golden)。

use sake_geom::Point;
use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_save::Save;

use super::image::{Area, Image, Pixel};

#[cfg(test)]
mod tests;

/// 重ねる二つの画素の透け。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alphas {
    /// 元の透け。
    pub source: u8,
    /// 先の透け。
    pub under: u8,
}

/// 重ね方 (D2D1_COMPOSITE_MODE)。画素は透けを掛けた値で、答えは `(S * Fa + D * Fb) / 255` を丸めた値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Composite {
    /// SOURCE_OVER。
    Over,
    /// DESTINATION_OVER。
    DestinationOver,
    /// SOURCE_IN。
    SourceIn,
    /// DESTINATION_IN。
    DestinationIn,
    /// SOURCE_OUT。
    SourceOut,
    /// DESTINATION_OUT。
    DestinationOut,
    /// SOURCE_ATOP。
    SourceAtop,
    /// DESTINATION_ATOP。
    DestinationAtop,
    /// XOR。
    Xor,
    /// PLUS。
    Plus,
    /// SOURCE_COPY。
    SourceCopy,
    /// BOUNDED_SOURCE_COPY。
    BoundedCopy,
    /// MASK_INVERT。
    MaskInvert,
}

impl Composite {
    /// 番号順の重ね方。番号は D2D1_COMPOSITE_MODE と同じ。
    pub const ALL: [Composite; 13] = [
        Composite::Over,
        Composite::DestinationOver,
        Composite::SourceIn,
        Composite::DestinationIn,
        Composite::SourceOut,
        Composite::DestinationOut,
        Composite::SourceAtop,
        Composite::DestinationAtop,
        Composite::Xor,
        Composite::Plus,
        Composite::SourceCopy,
        Composite::BoundedCopy,
        Composite::MaskInvert,
    ];

    /// 透けが `alphas` の元と先に掛ける重み。MASK_INVERT の色の元の重みは値ごとに違う ([`Composite::mix`])。
    ///
    /// # 契約
    /// - 後: Porter-Duff の式の重み (PLUS はどちらも 255) @test(sake_vector::blit::tests::a_transparent_source_keeps_or_clears) @test(sake::guests d2dimage::the_default_host_matches_windows)
    #[must_use]
    pub const fn weights(self, alphas: Alphas) -> [u8; 2] {
        let Alphas { source: sa, under: da } = alphas;
        match self {
            Composite::Over | Composite::MaskInvert => [255, 255_u8.saturating_sub(sa)],
            Composite::DestinationOver => [255_u8.saturating_sub(da), 255],
            Composite::SourceIn => [da, 0],
            Composite::DestinationIn => [0, sa],
            Composite::SourceOut => [255_u8.saturating_sub(da), 0],
            Composite::DestinationOut => [0, 255_u8.saturating_sub(sa)],
            Composite::SourceAtop => [da, 255_u8.saturating_sub(sa)],
            Composite::DestinationAtop => [255_u8.saturating_sub(da), sa],
            Composite::Xor => [255_u8.saturating_sub(da), 255_u8.saturating_sub(sa)],
            Composite::Plus => [255, 255],
            Composite::SourceCopy | Composite::BoundedCopy => [255, 0],
        }
    }

    /// 描く物の外の画素を変えないか。
    ///
    /// # 契約
    /// - 後: 透けた元の先の重みが 255 か、描く範囲の外を通さない BOUNDED_SOURCE_COPY なら `true` @test(sake_vector::blit::tests::a_transparent_source_keeps_or_clears)
    #[must_use]
    pub const fn bounded(self) -> bool {
        let [_, under] = self.weights(Alphas { source: 0, under: 255 });
        under == 255 || matches!(self, Composite::BoundedCopy)
    }

    /// 元の画素 `source` と先の画素 `under` を重ねた画素。
    ///
    /// # 契約
    /// - 後: 四つの値それぞれの重みの和を 255 で割って丸め、255 で止めた値。MASK_INVERT は、色の元の重みが 255 - 先の値で、
    ///   透けは先のまま @test(sake_vector::blit::tests::copies_and_overs_are_exact) @test(sake_vector::blit::tests::mask_invert_keeps_the_alpha) @test(sake::guests d2dcomposite::the_default_host_matches_windows)
    #[must_use]
    pub fn mix(self, source: Pixel, under: Pixel) -> Pixel {
        let [_, _, _, sa] = source;
        let [_, _, _, da] = under;
        let [fa, fb] = self.weights(Alphas { source: sa, under: da }).map(u32::from);
        let inverting = matches!(self, Composite::MaskInvert);
        core::array::from_fn(|at| {
            let [s, d] = [source, under].map(|pixel| u32::from(pixel.get(at).copied().absent(Absent::PastEnd, 0)));
            if inverting && at == 3 {
                return u8::clamped(d);
            }
            let fa = if inverting { 255_u32.saturating_sub(d) } else { fa };
            let sum = s.saturating_mul(fa).saturating_add(d.saturating_mul(fb));
            u8::clamped(sum.saturating_add(127).wrapping_div(255))
        })
    }
}

/// 整数の位置へ置くビットマップ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Blit {
    /// ビットマップの画素 (描画先と同じ並びの、透けを掛けた値)。
    pub image: Image,
    /// ビットマップの画素 (0, 0) が重なる描画先の画素。
    pub origin: [i32; 2],
    /// 描くビットマップの画素の範囲の左、上、右、下。ビットマップの外は透けた黒。
    pub part: [i32; 4],
    /// 重ね方。
    pub composite: Composite,
    /// 重ねる描画先の範囲。
    pub area: Area,
}

impl Blit {
    /// 描画先の画素 `at` のビットマップの上の位置。描く範囲の外は `None`。
    fn texel(&self, at: Point<u32>) -> Option<(i32, i32)> {
        let [left, top, right, bottom] = self.part;
        let [x, y] = self.origin;
        let (px, py) = i32::try_from(at.x).ok().zip(i32::try_from(at.y).ok())?;
        let (u, v) = (px.saturating_sub(x), py.saturating_sub(y));
        (u >= left && u < right && v >= top && v < bottom).then_some((u, v))
    }

    /// 描画先の画素 `at` が描く範囲の中か。
    fn covers(&self, at: Point<u32>) -> bool {
        self.texel(at).is_some()
    }

    /// 描画先の画素 `at` に重ねる元の画素。
    ///
    /// # 契約
    /// - 後: `part` の中でビットマップの中ならその画素、他は透けた黒 @test(sake_vector::blit::tests::outside_the_part_is_transparent)
    #[must_use]
    pub fn source(&self, at: Point<u32>) -> Pixel {
        let held = self.texel(at).and_then(|(u, v)| u32::try_from(u).ok().zip(u32::try_from(v).ok()));
        held.and_then(|(x, y)| self.image.color(Point { x, y })).absent(Absent::PastEnd, [0; 4])
    }

    /// `target` の範囲の全ての画素に重ねる。
    ///
    /// # 契約
    /// - 後: 画素ごとに [`Composite::mix`]。BOUNDED_SOURCE_COPY は描く範囲の外を通さない @test(sake::guests d2dimage::the_default_host_matches_windows) @test(sake::guests d2dcomposite::the_default_host_matches_windows)
    pub fn lay(&self, target: &mut Image) {
        for (x, y) in self.area.places() {
            let at = Point { x, y };
            if self.composite == Composite::BoundedCopy && !self.covers(at) {
                continue;
            }
            if let Some(under) = target.color(at) {
                target.paint(at, self.composite.mix(self.source(at), under));
            }
        }
    }
}
