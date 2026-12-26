//! 線の画素 (kikizake の opengl の line-*・lines-*・prim-*・persp-more-*、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use crate::format::Depth;
use crate::frame::stored_depth;
use crate::number::{narrow, real, whole};
use crate::shape::fill::{fixed, low};
use crate::shape::grid::{Spot, Sub, divided, pixels};

/// 線の太さと置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// 決まった数の画素。
    Pixels(u32),
    /// 決まった数の画素。初めの端が見える範囲の左 (縦長の線) か上 (横長の線) の面の上か外にあった線で、並びはその端から半分だけ内側に止まる。
    Entering(u32, Sub),
    /// 二つの画素 (GL_LINE_SMOOTH の線を滑らかにせずに描くとき)。
    Pair,
}

/// 線の描き始めの列か行と、そこから進んだ先。
#[derive(Clone, Copy, Debug)]
pub struct Along {
    /// 描き始め。
    pub from: i64,
    /// 進んだ先。
    pub at: i64,
}

/// 描く線。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    /// 縦長か。
    pub upright: bool,
    /// 両端の、長い向きの座標。
    pub ends: [Sub; 2],
    /// 進む向き (1 か -1)。
    step: i64,
    /// 初めの列か行と、最後の次。
    from: i64,
    /// 最後の次。
    to: i64,
    /// 長い向きの長さ。
    length: i64,
    /// 短い向きの動き。
    drift: i64,
    /// 初めの列か行での短い向きの座標に、長さを掛けたもの。
    across: i64,
    /// 太さ。
    width: Width,
}

/// 線の、長い向きの一画素ごとの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// 長い向きの列か行。
    pub at: i64,
    /// 短い向きの最初の画素。
    pub first: i64,
    /// 短い向きの最後の画素の次。
    pub end: i64,
}

/// 菱形が点 `spot` を含む画素の、列と行。
///
/// # 契約
/// - 拒む: どの菱形にも入らなければ `None`
/// - 後: 中心からの縦と横の長さの和が半画素までの画素。頂点の上の点は、右で下の画素のもの @test(lines_start_at_their_diamond)
///
/// 篩型で絞らない: どの値でも
fn diamond(spot: Spot) -> Option<[i64; 2]> {
    let (left, bottom) = (spot.x.pixel(), spot.y.pixel());
    let corner = spot.x == Sub::center(left) || spot.y == Sub::center(bottom);
    let lower = (spot.y.0.saturating_add(255) >> 8).saturating_sub(1);
    let around = |at: i64| at.saturating_sub(1)..=at.saturating_add(1);
    around(left).flat_map(|x| around(bottom).map(move |y| [x, y])).find(|&[x, y]| {
        let far = spot.x.past(Sub::center(x)).saturating_abs().saturating_add(spot.y.past(Sub::center(y)).saturating_abs());
        far < 128 || (far == 128 && (!corner || (x == left && y == lower)))
    })
}

impl Stroke {
    /// 点 `from` から `to` への、太さ `width` の線。
    ///
    /// # 契約
    /// - 拒む: 二つの点が同じなら `None`
    /// - 後: 縦と横が同じ長さの線は、太さ 1 なら縦長、太い線なら横長 @test(lines_start_at_their_diamond) @test(wide_lines_cover_their_width)
    #[must_use]
    pub fn new(from: Spot, to: Spot, width: Width) -> Option<Stroke> {
        let (dx, dy) = (to.x.past(from.x), to.y.past(from.y));
        if dx == 0 && dy == 0 {
            return None;
        }
        let thin = matches!(width, Width::Pair | Width::Pixels(..=1) | Width::Entering(..=1, _));
        let upright = dy.saturating_abs() > dx.saturating_abs() || (dy.saturating_abs() == dx.saturating_abs() && thin);
        let (along, drift, ends, side) = if upright { (dy, dx, [from.y, to.y], from.x) } else { (dx, dy, [from.x, to.x], from.y) };
        let step = along.signum();
        let index = |spot: Spot, at: Sub| match diamond(spot) {
            Some([x, y]) => if upright { y } else { x },
            None if step > 0 => at.0.saturating_add(127) >> 8,
            None => at.0.saturating_sub(128) >> 8,
        };
        let [start, end] = ends;
        let first = index(from, start);
        let length = along.saturating_abs();
        let across = divided(side.0.saturating_mul(along).saturating_add(Sub::center(first).past(start).saturating_mul(drift)).saturating_mul(step), length);
        let across = match width {
            Width::Pixels(_) | Width::Pair => across,
            Width::Entering(width, edge) => {
                let inside = i64::from(width).saturating_sub(1).saturating_mul(128);
                if upright { across.max(edge.0.saturating_add(inside)) } else { across.min(edge.0.saturating_sub(inside)) }
            }
        };
        Some(Stroke { upright, ends, step, from: first, to: index(to, end), length, drift, across: across.saturating_mul(length), width })
    }

