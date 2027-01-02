//! 線の歩みと、辺が遠くへ出る線の切り取り。
//!
//! 規則とその測定は kikizake の spec/d3d7.txt (D3D7.LINE・D3D7.TRI.CLIP) にある。

use crate::geom::Rect;
use super::Beyond;
use super::float::{FRACTION, floor, nearest, single, truncate};
use super::planes::{Span, Values};

/// 1/16。
const SIXTEENTH: f32 = 0.0625;
/// 切り取りの枠の、左上と右下 (画素)。
const NEAR: f32 = -4096.0;
const FAR: f32 = 4095.0;

/// 線の端。
#[derive(Clone, Copy, Debug)]
pub struct Tip {
    /// 画面の位置。
    pub at: [f32; 2],
    /// 混ぜる値。
    pub values: Values,
}

/// 切り取りの枠の外へ出る線を、何として切るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// 線。いつも渡した初めの端から数える。
    Line,
    /// 枠だけの三角形の辺。枠の中の端から数える。
    Edge,
}

impl Cut {
    /// Windows の答えを測った座標の絶対値の上限 (画素)。
    const fn reach(self) -> f32 {
        match self {
            Cut::Line => 134_217_728.0,
            Cut::Edge => 262_144.0,
        }
    }
}

/// 28.4 の固定小数点の格子にのせた線の端。
#[derive(Clone, Copy, Debug)]
struct Grid {
    x: i64,
    y: i64,
    values: Values,
}

/// 座標を 1/16 画素の格子にのせる。
fn snapped(value: f32) -> Result<i64, Beyond> {
    truncate(value * 16.0 + 0.5).ok_or(Beyond)
}

/// 点を塗る画素。
pub(super) fn pixel_of([x, y]: [f32; 2]) -> Result<[i64; 2], Beyond> {
    // 値と切り下げの差は正確なので、半分に足りないかをここで決められる。
    let nearest = |value: f32| {
        let below = value.floor();
        truncate(below).and_then(|column| column.checked_add(i64::from(value - below >= 0.5))).ok_or(Beyond)
    };
    Ok([nearest(x)?, nearest(y)?])
}

/// 切り取りの計算の、一つの軸の尺度。ビューポートの幅を 1 とする。
#[derive(Clone, Copy)]
struct Axis {
    origin: f32,
    extent: f32,
}

impl Axis {
    /// 画面の座標を、尺度の上の座標にする。
    fn normal(self, at: f32) -> f32 {
        (at - self.origin) * (1.0 / self.extent)
    }

    /// 尺度の上の座標を、画面の座標にする。
    fn screen(self, at: f32) -> f32 {
        at * self.extent + self.origin
    }
}

/// 切り取りの途中の端。
#[derive(Clone, Copy)]
struct Loose {
    /// 尺度の上の座標。
    at: [f32; 2],
    color: [f32; 4],
    /// 最後に切った軸 (0 は横) と、その枠の座標。
    side: Option<(usize, f32)>,
}

/// 端が切り取りの枠の中か。
#[must_use]
pub fn near(at: [f32; 2]) -> bool {
    at.iter().all(|at| (NEAR..=FAR).contains(at))
}

