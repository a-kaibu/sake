//! グラデーションの筆の混ぜ方の計算。
//!
//! 線のグラデーションは並びをそのまま持ち、道のグラデーションは裏返して ([`Blend::through_mirror`]) 持つ。

use sake_save::Save;
use sake_vector::real::{Double, Real, bell};

use crate::status::Status;

/// 並びの端の位置の、0 と 1 からの差の境 (2^-23)。
const SLIP: Real = Real::from_bits(0x3400_0000);
/// 255。
const LAST_STEP: Real = Real::from_bits(0x437f_0000);

/// グラデーションの筆の色の混ぜ方。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Blend {
    /// 位置を持たない一つの係数。
    #[save(1)]
    One(#[save(1)] Real),
    /// 係数と位置の並び (二つ以上)。
    #[save(2)]
    Factors(#[save(1)] Vec<(Real, Real)>),
    /// 色と位置の並び (二つ以上)。筆の色の代わりに使う。
    #[save(3)]
    Colors(#[save(1)] Vec<(u32, Real)>),
}

/// 並び `pairs` の端の位置が 0 と 1 か。
///
/// # 契約
/// - 後: 初めの位置の 0 との差と、終わりの位置の 1 との差の大きさが、どちらも [`SLIP`] より大きくなければ真 (NaN も真)。間の位置は確かめない @test(sake::guests gdipblend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はゲストの値でどの値でも
fn spans<T>(pairs: &[(T, Real)]) -> bool {
    let off = |pair: Option<&(T, Real)>, end: Real| pair.is_some_and(|(_, place)| SLIP.below((*place - end).abs()));
    !off(pairs.first(), Real::ZERO) && !off(pairs.last(), Real::ONE)
}

impl Blend {
    /// 係数と位置の並び `pairs` の混ぜ方 (GdipSetLineBlend)。
    ///
    /// # 契約
    /// - 拒む: 並びが空か、二つ以上で端の位置が 0 と 1 でなければ InvalidParameter @kani(gdiplus_line_short_blends)
    /// - 後: 一つなら位置を捨てる。値は確かめない @test(sake::guests gdipblend::the_default_host_matches_windows)
    pub fn of_factors(pairs: Vec<(Real, Real)>) -> Result<Blend, Status> {
        match pairs.as_slice() {
            [(factor, _)] => Ok(Blend::One(*factor)),
            [_, _, ..] if spans(&pairs) => Ok(Blend::Factors(pairs)),
            [] | [_, _, ..] => Err(Status::InvalidParameter),
        }
    }

    /// 係数のビット列と位置の並び `pairs` の混ぜ方。
    pub fn of_factor_words(pairs: Vec<(u32, Real)>) -> Result<Blend, Status> {
        Blend::of_factors(pairs.into_iter().map(|(factor, place)| (Real::from_bits(factor), place)).collect())
    }

    /// 色と位置の並び `pairs` の混ぜ方 (GdipSetLinePresetBlend)。
    ///
    /// # 契約
    /// - 拒む: 並びが二つより短いか、端の位置が 0 と 1 でなければ InvalidParameter @kani(gdiplus_line_short_blends)
    /// - 後: その並び @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色と位置はゲストの値でどの値でも
    pub fn of_colors(pairs: Vec<(u32, Real)>) -> Result<Blend, Status> {
        if pairs.len() >= 2 && spans(&pairs) { Ok(Blend::Colors(pairs)) } else { Err(Status::InvalidParameter) }
    }

    /// `focus` で高さ `scale` になり、両端で 0 になる三角の混ぜ方 (GdipSetLineLinearBlend)。
    ///
    /// # 契約
    /// - 拒む: `focus` か `scale` が 0 より小さいか 1 より大きければ InvalidParameter
    /// - 後: `focus` が端なら二つ、他は三つの並び。NaN の `focus` は 0 と同じ @test(sake::guests gdipblend::the_default_host_matches_windows)
    pub fn triangle(focus: Real, scale: Real) -> Result<Blend, Status> {
        let pairs = match Focus::of(focus, scale)? {
            Focus::Start => vec![(scale, Real::ZERO), (Real::ZERO, Real::ONE)],
            Focus::End => vec![(Real::ZERO, Real::ZERO), (scale, Real::ONE)],
            Focus::Within => vec![(Real::ZERO, Real::ZERO), (scale, focus), (Real::ZERO, Real::ONE)],
        };
        Ok(Blend::Factors(pairs))
    }

    /// `focus` で高さ `scale` になる釣鐘の混ぜ方 (GdipSetLineSigmaBlend)。
    ///
    /// # 契約
    /// - 拒む: `focus` か `scale` が 0 より小さいか 1 より大きければ InvalidParameter
    /// - 後: `focus` が端なら片側の 256、他は両側の 511 の並び。NaN の `focus` は 0 と同じ @test(sake::guests gdipblend::the_default_host_matches_windows)
    pub fn sigma(focus: Real, scale: Real) -> Result<Blend, Status> {
        let share = |step: u8| Real::from_int(i32::from(step)) / LAST_STEP;
        let rising = |step: u8| scale * bell(step);
        let falling = |step: u8| scale * bell(u8::MAX.saturating_sub(step));
        let pairs = match Focus::of(focus, scale)? {
            Focus::Start => (0..=u8::MAX).map(|step| (falling(step), share(step))).collect(),
            Focus::End => (0..=u8::MAX).map(|step| (rising(step), share(step))).collect(),
            Focus::Within => {
                let before = (0..u8::MAX).map(|step| (rising(step), focus * Real::from_int(i32::from(step)) / LAST_STEP));
                before.chain((0..=u8::MAX).map(|step| (falling(step), past(focus, step)))).collect()
            }
        };
        Ok(Blend::Factors(pairs))
    }

    /// 並びの数 (GdipGetLineBlendCount)。
    ///
    /// # 契約
    /// - 後: 一つの係数は 1、他は並びの長さ @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はゲストの渡した長さ
    #[must_use]
    pub const fn count(&self) -> usize {
        match self {
            Blend::One(_) => 1,
            Blend::Factors(pairs) => pairs.len(),
            Blend::Colors(pairs) => pairs.len(),
        }
    }

    /// 色の並び。
    #[must_use]
    pub fn colors(&self) -> Option<&[(u32, Real)]> {
        match self {
            Blend::Colors(pairs) => Some(pairs),
            Blend::One(_) | Blend::Factors(_) => None,
        }
    }

    /// 裏返して持ち、読むときにまた裏返した混ぜ方 (道のグラデーション)。
    ///
    /// Windows は並びを逆の順に、位置と係数を 1 から引いて持ち、読むときに同じ計算で戻す。1 から二度引くと、1 の近くにない細かい桁と -0 が
    /// 落ちる。
    ///
    /// # 契約
    /// - 後: 位置と係数を 1 から二度引いた並び。色と、一つだけの係数はそのまま @test(sake::guests gdippgblend::the_default_host_matches_windows)
    #[must_use]
    pub fn through_mirror(self) -> Blend {
        let twice = |value: Real| Real::ONE - (Real::ONE - value);
        match self {
            Blend::One(factor) => Blend::One(factor),
            Blend::Factors(pairs) => Blend::Factors(pairs.into_iter().map(|(factor, place)| (twice(factor), twice(place))).collect()),
            Blend::Colors(pairs) => Blend::Colors(pairs.into_iter().map(|(color, place)| (color, twice(place))).collect()),
        }
    }
}

/// `focus` から 1 までを 255 に分けた `step` 番目の位置。
///
/// # 契約
/// - 後: 倍精度で計算して単精度に丸めた位置。`step` が 0 なら `focus`、255 なら 1 @test(sake::guests gdipblend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 割る数は 0 でない定数
fn past(focus: Real, step: u8) -> Real {
    let start = Double::of(focus);
    let step = Double::of(Real::from_int(i32::from(step))) / Double::of(LAST_STEP);
    (start + (Double::ONE + -start) * step).real()
}

/// 混ぜ方の頂の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// 始め (0)。
    Start,
    /// 終わり (1)。
    End,
    /// 間。
    Within,
}

impl Focus {
    /// 頂の場所 `focus`。高さ `scale` も確かめる。
    ///
    /// # 契約
    /// - 拒む: どちらかが 0 より小さいか 1 より大きければ InvalidParameter @kani(gdiplus_line_focus)
    /// - 後: 0・-0・NaN は始め、1 は終わり、他は間
    pub const fn of(focus: Real, scale: Real) -> Result<Focus, Status> {
        if focus.below(Real::ZERO) || Real::ONE.below(focus) || scale.below(Real::ZERO) || Real::ONE.below(scale) {
            return Err(Status::InvalidParameter);
        }
        if focus.equals(Real::ONE) {
            Ok(Focus::End)
        } else if Real::ZERO.below(focus) {
            Ok(Focus::Within)
        } else {
            Ok(Focus::Start)
        }
    }
}