    /// 描き始めから進む数の、並びが長い向きの `visible` の中にある範囲。
    ///
    /// # 契約
    /// - 後: 0 は初めの端の菱形の画素。終わりの端の菱形の画素の手前まで @test(lines_start_at_their_diamond) @kani(gl_shape_steps)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub fn steps(&self, visible: core::ops::Range<i64>) -> core::ops::Range<i64> {
        let (first, end) = if self.step > 0 { (visible.start.saturating_sub(self.from), visible.end.saturating_sub(self.from)) } else { (self.from.saturating_add(1).saturating_sub(visible.end), self.from.saturating_add(1).saturating_sub(visible.start)) };
        first.max(0)..end.min(self.to.saturating_sub(self.from).saturating_mul(self.step))
    }

    /// 描き始めから `steps` だけ進んだ所の並び。
    ///
    /// # 契約
    /// - 後: 線の位置を中央とする、太さの数の画素。短い向きは、中心での線の位置を割り算の余りまで正確に数える。境目のちょうど上は、横長の線では下、縦長の線では右の画素 @test(wide_lines_cover_their_width)
    ///
    /// 篩型で絞らない: どの数でも
    #[must_use]
    pub fn run(&self, steps: i64) -> Run {
        let at = self.from.saturating_add(steps.saturating_mul(self.step));
        let count = match self.width {
            Width::Pixels(width) | Width::Entering(width, _) => i64::from(width.max(1)),
            Width::Pair => 1,
        };
        let pixel = self.length.saturating_mul(256);
        let value = self.across.saturating_add(steps.saturating_mul(256).saturating_mul(self.drift)).saturating_sub(count.saturating_add(1).saturating_mul(self.length.saturating_mul(128)));
        let (low, rest) = (value.checked_div_euclid(pixel).absent(Absent::DividedByZero, 0), value.checked_rem_euclid(pixel).absent(Absent::DividedByZero, 0));
        let pair = self.width == Width::Pair;
        let first = if rest == 0 && !self.upright && !pair { low } else { low.saturating_add(1) };
        let (first, count) = if pair { (if self.upright { first } else { first.saturating_sub(1) }, 2) } else { (first, count) };
        Run { at, first, end: first.saturating_add(count) }
    }

    /// 色が `first` から `second` へ変わる線の、描き始めの列か行 `from` から進んだ `at` での色。
    ///
    /// # 契約
    /// - 後: 描き始めは初めの色で、一画素ごとに長さで割った違いを単精度で足した色 @test(colors_and_depths_follow_the_line)
    ///
    /// 篩型で絞らない: どの列でも
    #[must_use]
    pub fn color(&self, [first, second]: [[f32; 4]; 2], Along { from, at }: Along) -> [f32; 4] {
        let steps = narrow(real(at.saturating_sub(from).saturating_mul(self.step)));
        let each = 1.0 / pixels(self.length);
        crate::shape::corner::zip(first, second, |first, second| first + steps * ((second - first) * each))
    }

    /// 奥行きが `first` から `second` へ変わる線の、描き始めの列か行 `from` から進んだ `at` での、面の値。
    ///
    /// # 契約
    /// - 後: 描き始めは中心での奥行き、続く画素は前の画素に固定小数点の違いを整数で足したもの @test(colors_and_depths_follow_the_line)
    ///
    /// 篩型で絞らない: どの列でも
    #[must_use]
    pub fn depth(&self, [first, second]: [f32; 2], Along { from, at }: Along, bits: Depth) -> u64 {
        slid([first, second], self.ends, from, at.saturating_sub(from).saturating_mul(self.step), bits)
    }
}

/// 長い向きの端が `ends` で、奥行きが `first` から `second` へ変わる線の、描き始めの列か行 `from` から `steps` だけ進んだ所の、面の値。
///
/// # 契約
/// - 後: 描き始めは中心での奥行き、続く画素は前の画素に固定小数点の違いを整数で足したもの @test(colors_and_depths_follow_the_line)
#[must_use]
pub(crate) fn slid([first, second]: [f32; 2], [start, end]: [Sub; 2], from: i64, steps: i64, bits: Depth) -> u64 {
    let length = end.past(start);
    let each = (second - first) * (1.0 / pixels(length));
    let begun = first + pixels(Sub::center(from).past(start)) * each;
    stored_depth(fixed(begun, bits).wrapping_add(fixed(each * narrow(real(length.signum())), bits).wrapping_mul(low(steps))), bits)
}