/// 切り取りの枠の中に収めた線の、格子の上の端。
fn guarded(tips: [Tip; 2], view: Rect<i32>, cut: Cut) -> Result<Option<[Grid; 2]>, Beyond> {
    let [first, second] = tips;
    let exact = |tip: &Tip| Ok(Grid { x: snapped(tip.at[0])?, y: snapped(tip.at[1])?, values: tip.values });
    if near(first.at) && near(second.at) {
        return Ok(Some([exact(&first)?, exact(&second)?]));
    }
    let reach = cut.reach();
    if !tips.iter().flat_map(|tip| tip.at).all(|at| at.abs() <= reach) {
        return Err(Beyond);
    }
    // 切った端の、色のほかの値の混ざり方は測っていない。
    if !first.values.beyond_color(&second.values) {
        return Err(Beyond);
    }
    let sake_geom::Size { width, height } = view.size();
    let length = |value: u32| single(i64::from(value)).filter(|length| *length > 0.0).ok_or(Beyond);
    let place = |value: i32| single(i64::from(value)).ok_or(Beyond);
    let axes = [Axis { origin: place(view.left)?, extent: length(width)? }, Axis { origin: place(view.bottom)?, extent: length(height)? }];
    let [across, down] = axes;
    let loose = |tip: &Tip| Loose { at: [across.normal(tip.at[0]), down.normal(tip.at[1])], color: tip.values.color(), side: None };
    let (mut a, mut b) = (loose(&first), loose(&second));
    for (number, axis) in axes.into_iter().enumerate() {
        for (bound, sign) in [(NEAR, 1.0), (FAR, -1.0)] {
            let plane = axis.normal(bound);
            let inner = |end: &Loose| (if number == 0 { end.at[0] } else { end.at[1] } - plane) * sign;
            let (from_a, from_b) = (inner(&a), inner(&b));
            let gone = from_a < 0.0;
            if gone && from_b < 0.0 {
                return Ok(None);
            }
            if !gone && from_b >= 0.0 {
                continue;
            }
            let met = if cut == Cut::Line || !gone { meeting(&a, &b, from_a / (from_a - from_b)) } else { meeting(&b, &a, from_b / (from_b - from_a)) };
            let met = Loose { side: Some((number, bound)), ..met };
            if gone { a = met } else { b = met }
        }
    }
    let grid = |end: &Loose, tip: &Tip| match end.side {
        None => exact(tip),
        Some((0, bound)) => Ok(Grid { x: snapped(bound)?, y: snapped(down.screen(end.at[1]))?, values: tip.values.with_color(end.color) }),
        Some((_, bound)) => Ok(Grid { x: snapped(across.screen(end.at[0]))?, y: snapped(bound)?, values: tip.values.with_color(end.color) }),
    };
    Ok(Some([grid(&a, &first)?, grid(&b, &second)?]))
}

/// `from` から `to` へ `share` だけ進んだ点。
fn meeting(from: &Loose, to: &Loose, share: f32) -> Loose {
    let mix = |start: f32, end: f32| (end - start) * share + start;
    let [[x0, y0], [x1, y1]] = [from.at, to.at];
    let mut color = from.color;
    for (value, end) in color.iter_mut().zip(to.color) {
        *value = (mix(*value / 256.0, end / 256.0)).trunc() * 256.0;
    }
    Loose { at: [mix(x0, x1), mix(y0, y1)], color, side: None }
}

/// 線の端が、その画素の菱形の中か。`leans` は 45 度の線、`bias` はそのうち右下へ向く線。
///
/// 画素の中心からの 1/16 画素の差 `x`・`y` の絶対値の和が 8 より小さいか、線の傾きの選ぶ角と辺の上なら真 (kikizake D3D7.LINE)。
const fn in_diamond(x: i64, y: i64, leans: bool, bias: bool) -> bool {
    let reach = x.wrapping_abs().wrapping_add(y.wrapping_abs());
    let corner = (x == if bias { -8 } else { 8 } && y == 0) || (x == 0 && y == 8);
    let side = leans && reach == 8 && y > 0 && if bias { x < 0 } else { x > 0 };
    reach < 8 || corner || side
}

/// 線の歩み。[`Walk::pixel`] が画素を一つずつ返す。
#[derive(Clone, Copy, Debug)]
pub struct Walk {
    /// 横に長いか。
    flat: bool,
    /// 長い軸の次の画素と、進む向き。
    major: i64,
    forward: i64,
    /// 短い軸の画素の、始まりと、そこからの 31 ビットの小数部のずれ。
    minor: i64,
    error: i64,
    step: i64,
    /// 残りの画素の数。
    left: i64,
    /// 初めの画素か。
    first: bool,
    /// 次の画素の色 (8.8) と、一画素ごとの変化。
    sum: Values,
    change: Values,
}

