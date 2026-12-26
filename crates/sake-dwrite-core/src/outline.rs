//! 字の並びの輪郭の計算: 輪郭の点を、受け手の呼び出しの並びにする。ゲストのメモリに触れない。
//!
//! Windows 実機 (guest/dwoutline.golden の 104 の並びの全ての点) に一致する規則。計算は全て単精度の小数:
//! - 倍率は 大きさ / em の単位。点は倍率を掛けてから字の原点を足す。y は下向き。
//! - TrueType の二次の曲線は三次の曲線にする: 制御点は 端 * ⅓ + 制御点 * ⅔ で、⅔ は最も近い単精度より一つ小さい値。
//! - 輪郭の初めの点が制御点なら、終わりの点から始める。初めの点へ戻る直線は渡さず、戻る曲線は渡す。
//! - 右から左の並びは、送りの分だけ左へ進んでから字を置く。横に寝かせた字は、縦の原点と送り幅の半分を原点に、時計回りに回す。

use sake_font::design::Extent;
use sake_font::ttf::OutlinePoint;
use sake_num::{Absent, OrAbsent as _};

/// 単精度の点 (語のまま)。
pub type Point = [u32; 2];

/// 受け手の呼び出し一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    /// SetFillMode (D2D1_FILL_MODE_WINDING)。
    Fill,
    /// BeginFigure (D2D1_FIGURE_BEGIN_FILLED)。
    Begin(Point),
    /// AddLines (一つの点)。
    Line(Point),
    /// AddBeziers (一つの曲線)。
    Curve([Point; 3]),
    /// EndFigure (D2D1_FIGURE_END_CLOSED)。
    End,
}

/// 字を置く所: 倍率と原点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// em の単位から大きさへの倍率。
    pub scale: f32,
    /// 字の原点。
    pub origin: [f32; 2],
    /// 横に寝かせるなら、縦の原点の高さと送り幅の半分。
    pub turned: Option<[f32; 2]>,
}

impl Spot {
    /// em の単位の点を置いた所。
    ///
    /// # 契約
    /// - 後: 倍率を掛け、原点を足した点 @test(sake::guests dwoutline::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 小数はどの値でも (計算するだけ)
    fn place(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [across, down] = match self.turned {
            Some([origin, half]) => [(origin - y) * self.scale, (half - x) * self.scale],
            None => [x * self.scale, -y * self.scale],
        };
        let [left, top] = self.origin;
        [across + left, down + top]
    }
}

/// 端 `end` と二次の制御点 `control` の間の、三次の制御点。
///
/// # 契約
/// - 後: 成分ごとの 端 * ⅓ + 制御点 * ⅔ (⅔ は最も近い単精度より一つ小さい) @test(sake::guests dwoutline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
fn raised([a, b]: [f32; 2], [c, d]: [f32; 2]) -> [f32; 2] {
    /// ⅓ (最も近い単精度)。
    const THIRD: f32 = f32::from_bits(0x3EAA_AAAB);
    /// ⅔ (最も近い単精度より一つ小さい)。
    const TWO_THIRDS: f32 = f32::from_bits(0x3F2A_AAAA);
    [a * THIRD + c * TWO_THIRDS, b * THIRD + d * TWO_THIRDS]
}

/// 一つの輪郭の呼び出しを `strokes` へ足す。
///
/// # 契約
/// - 拒む: 初めの点も終わりの点も制御点の輪郭なら `None`
/// - 後: 初めの点、直線と三次の曲線、閉じる呼び出し。点の無い輪郭は何も足さない @test(a_contour_becomes_lines_and_curves) @test(sake::guests dwoutline::the_default_host_matches_windows)
/// - 変える: strokes
///
/// 篩型で絞らない: 点はどの並びでも (順に写すだけ)
#[flux_rs::spec(fn(&[OutlinePoint], Spot, &mut Vec<Stroke>) -> Option<()>)]
pub fn figure(contour: &[OutlinePoint], spot: Spot, strokes: &mut Vec<Stroke>) -> Option<()> {
    let bits = |point: [f32; 2]| point.map(f32::to_bits);
    let units = |point: &OutlinePoint| [f32::from(point.x), f32::from(point.y)];
    let (Some((first, after)), Some((last, before))) = (contour.split_first(), contour.split_last()) else { return Some(()) };
    let (start, rest) = if first.on {
        (first, after)
    } else if last.on {
        (last, before)
    } else {
        return None;
    };
    let mut from = spot.place(units(start));
    strokes.push(Stroke::Begin(bits(from)));
    let mut bend: Option<[f32; 2]> = None;
    let end = rest.len();
    for (index, point) in rest.iter().chain([start]).enumerate() {
        let next = units(point);
        let Some(control) = bend else {
            if !point.on {
                bend = Some(next);
                continue;
            }
            from = spot.place(next);
            if index < end {
                strokes.push(Stroke::Line(bits(from)));
            }
            continue;
        };
        let to = if point.on {
            bend = None;
            next
        } else {
            bend = Some(next);
            let ([a, b], [c, d]) = (control, next);
            [a + c, b + d].map(|sum| sum / 2.0)
        };
        let (control, to) = (spot.place(control), spot.place(to));
        strokes.push(Stroke::Curve([bits(raised(from, control)), bits(raised(to, control)), bits(to)]));
        from = to;
    }
    strokes.push(Stroke::End);
    Some(())
}

/// 字の並びの向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facing {
    /// 横に寝かせるか。
    pub sideways: bool,
    /// 右から左か。
    pub leftward: bool,
}

/// 並びの進み。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    /// em の単位から大きさへの倍率。
    pub scale: f32,
    /// 次の字の横の位置。
    pub at: f32,
    /// 横に寝かせるか。
    pub sideways: bool,
    /// 右から左か。
    pub leftward: bool,
}

impl Pen {
    /// 大きさ `size` の em を `unit` に分ける書体の、初めの位置の進み。
    ///
    /// # 契約
    /// - 後: 倍率は大きさを em の単位で割ったもの、位置は 0 @test(a_new_pen_scales_units_to_the_size)
    ///
    /// 篩型で絞らない: 小数はどの値でも (割るだけ)
    #[must_use]
    pub fn new(size: f32, unit: u16, Facing { sideways, leftward }: Facing) -> Self {
        Self { scale: size / f32::from(unit), at: 0.0, sideways, leftward }
    }

    /// 寸法 `extent` の字を置く所を答え、送り (無ければ字の送り) だけ進む。
    ///
    /// # 契約
    /// - 後: 左から右なら今の位置に横のずれを足した所、右から左なら字の送りと横のずれを引いた所。縦のずれは上向き @test(sake::guests dwoutline::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 小数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&mut Self, Extent, Option<f32>, [f32; 2]) -> Spot)]
    pub fn spot(&mut self, extent: Extent, advance: Option<f32>, [along, up]: [f32; 2]) -> Spot {
        let natural = f32::from(if self.sideways { extent.height } else { extent.width }) * self.scale;
        let advance = advance.absent(Absent::Omitted, natural);
        let left = if self.leftward { (self.at - natural) - along } else { self.at + along };
        self.at = if self.leftward { self.at - advance } else { self.at + advance };
        let [_, _, _, high] = extent.bounds;
        let turned = self.sideways.then(|| [f32::from(extent.top) + f32::from(high), f32::from(extent.width) / 2.0]);
        Spot { scale: self.scale, origin: [left, -up], turned }
    }
}

#[cfg(test)]
mod tests;