/// 破線の `count` 番目の画素を描くか。
///
/// # 契約
/// - 後: 模様の、`count` を繰り返しで割った数の (16 で回る) ビット @test(patterns_repeat)
///
/// 篩型で絞らない: どの番目でも
#[must_use]
pub(crate) fn stippled(pattern: u16, factor: u8, count: u32) -> bool {
    let bit = count.checked_div(u32::from(factor)).absent(Absent::DividedByZero, 0) & 15;
    pattern >> bit & 1 != 0
}

/// GDI の線 (平らな線を、画素ごとの検査なしで描くとき)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GdiLine {
    /// 初めの画素の、列と上からの行。
    from: [i64; 2],
    /// 終わりの画素まで。
    toward: [i64; 2],
}

/// 窓の座標 `place` (左からと上から) の画素の、列と上からの行。`flat` は w で割った座標 (上からの向き)。
///
/// # 契約
/// - 後: 1/16 画素に丸めて (ちょうど半分は、割った座標が 1/2 より小さければ大きい方) 半画素を引き、0 へ寄せた画素 @test(gdi_lines_step_as_line_to)
///
/// 篩型で絞らない: どの座標でも
fn device(place: f64, flat: f64) -> i64 {
    let sixteenths = place * 16.0;
    let below = sixteenths.floor();
    let rounded = if sixteenths - below != 0.5 {
        sixteenths.round()
    } else if flat >= 0.5 {
        below
    } else {
        sixteenths.ceil()
    };
    whole(rounded).saturating_sub(8) / 16
}

impl GdiLine {
    /// 窓の座標 (左からと上から) の `places` を結ぶ線。`flats` は w で割った座標 (上からの向き)。
    ///
    /// # 契約
    /// - 後: 両端は [`device`] の画素 @test(gdi_lines_step_as_line_to)
    ///
    /// 篩型で絞らない: どの座標でも
    #[must_use]
    pub fn new([[x0, y0], [x1, y1]]: [[f64; 2]; 2], [[a0, b0], [a1, b1]]: [[f64; 2]; 2]) -> GdiLine {
        let (from, to) = ([device(x0, a0), device(y0, b0)], [device(x1, a1), device(y1, b1)]);
        let ([left, top], [right, bottom]) = (from, to);
        GdiLine { from, toward: [right.saturating_sub(left), bottom.saturating_sub(top)] }
    }

