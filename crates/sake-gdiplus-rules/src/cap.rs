//! 線の端の形の規則 (ゲストのメモリに触れない純な関数)。
//!
//! 規則は Windows 実機の格子 (guest/gdipcap.c の出力 guest/gdipcap.golden) と、kikizake の測定 (GP.PEN.CUSTOM) から決めた。

#[cfg(kani)]
mod proofs;
mod head;
#[cfg(test)]
mod tests;

pub use head::headed;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use crate::Point;
use crate::path::Path;
use sake_vector::real::{Lowered, Real, Single};

use crate::arithmetic::Arithmetic;
use crate::status::Status;

/// 0 とみなす大きさの境 (2^-23)。
const SMALL: Real = Real::from_bits(0x3400_0000);

/// 底の端と、端の道に引く線の端 (`GpLineCap` のうち錨でない四つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum LineCap {
    /// LineCapFlat。
    Flat,
    /// LineCapSquare。
    Square,
    /// LineCapRound。
    Round,
    /// LineCapTriangle。
    Triangle,
}

impl LineCap {
    /// ゲストの番号 `raw` の端。
    ///
    /// # 契約
    /// - 拒む: 0 から 3 の他は `None` @kani(gdiplus_line_caps)
    /// - 後: [`LineCap::number`] が `raw` になる端 @kani(gdiplus_line_caps)
    #[must_use]
    pub const fn of(raw: u32) -> Option<LineCap> {
        match raw {
            0 => Some(LineCap::Flat),
            1 => Some(LineCap::Square),
            2 => Some(LineCap::Round),
            3 => Some(LineCap::Triangle),
            _ => None,
        }
    }

    /// ゲストに返す番号。
    ///
    /// # 契約
    /// - 後: 0 から 3 @kani(gdiplus_line_caps)
    #[flux_rs::spec(fn(Self) -> u32{v: v <= 3})]
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            LineCap::Flat => 0,
            LineCap::Square => 1,
            LineCap::Round => 2,
            LineCap::Triangle => 3,
        }
    }
}

/// 矢じりの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Arrow {
    /// 高さ (線に沿う長さ)。
    pub height: Real,
    /// 幅。
    pub width: Real,
    /// 底の中央の切れ込み。
    pub middle: Real,
    /// 塗るか (0 でなければ塗る。渡された値のまま持つ)。
    pub filled: u32,
}

/// 替える矢じりの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// 高さ。
    Height(Real),
    /// 幅。
    Width(Real),
    /// 底の中央の切れ込み。
    Middle(Real),
    /// 塗るか。
    Filled(u32),
}

/// 端の形の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Shape {
    /// 道から作った端 (CustomLineCapTypeDefault)。
    Paths,
    /// 矢じり (CustomLineCapTypeAdjustableArrow)。
    Arrow(Arrow),
}

impl Shape {
    /// 種類の番号 (`CustomLineCapType`)。
    ///
    /// # 契約
    /// - 後: 道から作った端は 0、矢じりは 1 @test(sake::guests gdipcap::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> u32{v: v <= 1})]
    #[must_use]
    pub const fn kind(self) -> u32 {
        match self {
            Shape::Paths => 0,
            Shape::Arrow(_) => 1,
        }
    }

    /// 矢じりなら、その形。
    #[must_use]
    pub const fn arrow(self) -> Option<Arrow> {
        match self {
            Shape::Paths => None,
            Shape::Arrow(arrow) => Some(arrow),
        }
    }
}

/// 線の端。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Cap {
    /// 底の端。
    pub base: LineCap,
    /// 底の引っ込み。
    pub inset: Real,
    /// 幅の倍率。
    pub scale: Real,
    /// 線のつなぎの番号 (`GpLineJoin`)。GDI+ は番号を確かめずに持つ。
    pub join: u32,
    /// 線の始まりの端。
    pub start: LineCap,
    /// 線の終わりの端。
    pub end: LineCap,
    /// 形の元。
    pub shape: Shape,
}

