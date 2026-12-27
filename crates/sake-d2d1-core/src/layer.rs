//! レイヤー (CreateLayer と PushLayer) の引数の読み方と濃さ (guest/d2dlayer.golden)。

use sake_vector::image::Area;
use sake_vector::blend::{byte, share};
use sake_vector::cover::Edges;
use sake_vector::matrix::Matrix;
use sake_vector::real::Real;

#[cfg(test)]
mod tests;

/// D2D1_LAYER_PARAMETERS の語の数。
pub const WORDS: usize = 15;

/// D2D1_LAYER_PARAMETERS。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameters {
    /// 中身の範囲 (左、上、右、下)。
    pub bounds: [Real; 4],
    /// 覆う図形 (無ければ 0)。
    pub mask: u32,
    /// 範囲と図形の縁の滑らかさ (D2D1_ANTIALIAS_MODE)。
    pub antialias: u32,
    /// 図形を移す行列。
    pub place: Matrix,
    /// 濃さ。
    pub opacity: Real,
    /// 不透明度のブラシ (無ければ 0)。
    pub brush: u32,
    /// D2D1_LAYER_OPTIONS。
    pub options: u32,
}

/// 範囲の描き方を測っていない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

impl Parameters {
    /// 構造体の語から読む。
    ///
    /// # 契約
    /// - 後: 欄の順の値 @test(sake_d2d1_core::layer::tests::the_words_are_the_fields_in_order)
    #[must_use]
    pub fn read(words: [u32; WORDS]) -> Parameters {
        let [left, top, right, bottom, mask, antialias, a, b, c, d, x, y, opacity, brush, options] = words;
        Parameters { bounds: [left, top, right, bottom].map(Real::from_bits), mask, antialias, place: [a, b, c, d, x, y].map(Real::from_bits), opacity: Real::from_bits(opacity), brush, options }
    }

    /// 版と滑らかさの指定が、ある値か。
    ///
    /// # 契約
    /// - 後: どちらも 1 以下なら `true`。他の PushLayer は E_INVALIDARG @test(sake_d2d1_core::layer::tests::only_the_two_modes_are_known) @test(sake::guests d2dlayer::the_default_host_matches_windows)
    #[must_use]
    pub const fn known(&self) -> bool {
        self.options <= 1 && self.antialias <= 1
    }

    /// 中身の範囲。端を並べ直し、切らないなら `None`。
    ///
    /// # 契約
    /// - 拒む: NaN か片方だけ無限の端と、図形の無いときに片方の向きだけ全ての広さは [`Unmeasured`]
    /// - 後: 並べ直した範囲。両方の向きが全ての広さか、図形があってどちらかがそうなら `None` @test(sake_d2d1_core::layer::tests::bounds_are_sorted_or_open) @test(sake::guests d2dlayer::the_default_host_matches_windows)
    pub fn content(&self) -> Result<Option<Edges>, Unmeasured> {
        let [left, top, right, bottom] = self.bounds;
        let across = Span::of(left, right);
        let down = Span::of(top, bottom);
        if across == Span::Wide && down == Span::Wide {
            return Ok(None);
        }
        if self.mask != 0 && (across == Span::Wide || down == Span::Wide) {
            return Ok(None);
        }
        if let Span::Bounded(left, right) = across && let Span::Bounded(top, bottom) = down {
            return Ok(Some([left, top, right, bottom]));
        }
        Err(Unmeasured)
    }
}

/// 一つの向きの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
    /// -FLT_MAX から +FLT_MAX を含む。
    Wide,
    /// 有限の端の小さい方と大きい方。
    Bounded(Real, Real),
    /// NaN か、片方だけの無限。
    Odd,
}

impl Span {
    /// 端 `first` と `second` の範囲。
    fn of(first: Real, second: Real) -> Span {
        let (low, high) = (first.smaller(second), first.larger(second));
        let most = Real::of(f32::MAX);
        if low.at_most(-most) && most.at_most(high) {
            Span::Wide
        } else if first.is_finite() && second.is_finite() {
            Span::Bounded(low, high)
        } else {
            Span::Odd
        }
    }
}

/// 大きさ `size` のレイヤーを、画素の範囲 `area` に使った後の大きさ。
///
/// # 契約
/// - 後: 範囲を二画素の格子に広げた幅か高さが `size` を超えれば、その幅と高さ。範囲が空か、どちらも超えなければ `size` @test(sake_d2d1_core::layer::tests::a_layer_is_remade_when_it_is_too_small) @test(sake::guests d2dlayer::the_default_host_matches_windows)
#[must_use]
pub fn grown([width, height]: [Real; 2], area: Area) -> [Real; 2] {
    if area.left >= area.right || area.top >= area.bottom {
        return [width, height];
    }
    let [across, down] = [even(area.left, area.right), even(area.top, area.bottom)];
    if width.below(across) || height.below(down) { [across, down] } else { [width, height] }
}

/// 画素 `low` から `high` の前までを、偶数の位置に広げた長さ。
fn even(low: u32, high: u32) -> Real {
    let length = high.saturating_add(high % 2).saturating_sub(low - low % 2);
    Real::from_int(length.min(i32::MAX.cast_unsigned()).cast_signed())
}

/// レイヤーの濃さ `layer` と、単色の不透明度のブラシの透けと濃さ `brush` の、濃さのバイト。
///
/// # 契約
/// - 後: それぞれを 0 から 1 に収め、ブラシの透けと濃さ、レイヤーの濃さの順に掛けて、255 を掛けて最も近いバイト @test(sake_d2d1_core::layer::tests::opacity_stays_in_a_byte) @test(sake::guests d2dlayer::the_default_host_matches_windows)
#[must_use]
pub fn opacity(layer: Real, brush: Option<[Real; 2]>) -> u8 {
    let kept = match brush {
        Some([alpha, strength]) => share(alpha) * share(strength),
        None => Real::ONE,
    };
    byte(kept * share(layer))
}
