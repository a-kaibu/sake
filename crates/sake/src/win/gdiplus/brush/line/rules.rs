//! 線のグラデーションの筆の計算の規則 (ゲストのメモリに触れない純な関数)。
//!
//! 規則は Windows 実機の格子 (guest/gdipline.golden) から決めた。式の順序は、丸めた後のビットが全ての行で Windows と同じになる形。

use crate::win::gdiplus::matrix::Matrix;
use crate::win::gdiplus::objects::Point;
use crate::win::gdiplus::real::{Double, Real, bell, heading};
use crate::win::gdiplus::status::Status;

/// 線のグラデーションの筆。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct Line {
    /// 色の変わる長方形 (x, y, 幅, 高さ)。
    pub(super) rect: [Real; 4],
    /// 長方形から塗る面への変換。
    pub(super) matrix: Matrix,
    /// 始めと終わりの色 (ARGB)。
    pub(super) colors: [u32; 2],
    /// GdipSetLineGammaCorrection が渡した BOOL のまま。
    pub(super) gamma: u32,
    /// 長方形の外の塗り方 (`GpWrapMode`)。
    pub(super) wrap: u32,
    /// 混ぜ方。
    pub(super) blend: Blend,
}

/// 始めと終わりの色の混ぜ方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Blend {
    /// 位置を持たない一つの係数。
    One(Real),
    /// 係数と位置の並び (二つ以上)。
    Factors(Vec<(Real, Real)>),
    /// 色と位置の並び (二つ以上)。始めと終わりの色の代わりに使う。
    Colors(Vec<(u32, Real)>),
}

/// 長方形の外を塗らない塗り方 (WrapModeClamp)。線のグラデーションには使えない。
const CLAMP: u32 = 4;
/// 二つの座標が近いとされる差の、終わりの座標に対する比の境 (約 10 × 2^-23)。
const NEAR: Real = Real::from_bits(0x35a0_0000);
/// 並びの端の位置の、0 と 1 からの差の境 (2^-23)。
const SLIP: Real = Real::from_bits(0x3400_0000);
/// 90 度。
const RIGHT: Real = Real::from_bits(0x42b4_0000);
/// 180 度。
const HALF_TURN: Real = Real::from_bits(0x4334_0000);
/// 270 度。
const THREE_RIGHTS: Real = Real::from_bits(0x4387_0000);
/// 360 度。
const TURN: Real = Real::from_bits(0x43b4_0000);
/// 45 度。
const DIAGONAL: Real = Real::from_bits(0x4234_0000);
/// 135 度。
const BACKWARD: Real = Real::from_bits(0x4307_0000);
/// 255。
const LAST_STEP: Real = Real::from_bits(0x437f_0000);

/// 角の向きの、横軸から測った四分の一の回り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quarter {
    /// 0 度から 90 度。
    First,
    /// 90 度から 180 度。
    Second,
    /// 180 度から 270 度。
    Third,
    /// 270 度から 360 度。
    Fourth,
}

/// 角 `angle` の四分の一の回りと、その回りの横軸からの角 (度)。
///
/// # 契約
/// - 後: 0 以上 360 未満に直した角の回りと、横軸からの 0 から 90 までの角。360 で割った商が INT に入らない角は直らず、大きい負の角を [`Quarter::Fourth`] に返す。NaN は 0 度 @test(sake::guests gdipline::the_default_host_matches_windows)
fn fold(angle: Real) -> (Quarter, Real) {
    let rest = |size: Real| size - (size / TURN).through_int() * TURN;
    let turned = if Real::ZERO.below(angle) {
        rest(angle)
    } else if angle.below(Real::ZERO) {
        let back = rest(-angle);
        if Real::ZERO.below(back) { TURN - back } else { back }
    } else {
        Real::ZERO
    };
    if turned.below(RIGHT) {
        (Quarter::First, turned)
    } else if turned.below(HALF_TURN) {
        (Quarter::Second, HALF_TURN - turned)
    } else if turned.below(THREE_RIGHTS) {
        (Quarter::Third, turned - HALF_TURN)
    } else {
        (Quarter::Fourth, TURN - turned)
    }
}

/// 長方形 (幅, 高さ) を角 `angle` の向きの線が端から端まで渡る枠の、左上の角と、右と下への辺。長方形の左上 (`x`, `y`) から測る。
///
/// # 契約
/// - 後: 枠は長方形を囲み、右への辺は `angle` の向き @test(sake::guests gdipline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はゲストの値から計算した REAL でどの値でも
#[flux_rs::spec(fn([Double; 4], Real) -> [Point; 3])]
fn frame([x, y, width, height]: [Double; 4], angle: Real) -> [Point; 3] {
    let (quarter, folded) = fold(angle);
    let (sin, cos) = Double::sin_cos_degrees(folded);
    let (reach, up, along, left, top) = match quarter {
        Quarter::First => (width * sin, sin, cos, x, y),
        Quarter::Second => (height * cos, sin, -cos, width + x, y),
        Quarter::Third => (width * sin, -sin, -cos, width + x, height + y),
        Quarter::Fourth => (height * cos, -sin, cos, x, height + y),
    };
    let (depth, length) = (height * cos + width * sin, width * cos + height * sin);
    let origin = Point { x: (up * reach + left).real(), y: (top + -(along * reach)).real() };
    let right = Point { x: (along * length).real(), y: (up * length).real() };
    let below = Point { x: (-depth * up).real(), y: (along * depth).real() };
    [origin, right, below]
}