/// 塗りの道 `points` の長さ: 縦の軸 (x = 0) と交わる辺の、最も低い交点の深さ。
///
/// # 契約
/// - 後: `closed` なら終わりの点から始めの点への辺も数え、横の幅が 2^-23 より小さい辺は数えない。軸の下で交わる辺が無ければ -0 @test(sake::guests gdipcap::the_default_host_matches_windows)
fn depth<SingleNumber: Single>(points: &[Point], closed: bool) -> Real {
    let mut lowest = Real::ZERO;
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return lowest.minus() };
    let mut before = if closed { *last } else { *first };
    for now in points {
        let (across, up) = ((SingleNumber::of(before.x) - SingleNumber::of(now.x)).real(), (SingleNumber::of(before.y) - SingleNumber::of(now.y)).real());
        if !across.abs().below(SMALL) {
            let part = (SingleNumber::of(now.x.minus()) / SingleNumber::of(across)).real();
            if !part.below(SMALL.minus()) && !SMALL.below((SingleNumber::of(part) - SingleNumber::of(Real::ONE)).real()) {
                let at = (SingleNumber::of(up) * SingleNumber::of(part) + SingleNumber::of(now.y)).real();
                if at.below(lowest) {
                    lowest = at;
                }
            }
        }
        before = *now;
    }
    lowest.minus()
}

/// 丸めの向き `arithmetic` の [`depth`]。
fn length(points: &[Point], closed: bool, arithmetic: Arithmetic) -> Real {
    match arithmetic {
        Arithmetic::Nearest => depth::<Real>(points, closed),
        Arithmetic::Lowered => depth::<Lowered>(points, closed),
    }
}

/// 塗りの道 `fill` と線の道 `stroke` から端を作れるか。
///
/// # 契約
/// - 拒む: 塗りの道が一点か二点なら InvalidParameter、三点以上で塗りの長さが 2^-23 より小さければ NotImplemented、線の道が一点なら InvalidParameter (この順に確かめる)
/// - 後: 他は Ok。点の無い道は無いのと同じ @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn fits(fill: &Path, stroke: &Path, arithmetic: Arithmetic) -> Result<(), Status> {
    let points = fill.points();
    match points.len() {
        0 => {}
        1 | 2 => return Err(Status::InvalidParameter),
        _ => {
            if length(&points, fill.is_closed(), arithmetic).below(SMALL) {
                return Err(Status::NotImplemented);
            }
        }
    }
    if stroke.points().len() == 1 { Err(Status::InvalidParameter) } else { Ok(()) }
}

impl Arrow {
    /// 一つの値を `part` に替えた形。
    ///
    /// # 契約
    /// - 拒む: 今の値と数として等しければ (-0 と 0 も) `None`。NaN は何とも等しくない @kani(gdiplus_arrow_parts)
    /// - 後: `part` の値だけが違う形 @kani(gdiplus_arrow_parts)
    #[must_use]
    pub const fn with(self, part: Part) -> Option<Arrow> {
        let (same, arrow) = match part {
            Part::Height(height) => (self.height.equals(height), Arrow { height, ..self }),
            Part::Width(width) => (self.width.equals(width), Arrow { width, ..self }),
            Part::Middle(middle) => (self.middle.equals(middle), Arrow { middle, ..self }),
            Part::Filled(filled) => (self.filled == filled, Arrow { filled, ..self }),
        };
        if same { None } else { Some(arrow) }
    }

    /// 底の引っ込み。
    ///
    /// # 契約
    /// - 後: 幅が 0 なら 0、他は高さを幅で割った数 @test(sake::guests gdipcap::the_default_host_matches_windows)
    fn inset(self, arithmetic: Arithmetic) -> Real {
        if self.width.equals(Real::ZERO) { Real::ZERO } else { arithmetic.quotient(self.height, self.width) }
    }

