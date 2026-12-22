//! 線のグラデーションの筆の計算の規則 (ゲストのメモリに触れない純な関数)。
//!
//! 規則は Windows 実機の格子 (guest/gdipline.golden) から決めた。式の順序は、丸めた後のビットが全ての行で Windows と同じになる形。

use crate::win::gdiplus::matrix::Matrix;
use crate::win::gdiplus::objects::Point;
use crate::win::gdiplus::brush::blend::Blend;
use crate::win::gdiplus::real::{Double, Real, heading};
use crate::win::gdiplus::status::Status;

/// 線のグラデーションの筆。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct Line {
    /// 色の変わる長方形 (x, y, 幅, 高さ)。
    pub(in crate::win::gdiplus) rect: [Real; 4],
    /// 長方形から塗る面への変換。
    pub(in crate::win::gdiplus) matrix: Matrix,
    /// 始めと終わりの色 (ARGB)。
    pub(in crate::win::gdiplus) colors: [u32; 2],
    /// GdipSetLineGammaCorrection が渡した BOOL のまま。
    pub(in crate::win::gdiplus) gamma: u32,
    /// 長方形の外の塗り方 (`GpWrapMode`)。
    pub(in crate::win::gdiplus) wrap: u32,
    /// 混ぜ方。
    pub(in crate::win::gdiplus) blend: Blend,
}

/// 長方形の外を塗らない塗り方 (WrapModeClamp)。線のグラデーションには使えない。
const CLAMP: u32 = 4;
/// 二つの座標が近いとされる差の、終わりの座標に対する比の境 (約 10 × 2^-23)。
const NEAR: Real = Real::from_bits(0x35a0_0000);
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