impl Walk {
    /// 線 `tips` の歩み。`last` なら終わりの画素も塗る。
    ///
    /// 初めの画素の前に立つ歩み。両端の画素は、端がその画素の菱形の中かで決まる (kikizake D3D7.LINE)。
    pub fn new(tips: [Tip; 2], view: Rect<i32>, cut: Cut, last: bool) -> Result<Option<Self>, Beyond> {
        let Some([from, to]) = guarded(tips, view, cut)? else { return Ok(None) };
        let (dx, dy) = (to.x.wrapping_sub(from.x), to.y.wrapping_sub(from.y));
        if dx == 0 && dy == 0 {
            return Ok(None);
        }
        let flat = dx.wrapping_abs() >= dy.wrapping_abs();
        let leans = dx.wrapping_abs() == dy.wrapping_abs();
        let bias = leans && (dx > 0) == (dy > 0);
        // 端の画素 (中心から 7/16 か 8/16 まで) と、その菱形の中か。
        let owner = |end: Grid| (end.x.wrapping_add(if bias { 8 } else { 7 }) >> 4, end.y.wrapping_add(7) >> 4);
        let inside = |end: Grid, (x, y): (i64, i64)| in_diamond(end.x.wrapping_sub(x.wrapping_mul(16)), end.y.wrapping_sub(y.wrapping_mul(16)), leans, bias);
        let (first, end) = (owner(from), owner(to));
        let (starts, ends) = (inside(from, first), inside(to, end));
        let ((start, stop), (mut major, mut until), run, rise, beside) =
            if flat { ((from.x, to.x), (first.0, end.0), dx, dy, from.y) } else { ((from.y, to.y), (first.1, end.1), dy, dx, from.x) };
        let forward = if run >= 0 { 1 } else { -1 };
        // 長い軸で、`a` が `b` より手前か。
        let before = |a: i64, b: i64| if run >= 0 { a < b } else { a > b };
        if !starts && !before(start, major.wrapping_mul(16)) {
            major = major.wrapping_add(forward);
        }
        if !(if ends { last } else { before(until.wrapping_mul(16), stop) }) {
            until = until.wrapping_sub(forward);
        }
        let left = until.wrapping_sub(major).wrapping_mul(forward).wrapping_add(1);
        if left <= 0 {
            return Ok(None);
        }
        let real = |value: i64| single(value).ok_or(Beyond);
        let ahead = real(major.wrapping_mul(16).wrapping_sub(start).wrapping_mul(forward))? * SIXTEENTH;
        let inverse = 16.0 / real(run.wrapping_abs())?;
        let slope = (real(rise)? * inverse) * SIXTEENTH;
        let first = (ahead * slope) + real(beside.wrapping_add(7))? * SIXTEENTH;
        let minor = floor(first).ok_or(Beyond)?;
        let error = truncate((first - real(minor)?) * FRACTION).ok_or(Beyond)?;
        // 実機は小数部を 32 ビットの符号付きで持つ。負の整数の切り下げは一つ小さいので、ちょうど 1 の傾きでは一番下の値から始まる。
        let error = if slope.to_bits() == 1.0f32.to_bits() && error == 1 << 31 { i64::from(i32::MIN) } else { error };
        let step = truncate(slope * FRACTION).ok_or(Beyond)?;
        let begun = if ahead < 0.0 { 0.0 } else { ahead };
        // 差は x87 の中の幅のまま逆数を掛け、一度だけ丸める (実機: guest/d3d7range.golden の on/unclipped line 0.5/1.5/0.5)。
        let change = to.values.with(from.values, |second, first| nearest((f64::from(second) - f64::from(first)) * f64::from(inverse)));
        let sum = change.with(from.values, |change, first| change * begun + first);
        Ok(Some(Self { flat, major, forward, minor, error, step, left, first: true, sum, change }))
    }

    /// 次の画素。
    pub fn pixel(&mut self) -> Option<Span> {
        if self.left <= 0 {
            return None;
        }
        let across = self.minor.wrapping_add(self.error >> 31);
        let (x, y) = if self.flat { (self.major, across) } else { (across, self.major) };
        // 初めと終わりの画素だけは 0 で止まる (実機: guest/d3d7range.golden の on/unclipped line -0.001)。
        let start = if self.first || self.left == 1 { self.sum.risen() } else { self.sum };
        self.first = false;
        self.left = self.left.wrapping_sub(1);
        self.major = self.major.wrapping_add(self.forward);
        self.error = self.error.wrapping_add(self.step);
        self.sum.add_scaled(1.0, self.change);
        Some(Span { x, y, length: 1, back: false, start, change: self.change, down: None })
    }
}