    /// 塗る矢じりの閉じた道の長さ ([`depth`]) を数 `SingleNumber` で出す。
    fn reach<SingleNumber: Single>(self) -> Real {
        let bottom = self.height.minus();
        let half = |width: Real| (SingleNumber::of(width) * SingleNumber::of(Real::HALF)).real();
        let corners = [
            Point { x: half(self.width), y: bottom },
            Point { x: Real::ZERO, y: Real::ZERO },
            Point { x: half(self.width.minus()), y: bottom },
            Point { x: Real::ZERO, y: (SingleNumber::of(self.middle) - SingleNumber::of(self.height)).real() },
        ];
        let [right, tip, left, _] = corners;
        if self.middle.equals(Real::ZERO) { depth::<SingleNumber>(&[right, tip, left], true) } else { depth::<SingleNumber>(&corners, true) }
    }

    /// 塗る形が端として成り立つか。
    ///
    /// # 契約
    /// - 後: 塗らない矢じりは真。塗る矢じりは、右の角・先・左の角と、切れ込みが 0 でなければ底の中央を結ぶ閉じた道の長さ ([`depth`]) が 2^-23 より小さくなければ真 @test(the_arrow_copies_match_the_windows_grid)
    fn stands(self, arithmetic: Arithmetic) -> bool {
        if self.filled == 0 {
            return true;
        }
        let reach = match arithmetic {
            Arithmetic::Nearest => self.reach::<Real>(),
            Arithmetic::Lowered => self.reach::<Lowered>(),
        };
        !reach.below(SMALL)
    }
}

impl Cap {
    /// 道から作った端。
    ///
    /// # 契約
    /// - 後: 底の端は、番号 `base` が 0 から 3 でなければ LineCapFlat。倍率は 1、つなぎは 0、線の端は LineCapFlat @test(sake::guests gdipcap::the_default_host_matches_windows)
    #[must_use]
    pub fn plain(base: u32, inset: Real) -> Cap {
        let base = LineCap::of(base).absent(Absent::Windows("gdipcap"), LineCap::Flat);
        Cap { base, inset, scale: Real::ONE, join: 0, start: LineCap::Flat, end: LineCap::Flat, shape: Shape::Paths }
    }

    /// 矢じり `arrow` の端。
    ///
    /// # 契約
    /// - 後: [`Cap::reshape`] の底と、[`Cap::plain`] の倍率・つなぎ・線の端 @test(sake::guests gdipcap::the_default_host_matches_windows)
    #[must_use]
    pub fn arrow(arrow: Arrow, arithmetic: Arithmetic) -> Cap {
        let mut cap = Cap::plain(0, Real::ZERO);
        cap.reshape(arrow, arithmetic);
        cap
    }

    /// 矢じりの形を `arrow` にする。
    ///
    /// # 契約
    /// - 後: 底の端は LineCapTriangle、底の引っ込みは [`Arrow::inset`] になり、倍率・つなぎ・線の端は変わらない @test(sake::guests gdipcap::the_default_host_matches_windows)
    pub fn reshape(&mut self, arrow: Arrow, arithmetic: Arithmetic) {
        self.base = LineCap::Triangle;
        self.inset = arrow.inset(arithmetic);
        self.shape = Shape::Arrow(arrow);
    }

    /// GdipCloneCustomLineCap が作る端。
    ///
    /// # 契約
    /// - 拒む: 塗る形の成り立たない矢じり ([`Arrow::stands`]) は `None`
    /// - 後: 道から作った端は同じ端。矢じりは、底の端と底の引っ込みを矢じりのものに戻した端 @test(sake::guests gdipcap::the_default_host_matches_windows)
    #[must_use]
    pub fn copied(mut self, arithmetic: Arithmetic) -> Option<Cap> {
        if let Shape::Arrow(arrow) = self.shape {
            if !arrow.stands(arithmetic) {
                return None;
            }
            self.reshape(arrow, arithmetic);
        }
        Some(self)
    }
}