/// 長方形 `rect` の左上・右上・左下を、角 `angle` の向きの枠の三つの角へ移す行列。`scalable` なら、角を 1 × 1 の正方形で測ってから長方形に
/// 引き伸ばす。
///
/// # 契約
/// - 拒む: [`Matrix::onto`] の拒む長方形は `None`
/// - 後: グラデーションの行列 @test(sake::guests gdipline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はゲストの値から計算した REAL でどの値でも
#[flux_rs::spec(fn([Real; 4], Real, bool) -> Option<Matrix>)]
fn slanted(rect: [Real; 4], angle: Real, scalable: bool) -> Option<Matrix> {
    let [origin, right, below] = if scalable {
        let [x, y, width, height] = rect;
        let [origin, right, below] = frame([Double::ZERO, Double::ZERO, Double::ONE, Double::ONE], angle);
        let stretched = |side: Point| Point { x: width * side.x, y: height * side.y };
        let origin = stretched(origin);
        [Point { x: origin.x + x, y: origin.y + y }, stretched(right), stretched(below)]
    } else {
        frame(rect.map(Double::of), angle)
    };
    let from_origin = |side: Point| Point { x: side.x + origin.x, y: side.y + origin.y };
    Matrix::onto(rect, [origin, from_origin(right), from_origin(below)])
}

/// 二つの座標が近いか。差を終わりの座標 `to` で割った比で比べ、`to` が 0 なら割らない。
///
/// # 契約
/// - 後: 比の大きさが [`NEAR`] より小さければ真。NaN なら偽 @test(sake::guests gdipline::the_default_host_matches_windows)
fn close(from: Real, to: Real) -> bool {
    let scale = if to.equals(Real::ZERO) { Real::ONE } else { to };
    ((from - to) / scale).abs().below(NEAR)
}

/// 二点 `from`・`to` の間の長方形と角。
///
/// # 契約
/// - 拒む: 横も縦も [`close`] なら `None`
/// - 後: 二点を角とする長方形。横か縦だけが近ければ、線を真ん中に置いた正方形 @test(sake::guests gdipline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はゲストの値から計算した REAL でどの値でも
#[flux_rs::spec(fn(Point, Point) -> Option<([Real; 4], Real)>)]
fn between(from: Point, to: Point) -> Option<([Real; 4], Real)> {
    let (vertical, horizontal) = (close(from.x, to.x), close(from.y, to.y));
    if vertical && horizontal {
        return None;
    }
    let (mut x, mut y) = (from.x.smaller(to.x), from.y.smaller(to.y));
    let (mut width, mut height) = ((from.x - to.x).abs(), (from.y - to.y).abs());
    if vertical {
        width = height;
        x = x - height * Real::HALF;
    }
    if horizontal {
        height = width;
        y = y - width * Real::HALF;
    }
    Some(([x, y, width, height], heading(to.x - from.x, to.y - from.y)))
}

/// 塗り方の番号 `wrap` を、線のグラデーションを作る関数が受け取るか。
///
/// # 契約
/// - 後: 4 (WrapModeClamp) だけ偽。列挙に無い番号も受け取る @kani(gdiplus_line_wraps)
///
/// 篩型で絞らない: 番号はゲストの値でどの値でも
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn wraps(wrap: u32) -> bool {
    wrap != CLAMP
}

impl Line {
    /// 長方形 `rect` を角 `angle` で塗る筆。
    ///
    /// # 契約
    /// - 拒む: [`slanted`] の拒むもの
    /// - 後: 係数が一つ (1) で、ガンマの直しの無い筆 @test(sake::guests gdipline::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色と番号はゲストの値でどの値でも (並べるだけ)
    #[flux_rs::spec(fn([Real; 4], (Real, bool), [u32; 2], u32) -> Option<Line>)]
    pub(super) fn angled(rect: [Real; 4], (angle, scalable): (Real, bool), colors: [u32; 2], wrap: u32) -> Option<Line> {
        let matrix = slanted(rect, angle, scalable)?;
        Some(Line { rect, matrix, colors, gamma: 0, wrap, blend: Blend::One(Real::ONE) })
    }