    /// 長い向きの長さ。
    ///
    /// # 契約
    /// - 後: 列の数と行の数の大きい方。終わりの画素は含まない @test(gdi_lines_step_as_line_to)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub fn length(&self) -> i64 {
        let [right, down] = self.toward;
        right.saturating_abs().max(down.saturating_abs())
    }

    /// 描き始めから `at` だけ進んだ画素の、列と上からの行。
    ///
    /// # 契約
    /// - 後: 短い向きは長い向きの割合の最も近い画素で、ちょうど半分は、上る横長の線と左へ行く縦長の線だけ先へ進む @test(gdi_lines_step_as_line_to)
    ///
    /// 篩型で絞らない: どの数でも
    #[must_use]
    pub fn pixel(&self, at: i64) -> [i64; 2] {
        let ([x, y], [right, down]) = (self.from, self.toward);
        let level = right.saturating_abs() >= down.saturating_abs();
        let (minor, ahead) = if level { (down.saturating_abs(), down < 0) } else { (right.saturating_abs(), right < 0) };
        let (value, twice) = (at.saturating_mul(2).saturating_mul(minor).saturating_add(self.length()), self.length().saturating_mul(2));
        let across = value.checked_div(twice).absent(Absent::DividedByZero, 0).saturating_sub(i64::from(value.checked_rem(twice) == Some(0) && !ahead));
        let (along, across) = if level { (at, across) } else { (across, at) };
        [x.saturating_add(right.signum().saturating_mul(along)), y.saturating_add(down.signum().saturating_mul(across))]
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use crate::shape::stroke::Along;
    use super::{GdiLine, Run, Stroke, Width, stippled};
    use crate::format::Depth;
    use crate::shape::grid::{Spot, Sub};

    fn spot(x: i64, y: i64) -> Spot {
        Spot { x: Sub(x), y: Sub(y) }
    }

    fn runs(from: Spot, to: Spot, width: Width) -> Vec<Run> {
        let stroke = Stroke::new(from, to, width).unwrap();
        stroke.steps(0..8).map(|at| stroke.run(at)).collect()
    }

    #[test]
    fn lines_start_at_their_diamond() {
        // 中心から中心へは、初めの画素を描き、終わりの画素を描かない。
        let level = runs(spot(128, 128), spot(900, 128), Width::Pixels(1));
        assert_eq!(level, [0, 1, 2].map(|at| Run { at, first: 0, end: 1 }));
        let back = runs(spot(896, 128), spot(128, 128), Width::Pixels(1));
        assert_eq!(back.iter().map(|run| run.at).collect::<Vec<_>>(), [3, 2, 1]);
        // 菱形の外の端は、次の中心から。
        assert_eq!(runs(spot(250, 250), spot(1000, 250), Width::Pixels(1)).iter().map(|run| run.at).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(runs(spot(-5000, 128), spot(5000, 128), Width::Pixels(1)).len(), 8);
        assert!(Stroke::new(spot(1, 1), spot(1, 1), Width::Pair).is_none());
        assert!(Stroke::new(spot(0, 0), spot(256, 256), Width::Pair).unwrap().upright);
    }

    #[test]
    fn wide_lines_cover_their_width() {
        assert!(!Stroke::new(spot(0, 0), spot(256, 256), Width::Pixels(2)).unwrap().upright);
        let first = |width, upright| {
            let (from, to) = if upright { (spot(512, 128), spot(512, 900)) } else { (spot(128, 512), spot(900, 512)) };
            let run = *runs(from, to, width).first().unwrap();
            (run.first, run.end)
        };
        // 境目のちょうど上は、横長なら下、縦長なら右。
        assert_eq!([first(Width::Pixels(1), false), first(Width::Pixels(1), true)], [(1, 2), (2, 3)]);
        assert_eq!([first(Width::Pixels(2), false), first(Width::Pixels(3), true)], [(1, 3), (1, 4)]);
        assert_eq!([first(Width::Pair, false), first(Width::Pair, true)], [(1, 3), (2, 4)]);
        assert_eq!([first(Width::Entering(3, Sub(513)), true), first(Width::Entering(3, Sub(511)), false)], [(2, 5), (-1, 2)]);
    }

    #[test]
    fn colors_and_depths_follow_the_line() {
        let stroke = Stroke::new(spot(128, 128), spot(1152, 128), Width::Pixels(1)).unwrap();
        assert_eq!(stroke.color([[0.0; 4], [1.0; 4]], Along { from: 0, at: 2 }), [0.5; 4]);
        assert_eq!((stroke.depth([0.0, 1.0], Along { from: 0, at: 2 }, Depth::Bits32), stroke.depth([0.5, 0.5], Along { from: 0, at: 2 }, Depth::Bits16)), (1 << 31, 0x7ffe));
        let back = Stroke::new(spot(1152, 128), spot(128, 128), Width::Pixels(1)).unwrap();
        assert_eq!((back.depth([0.0, 1.0], Along { from: 4, at: 3 }, Depth::Bits32), back.color([[0.0; 4], [1.0; 4]], Along { from: 4, at: 3 })), (1 << 30, [0.25; 4]));
    }

    #[test]
    fn patterns_repeat() {
        assert_eq!([0, 1, 2, 3, 32].map(|count| stippled(1, 2, count)), [true, true, false, false, true]);
    }

    #[test]
    fn gdi_lines_step_as_line_to() {
        let line = |from: [f64; 2], to: [f64; 2]| {
            let line = GdiLine::new([from, to], [[0.0; 2]; 2]);
            (0..line.length()).map(|at| line.pixel(at)).collect::<Vec<_>>()
        };
        assert_eq!(line([0.5, 0.5], [4.5, 2.5]), [[0, 0], [1, 0], [2, 1], [3, 1]]);
        assert_eq!(line([0.5, 2.5], [4.5, 0.5]), [[0, 2], [1, 1], [2, 1], [3, 0]]);
        assert!(line([1.5, 1.5], [1.5, 1.5]).is_empty());
        // 1/16 のちょうど半分は、割った座標が半分以上なら小さい方。
        assert_eq!([0.0, 0.5].map(|flat| super::device(1.5 - 1.0 / 32.0, flat)), [1, 0]);
    }
}