    /// 点 `from` から `to` へ色の変わる筆。
    ///
    /// # 契約
    /// - 拒む: 二点が近いか、[`Line::angled`] の拒むもの
    /// - 後: [`between`] の長方形と角の筆 @test(sake::guests gdipline::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色と番号はゲストの値でどの値でも (並べるだけ)
    #[flux_rs::spec(fn([Point; 2], [u32; 2], u32) -> Option<Line>)]
    pub(super) fn from_points([from, to]: [Point; 2], colors: [u32; 2], wrap: u32) -> Option<Line> {
        let (rect, angle) = between(from, to)?;
        Line::angled(rect, (angle, false), colors, wrap)
    }

    /// 塗り方の番号を替える (GdipSetLineWrapMode)。
    ///
    /// # 契約
    /// - 拒む: 4 (WrapModeClamp) は InvalidParameter
    /// - 後: 3 までの番号に替わる。5 からの番号では何も変わらない @kani(gdiplus_line_wraps)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Status>)]
    pub(super) const fn rewrap(&mut self, wrap: u32) -> Result<(), Status> {
        if !wraps(wrap) {
            return Err(Status::InvalidParameter);
        }
        if wrap < CLAMP {
            self.wrap = wrap;
        }
        Ok(())
    }
}

/// 形の番号 `mode` (`LinearGradientMode`) の、長方形に合わせて傾く角。
///
/// # 契約
/// - 拒む: 0 から 3 の他は `None` @kani(gdiplus_line_modes)
/// - 後: 横は 0 度、縦は 90 度、右下へは 45 度、左下へは 135 度
///
/// 篩型で絞らない: 番号はゲストの値でどの値でも
#[flux_rs::spec(fn(u32) -> Option<Real>)]
pub(super) const fn mode_angle(mode: u32) -> Option<Real> {
    match mode {
        0 => Some(Real::ZERO),
        1 => Some(RIGHT),
        2 => Some(DIAGONAL),
        3 => Some(BACKWARD),
        _ => None,
    }
}

/// 並び `pairs` の端の位置が 0 と 1 か。
///
/// # 契約
/// - 後: 初めの位置の 0 との差と、終わりの位置の 1 との差の大きさが、どちらも [`SLIP`] より大きくなければ真 (NaN も真)。間の位置は確かめない @test(sake::guests gdipblend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はゲストの値でどの値でも
#[flux_rs::spec(fn<T>(&[(T, Real)]) -> bool)]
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
    pub(super) fn of_factors(pairs: Vec<(Real, Real)>) -> Result<Blend, Status> {
        match pairs.as_slice() {
            [(factor, _)] => Ok(Blend::One(*factor)),
            [_, _, ..] if spans(&pairs) => Ok(Blend::Factors(pairs)),
            [] | [_, _, ..] => Err(Status::InvalidParameter),
        }
    }

    /// 色と位置の並び `pairs` の混ぜ方 (GdipSetLinePresetBlend)。
    ///
    /// # 契約
    /// - 拒む: 並びが二つより短いか、端の位置が 0 と 1 でなければ InvalidParameter @kani(gdiplus_line_short_blends)
    /// - 後: その並び @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色と位置はゲストの値でどの値でも
    #[flux_rs::spec(fn(Vec<(u32, Real)>) -> Result<Blend, Status>)]
    pub(super) fn of_colors(pairs: Vec<(u32, Real)>) -> Result<Blend, Status> {
        if pairs.len() >= 2 && spans(&pairs) { Ok(Blend::Colors(pairs)) } else { Err(Status::InvalidParameter) }
    }

    /// `focus` で高さ `scale` になり、両端で 0 になる三角の混ぜ方 (GdipSetLineLinearBlend)。
    ///
    /// # 契約
    /// - 拒む: `focus` か `scale` が 0 より小さいか 1 より大きければ InvalidParameter
    /// - 後: `focus` が端なら二つ、他は三つの並び。NaN の `focus` は 0 と同じ @test(sake::guests gdipblend::the_default_host_matches_windows)
    pub(super) fn triangle(focus: Real, scale: Real) -> Result<Blend, Status> {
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
    pub(super) fn sigma(focus: Real, scale: Real) -> Result<Blend, Status> {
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
}

/// `focus` から 1 までを 255 に分けた `step` 番目の位置。
///
/// # 契約
/// - 後: 倍精度で計算して単精度に丸めた位置。`step` が 0 なら `focus`、255 なら 1 @test(sake::guests gdipblend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 割る数は 0 でない定数
#[flux_rs::spec(fn(Real, u8) -> Real)]
fn past(focus: Real, step: u8) -> Real {
    let start = Double::of(focus);
    let step = Double::of(Real::from_int(i32::from(step))) / Double::of(LAST_STEP);
    (start + (Double::ONE + -start) * step).real()
}

/// 混ぜ方の頂の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Focus {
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
    pub(super) const fn of(focus: Real, scale: Real) -> Result<Focus, Status> {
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
