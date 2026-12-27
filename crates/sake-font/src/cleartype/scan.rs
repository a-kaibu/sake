//! 輪郭の走査変換: 1/64 の升目の点の輪郭を、細かい標本の行ごとの灯りの範囲にする。
//!
//! 座標は標本の升目の 1/64 (y は上向き)、列か行 k の真ん中は 64k + 32。直線の辺は真ん中を辺に含めて左右とも灯し、
//! 二次曲線は極値で分けた単調な片を整数の陰関数で升目ごとに歩く。頂点が行の真ん中に乗るときは前後の向きで決める。
//! 細くて標本の真ん中に当たらない所は、[`Dropout`] があれば標本を一つ補う。そのために列の交わりも行と同じように持つ。
//! 規則の出どころは project の測定の覚え (曲線の走査変換) で、CI の Windows の画素 (guest/textsys.golden) と合う。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::division::{ceil_div, floor_div};
use sake_ordered::BTreeMap;
use std::num::Wrapping;

/// 標本の升目の 1/64 の座標。計算は 3200 までの片だけで行うので回らない (大きさの上限は [`Walk::new`] が拒む)。
type Units = Wrapping<i64>;

/// 一つの片の横と縦の長さの上限 (標本 50 個分)。超える片は半分に分ける。
const LONGEST: i64 = 3200;
/// 走査できる片の大きさの上限: 端までの長さのビット数。
const SIDE_BITS: u32 = 12;
/// 走査できる片の大きさの上限: 判別の値のビット数。
const CROSS_BITS: u32 = 25;

/// 輪郭の点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    /// 横 (右向き)。
    pub x: i64,
    /// 縦 (上向き)。
    pub y: i64,
    /// 曲線の上の点か (偽なら制御点)。
    pub on: bool,
}

/// 位置 (横, 縦)。
type At = (Units, Units);

/// 灯りの範囲: 列 `start` から `end` の前まで。
pub type Span = (i64, i64);

/// 細い所で欠ける標本の補い方 (SCANCTRL と SCANTYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropout {
    /// 補わない (SCANCTRL が切っている大きさ)。
    Off,
    /// SCANTYPE 0: 輪郭の先端も補う。
    WithStubs,
    /// SCANTYPE 1: 輪郭の先端 (両側へ続かない所) は除いて補う。
    WithoutStubs,
    /// SCANTYPE 4: 輪郭の先端も補い、二つの交わりの真ん中に近い方の標本を灯す (半分は左か下)。
    SmartWithStubs,
}

/// 一つの行か列の交わり: 灯り始める番号と、灯り終えた次の番号。
#[derive(Clone, Debug, Default)]
struct Crossings {
    on: Vec<i64>,
    off: Vec<i64>,
}

/// 行か列の番号ごとの交わり。
#[derive(Clone, Debug, Default)]
struct Lines {
    found: BTreeMap<i64, Crossings>,
    /// 番号の (行か列, 交わり) ごとの交わりの位置。位置を覚える走査だけにある。
    positions: Option<BTreeMap<(i64, i64), Vec<i64>>>,
}

impl Lines {
    /// 番号 `line` の行か列の、番号 `at` の交わりを足す。
    #[flux_rs::spec(fn(&mut Self, i64, i64, bool))]
    fn cross(&mut self, line: i64, at: i64, on: bool) {
        let crossings = self.found.entry(line).or_default();
        if on { crossings.on.push(at) } else { crossings.off.push(at) }
    }

    /// 位置を覚える走査なら、番号 `line` の行か列の番号 `at` の交わりの位置を足す。
    fn place(&mut self, line: i64, at: i64, position: impl FnOnce() -> i64) {
        if let Some(positions) = &mut self.positions {
            positions.entry((line, at)).or_default().push(position());
        }
    }

    /// 単調な二次曲線 (点は (進む軸, 交わる軸) の組) が横切る真ん中ごとの交わりの位置。曲線の式を 2 分して求める。
    fn curve_positions(&mut self, [from, control, to]: [(i64, i64); 3]) {
        if self.positions.is_none() {
            return;
        }
        const WHOLE: i128 = 1 << 30;
        let at = |t: i128, [p, q, r]: [i64; 3]| {
            let rest = WHOLE.saturating_sub(t);
            let sum = rest.saturating_mul(rest).saturating_mul(i128::from(p)).saturating_add(t.saturating_mul(rest).saturating_mul(2).saturating_mul(i128::from(q))).saturating_add(t.saturating_mul(t).saturating_mul(i128::from(r)));
            sum / (WHOLE * WHOLE)
        };
        let (low, high) = (from.0.min(to.0), from.0.max(to.0));
        let rising = to.0 > from.0;
        for line in floor_div(low.wrapping_add(32), 64)..floor_div(high.wrapping_sub(33), 64).wrapping_add(1) {
            let target = i128::from(center(line).0);
            let (mut before, mut after) = (0_i128, WHOLE);
            while before.saturating_add(1) < after {
                let middle = i128::midpoint(before, after);
                if (at(middle, [from.0, control.0, to.0]) < target) == rising {
                    before = middle;
                } else {
                    after = middle;
                }
            }
            let Ok(position) = i64::try_from(at(after, [from.1, control.1, to.1])) else { continue };
            let index = floor_div(position.wrapping_sub(32), 64);
            for crossing in [index, index.wrapping_add(1)] {
                self.place(line, crossing, || position);
            }
        }
    }

    /// 番号 `line` の行か列の番号 `at` の細い所で灯す標本: `at` の一つ前。位置を覚える走査で、二つの交わりの真ん中が二つの標本の
    /// 真ん中の間より上なら `at`。
    fn nearer(&self, line: i64, at: i64) -> Option<i64> {
        let found = self.positions.as_ref()?.get(&(line, at))?;
        let (least, most) = (found.iter().min()?, found.iter().max()?);
        let above = found.len() >= 2 && least.saturating_add(*most) > at.saturating_mul(128);
        Some(if above { at } else { at.wrapping_sub(1) })
    }

    /// 番号 `line` の行か列の、番号 `at` の交わりの数。
    fn count(&self, line: i64, at: i64) -> usize {
        self.found.get(&line).map(|crossings| crossings.on.iter().chain(&crossings.off).filter(|found| **found == at).count()).absent(Absent::NotFound, 0)
    }

    /// 直線の辺が横切る真ん中ごとの交わり (両端の真ん中は除く)。点は (進む軸, 交わる軸) の組。
    ///
    /// # 契約
    /// - 後: `on` なら交わりの位置以上、そうでなければ超える最初の真ん中の番号を、横切る番号ごとに足した @test(straight_edges_light_the_centers_on_both_sides)
    fn edge(&mut self, from: At, to: At, on: bool) {
        let (low, high) = if to.0 > from.0 { (from, to) } else { (to, from) };
        let (width, height) = (high.1 - low.1, high.0 - low.0);
        for line in floor_div(low.0.0.wrapping_add(32), 64)..floor_div(high.0.0.wrapping_sub(33), 64).wrapping_add(1) {
            // 交わりの位置 - 32 の height 倍。
            let past = (low.1 - Wrapping(32)) * height + (center(line) - low.0) * width;
            let pitch = height * Wrapping(64);
            let at = if on { ceil_div(past.0, pitch.0) } else { floor_div(past.0, pitch.0).wrapping_add(1) };
            self.cross(line, at, on);
            self.place(line, at, || low.1.0.wrapping_add(floor_div(((center(line) - low.0) * width).0, height.0)));
        }
    }

    /// 並べた交わりの組。
    fn pairs(&self) -> Option<Vec<(i64, Vec<Span>)>> {
        let pair = |(line, crossings): (&i64, &Crossings)| {
            let (mut on, mut off) = (crossings.on.clone(), crossings.off.clone());
            on.sort_unstable();
            off.sort_unstable();
            (on.len() == off.len()).then(|| (*line, on.into_iter().zip(off).collect()))
        };
        self.found.iter().map(pair).collect()
    }
}

/// 割る数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Over(pub i64);

/// `n / d` を近い整数に丸める (半分は 0 から遠い方)。
///
/// # 契約
/// - 前: `d` は 0 でない
/// - 後: `n / d` に最も近い整数 (半分は 0 から遠い方)。`d` が 0 なら 0 @kani(gdi_scan_nearest)
#[must_use]
pub const fn nearest(n: i64, Over(d): Over) -> i64 {
    let (Some(half), whole) = (d.unsigned_abs().checked_div(2), n.unsigned_abs()) else { return 0 };
    let Some(size) = whole.wrapping_add(half).checked_div(d.unsigned_abs()) else { return 0 };
    if (n < 0) == (d < 0) { size.cast_signed() } else { size.cast_signed().wrapping_neg() }
}

/// [`nearest`] の [`Units`] 版。
///
/// # 契約
/// - 前: `d` は 0 でない
/// - 後: `n / d` に最も近い整数 (半分は 0 から遠い方) @kani(gdi_scan_nearest)
const fn over(n: Units, d: Units) -> Units {
    Wrapping(nearest(n.0, Over(d.0)))
}

/// 頂点の前と後の辺の向き (右、上)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bend {
    /// 入ってくる辺。
    pub before: (i64, i64),
    /// 出ていく辺。
    pub after: (i64, i64),
}

/// 頂点が行の真ん中に乗るときの交わり: (灯り始めるか, 灯り終えるか)。
///
/// `before`・`after` は頂点へ入る辺と出る辺の (横の向き, 縦の向き) の符号 (上と右が正)。
///
/// # 契約
/// - 後: 上りで入って上りで出れば灯り始め、下りで入って下りで出れば灯り終え、水平でない折り返しは両方、水平の辺が混じる折り返しは
///   どちらも無し。水平の辺は、入るときは左向きが上り・右向きが下り、出るときは右向きが上り・左向きが下り @kani(gdi_scan_corner)
pub const fn corner(Bend { before, after }: Bend) -> (bool, bool) {
    let up_in = before.1 > 0 || before.1 == 0 && before.0 < 0;
    let up_out = after.1 > 0 || after.1 == 0 && after.0 > 0;
    if up_in == up_out {
        (up_in, !up_in)
    } else {
        let turns = before.1 != 0 && after.1 != 0;
        (turns, turns)
    }
}

/// 一つの軸の歩み: 真ん中の番号の範囲と、始点からの長さ。
#[derive(Clone, Copy, Debug)]
struct Axis {
    /// 次の真ん中の番号。
    at: i64,
    /// 終わりの番号 (含まない)。
    end: i64,
    /// 進む向き (1 か -1)。
    step: i64,
    /// 交わる側の番号のずれ (正の向きなら 0、負の向きなら 1)。
    shift: i64,
    /// 始点から最初の真ん中までの長さ。
    first: Units,
    /// 始点から制御点までの長さ (進む向きを正に)。
    control: Units,
    /// 始点から終点までの長さ (進む向きを正に)。
    whole: Units,
}

impl Axis {
    /// 始点・制御点・終点の一つの軸の座標から。
    ///
    /// # 契約
    /// - 後: 両端を除く真ん中の番号の範囲と、進む向きを正にした長さ @test(the_worked_pieces_cross_the_measured_columns)
    fn new(from: Units, control: Units, to: Units) -> Axis {
        if to > from {
            let at = floor_div(from.0.wrapping_add(32), 64);
            let end = floor_div(to.0.wrapping_sub(33), 64).wrapping_add(1);
            let first = center(at) - from;
            Axis { at, end, step: 1, shift: 0, first, control: control - from, whole: to - from }
        } else {
            let at = floor_div(from.0.wrapping_sub(33), 64);
            let end = floor_div(to.0.wrapping_add(32), 64).wrapping_sub(1);
            let first = from - center(at);
            Axis { at, end, step: -1, shift: 1, first, control: from - control, whole: from - to }
        }
    }

    /// 次の真ん中へ進む。
    const fn advance(&mut self) {
        self.at = self.at.wrapping_add(self.step);
    }

    /// 終わったか。
    const fn done(&self) -> bool {
        self.at == self.end
    }

    /// 交わりの番号。
    const fn crossing(&self) -> i64 {
        self.at.wrapping_add(self.shift)
    }

    /// 長さを 2^`by` 分の 1 に丸める。
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn shrink(&mut self, by: usize) {
        if by == 0 {
            return;
        }
        let half = Wrapping(1i64) << by.saturating_sub(1);
        for length in [&mut self.first, &mut self.control, &mut self.whole] {
            *length = (*length + half) >> by;
        }
    }
}

/// 列か行 `k` の真ん中の座標。
fn center(k: i64) -> Units {
    Wrapping(k) * Wrapping(64) + Wrapping(32)
}

/// 単調な片の歩み: 次の (列, 行) の真ん中での陰関数の値と、その差分。
struct Walk {
    /// 縦横の軸。
    x: Axis,
    y: Axis,
    /// 曲がる向き (端への弦に対する制御点の側)。
    turn: Units,
    /// 陰関数の値。
    value: Units,
    /// 横と縦へ一つ進むときの値の変わり。
    along: Units,
    up: Units,
    /// 差分の差分 (横・縦・混ざったもの)。
    along2: Units,
    up2: Units,
    mixed: Units,
}

impl Walk {
    /// 片の始点・制御点・終点から。
    ///
    /// # 契約
    /// - 前: 片は単調で、三点は一直線でない
    /// - 拒む: 大きさの上限 ([`SIDE_BITS`]・[`CROSS_BITS`]) を超えれば `None`
    /// - 後: 最初の真ん中での陰関数の値と差分 @test(the_worked_pieces_cross_the_measured_columns)
    fn new(from: At, control: At, to: At) -> Option<Walk> {
        let mut x = Axis::new(from.0, control.0, to.0);
        let mut y = Axis::new(from.1, control.1, to.1);
        let two = Wrapping(2i64);
        let cross = |x: &Axis, y: &Axis| two * (x.control * y.whole - x.whole * y.control);
        let cross_bits = u64::BITS.saturating_sub(cross(&x, &y).0.unsigned_abs().leading_zeros());
        let side_bits = u64::BITS.saturating_sub(x.whole.max(y.whole).0.unsigned_abs().leading_zeros());
        if side_bits > SIDE_BITS || cross_bits > CROSS_BITS {
            return None;
        }
        // 大きな片は長さの精度を落とす。
        let coarse: usize = match cross_bits.saturating_add(side_bits) {
            0..=29 => 0,
            30..=32 => 1,
            33..=35 => 2,
            36.. => 3,
        };
        x.shrink(coarse);
        y.shrink(coarse);
        let turn = cross(&x, &y);
        let pitch = 6usize.saturating_sub(coarse);
        let (ax, ay) = (x.whole - two * x.control, y.whole - two * y.control);
        let (a, b, c) = (ay * ay, -ax * ay, ax * ax);
        let (r, s) = (turn * y.control, turn * x.control);
        let (dx, dy) = (x.first, y.first);
        let bias = Wrapping(i64::from(x.step != y.step));
        let walk = if side_bits <= 7 {
            // 小さな片 (長い辺が 127 以下) は丸めの無い式。
            let one = Wrapping(1i64) << pitch;
            let double = pitch.saturating_mul(2);
            Walk {
                value: dx * (a * dx + two * b * dy + two * r) + dy * (c * dy - two * s) + bias,
                along: ((one + two * dx) * a + two * b * dy + two * r) << pitch,
                up: ((one + two * dy) * c + two * b * dx - two * s) << pitch,
                along2: a << double,
                up2: c << double,
                mixed: b << double.saturating_add(1),
                turn,
                x,
                y,
            }
        } else {
            let below = pitch.saturating_sub(1);
            let half = Wrapping(1i64) << below;
            Walk {
                value: dx * (((a >> 1) * dx + b * dy + r) >> pitch) + dy * (((c >> 1) * dy - s) >> pitch) + bias,
                along: (dx + half) * a + b * dy + r,
                up: (dy + half) * c + b * dx - s,
                along2: a << below,
                up2: c << below,
                mixed: b << pitch,
                turn,
                x,
                y,
            }
        };
        Some(walk)
    }

    /// 次に横へ進むか (偽なら縦へ進んで行の交わりを出す)。
    fn sideways(&self) -> bool {
        let zero = Wrapping(0);
        if self.turn > zero { self.value < zero || self.up > self.up2 } else { self.value >= zero && self.along <= self.along2 }
    }

    /// 行と列の交わりを `rows` と `columns` へ足す。
    ///
    /// # 契約
    /// - 後: 片が真ん中を横切る行と列ごとに一度、交わりを足した。行は上向き、列は左向きが灯り始め @test(the_worked_pieces_cross_the_measured_columns)
    fn trace(mut self, rows: &mut Lines, columns: &mut Lines) {
        let (up, left) = (self.y.step > 0, self.x.step < 0);
        while !self.x.done() && !self.y.done() {
            if self.sideways() {
                columns.cross(self.x.at, self.y.crossing(), left);
                self.x.advance();
                self.value += self.along;
                self.along += self.along2 + self.along2;
                self.up += self.mixed;
            } else {
                rows.cross(self.y.at, self.x.crossing(), up);
                self.y.advance();
                self.value += self.up;
                self.up += self.up2 + self.up2;
                self.along += self.mixed;
            }
        }
        while !self.y.done() {
            rows.cross(self.y.at, self.x.crossing(), up);
            self.y.advance();
        }
        while !self.x.done() {
            columns.cross(self.x.at, self.y.crossing(), left);
            self.x.advance();
        }
    }
}

/// 続く二つの制御点の間の点の丸め方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Midpoint {
    /// 横も縦も半分を大きい方へ (GDI)。
    #[default]
    Upward,
    /// 横も縦も小さい方へ (対称なグリッドフィットの印の無い大きさの DirectWrite)。
    Downward,
}

/// 走査変換の途中: 行ごとの交わりと、歩いている輪郭の頂点。
#[derive(Default)]
pub struct Scan {
    /// 間の点の丸め方。
    midpoint: Midpoint,
    /// 行ごとの列の交わり。
    rows: Lines,
    /// 列ごとの行の交わり。
    columns: Lines,
}

/// 輪郭の一回りの頂点の並び (同じ位置の続きは除く)。
struct Vertices {
    /// 二つ前の頂点 (始点の次へ進むまで `None`)。
    before: Option<At>,
    /// 今の頂点。
    now: At,
    /// 始点の次の頂点。
    second: Option<At>,
}

impl Scan {
    /// 間の点の丸め方が `midpoint` の、交わりの無い走査。
    ///
    /// # 契約
    /// - 後: 交わりは無い @test(a_midpoint_between_two_controls_rounds_by_the_rule)
    #[must_use]
    pub fn rounding(midpoint: Midpoint) -> Scan {
        Scan { midpoint, ..Scan::default() }
    }

    /// `dropout` で補うための交わりの無い走査: [`Dropout::SmartWithStubs`] は交わりの位置も覚える。
    ///
    /// # 契約
    /// - 後: 交わりは無い @test(the_smart_dropout_lights_the_nearer_sample)
    #[must_use]
    pub fn filling(dropout: Dropout) -> Scan {
        let mut scan = Scan::default();
        if dropout == Dropout::SmartWithStubs {
            scan.rows.positions = Some(BTreeMap::new());
            scan.columns.positions = Some(BTreeMap::new());
        }
        scan
    }

    /// 続く二つの制御点の間の曲線の上の点。
    fn middle(&self, p: At, q: At) -> At {
        let up = match self.midpoint {
            Midpoint::Upward => Wrapping(1),
            Midpoint::Downward => Wrapping(0),
        };
        ((p.0 + q.0 + up) >> 1, (p.1 + q.1 + up) >> 1)
    }

    /// 頂点 `next` へ進む: 今の頂点が行の真ん中に乗っていれば、前後の向きから交わりを足す。
    fn vertex(&mut self, vertices: &mut Vertices, next: At) {
        if next == vertices.now {
            return;
        }
        if vertices.second.is_none() {
            vertices.second = Some(next);
        }
        if let Some(before) = vertices.before {
            self.turn(before, vertices.now, next);
        }
        vertices.before = Some(vertices.now);
        vertices.now = next;
    }

    /// 頂点 `at` (前は `before`、次は `after`) の行と列の交わり。
    fn turn(&mut self, before: At, at: At, after: At) {
        let toward = |from: At, to: At| ((to.0 - from.0).0.signum(), (to.1 - from.1).0.signum());
        let (arrive, leave) = (toward(before, at), toward(at, after));
        let add = |lines: &mut Lines, line: Units, across: Units, starts: bool, ends: bool| {
            if starts {
                lines.cross(floor_div(line.0, 64), floor_div(across.0.wrapping_add(31), 64), true);
            }
            if ends {
                lines.cross(floor_div(line.0, 64), floor_div(across.0.wrapping_add(32), 64), false);
            }
        };
        if at.1.0.rem_euclid(64) == 32 {
            let (starts, ends) = corner(Bend { before: arrive, after: leave });
            add(&mut self.rows, at.1, at.0, starts, ends);
        }
        if at.0.0.rem_euclid(64) == 32 {
            let sideways = |(x, y): (i64, i64)| (y.wrapping_neg(), x);
            let (ends, starts) = corner(Bend { before: sideways(arrive), after: sideways(leave) });
            add(&mut self.columns, at.0, at.1, starts, ends);
        }
    }

    /// 直線の辺の行と列の交わり。
    ///
    /// # 契約
    /// - 後: 上りの辺と左向きの辺は灯り始め、下りの辺と右向きの辺は灯り終えの交わり ([`Lines::edge`]) を足した @test(straight_edges_light_the_centers_on_both_sides)
    fn edge(&mut self, from: At, to: At) {
        let turned = |at: At| (at.1, at.0);
        self.rows.edge(turned(from), turned(to), to.1 > from.1);
        self.columns.edge(from, to, to.0 < from.0);
    }

    /// 二次曲線を単調な片に分けて、片ごとの交わりを足す。
    ///
    /// # 契約
    /// - 拒む: 片が [`Walk::new`] の上限を超えれば `None`
    /// - 後: 縦の極値、横の極値、[`LONGEST`] の順に分けた片ごとに、終点を頂点にしてから交わりを足した @test(curves_stay_near_the_exact_parabola)
    fn curve(&mut self, vertices: &mut Vertices, from: At, control: At, to: At) -> Option<()> {
        // 分けた後ろ半分は積んでおき、前の半分から順に片付ける。
        let mut rest = vec![(from, control, to)];
        while let Some((from, control, to)) = rest.pop() {
            let (a, b) = (control.0 - from.0, control.1 - from.1);
            let (c, d) = (to.0 - control.0, to.1 - control.1);
            let long = |from: Units, to: Units| (to - from).0.unsigned_abs() > LONGEST.unsigned_abs();
            if opposite(b, d) {
                let (y, left, x, right) = extremum((from.1, from.0), (control.1, control.0), (b, a), (d, c));
                rest.push(((x, y), (right, y), to));
                rest.push((from, (left, y), (x, y)));
            } else if opposite(a, c) {
                let (x, low, y, high) = extremum(from, control, (a, b), (c, d));
                rest.push(((x, y), (x, high), to));
                rest.push((from, (x, low), (x, y)));
            } else if long(from.0, to.0) || long(from.1, to.1) {
                let half = |p: At, q: At| ((p.0 + q.0) >> 1, (p.1 + q.1) >> 1);
                let (left, right) = (half(from, control), half(control, to));
                let middle = half(left, right);
                rest.push((middle, right, to));
                rest.push((from, left, middle));
            } else {
                self.vertex(vertices, to);
                if b * c == a * d {
                    self.edge(from, to);
                } else {
                    Walk::new(from, control, to)?.trace(&mut self.rows, &mut self.columns);
                    let points = [from, control, to];
                    self.rows.curve_positions(points.map(|(x, y)| (y.0, x.0)));
                    self.columns.curve_positions(points.map(|(x, y)| (x.0, y.0)));
                }
            }
        }
        Some(())
    }

    /// 一つの輪郭の交わりを足す。
    ///
    /// # 契約
    /// - 拒む: 曲線の片が走査できる大きさを超えれば `None`
    /// - 後: 点が一つ以下の輪郭は何も足さない。他は終わりの点 (制御点なら前の点か間の点) から一回りの辺と曲線の交わりを足した @test(straight_edges_light_the_centers_on_both_sides)
    #[flux_rs::spec(fn(&mut Self, &[Point]) -> Option<()>)]
    pub fn contour(&mut self, points: &[Point]) -> Option<()> {
        let at = |point: &Point| (Wrapping(point.x), Wrapping(point.y));
        let (Some((last, fore)), true) = (points.split_last(), points.len() > 1) else { return Some(()) };
        let before = fore.last()?;
        // 始点: 終わりの点が曲線の上ならそこ、制御点ならその前の点か間の点で、終わりの点を最初にたどる。
        let start = if last.on { at(last) } else if before.on { at(before) } else { self.middle(at(before), at(last)) };
        let mut path: Vec<Point> = Vec::with_capacity(points.len());
        if last.on {
            path.extend(points);
        } else {
            path.push(*last);
            path.extend(fore);
        }
        let mut vertices = Vertices { before: None, now: start, second: None };
        let mut now = start;
        let mut rest = path.iter().peekable();
        while let Some(point) = rest.next() {
            if point.on {
                self.vertex(&mut vertices, at(point));
                self.edge(now, at(point));
                now = at(point);
                continue;
            }
            let to = match rest.peek() {
                Some(next) if next.on => at(next),
                Some(next) => self.middle(at(point), at(next)),
                None => start,
            };
            if rest.peek().is_some_and(|next| next.on) {
                rest.next();
            }
            self.curve(&mut vertices, now, at(point), to)?;
            now = to;
        }
        if let (Some(before), Some(second)) = (vertices.before, vertices.second) {
            self.turn(before, vertices.now, second);
        }
        Some(())
    }

    /// 行ごとの灯りの範囲 (行の番号の順)。細い所で欠ける標本は `dropout` の決まりで補う。
    ///
    /// # 契約
    /// - 拒む: 灯り始めと灯り終えの数が合わない行か列があれば `None`
    /// - 後: 並べた灯り始めと灯り終えを順に組にした、空でない範囲と、`dropout` の補う標本 ([`Scan::filled`])。範囲は重なることもある @test(straight_edges_light_the_centers_on_both_sides)
    #[must_use]
    pub fn spans(&self, dropout: Dropout) -> Option<Vec<(i64, Vec<Span>)>> {
        let pairs = self.rows.pairs()?;
        let mut lit = bare(&pairs);
        match dropout {
            Dropout::Off => {}
            Dropout::WithStubs => self.filled(&pairs, &mut lit, dropout)?,
            Dropout::WithoutStubs => self.filled(&pairs, &mut lit, dropout)?,
            // 位置を覚えていない走査 ([`Scan::filling`] で作らない走査) は答えない。
            Dropout::SmartWithStubs => {
                (self.rows.positions.is_some() && self.columns.positions.is_some()).then_some(())?;
                self.filled(&pairs, &mut lit, dropout)?;
            }
        }
        Some(lit.into_iter().collect())
    }

    /// 二つの真ん中の間に落ちた細い所に、左か下の標本を補う。
    ///
    /// # 契約
    /// - 前: `pairs` は行の交わりの組、`lit` は行ごとの灯り
    /// - 拒む: 灯り始めと灯り終えの数が合わない列があれば `None`
    /// - 後: 始めと終わりが同じ番号の組のうち、両側のどちらの標本も灯っておらず、前後の行 (列) のどちらへも輪郭が続くもの (`dropout` が [`Dropout::WithoutStubs`] でなければ続かないものも) ごとに、行を下から先に、列は上から、番号の一つ前の標本 ([`Dropout::SmartWithStubs`] は [`Lines::nearer`] の標本) を灯した (足した標本も灯りに数える) @test(a_thin_stroke_keeps_a_sample) @test(the_upper_of_two_thin_strokes_is_kept)
    #[flux_rs::spec(fn(&Self, &[(i64, Vec<Span>)], &mut BTreeMap<i64, Vec<Span>>, Dropout) -> Option<()>)]
    fn filled(&self, pairs: &[(i64, Vec<Span>)], lit: &mut BTreeMap<i64, Vec<Span>>, dropout: Dropout) -> Option<()> {
        let (stubs, smart) = (dropout != Dropout::WithoutStubs, dropout == Dropout::SmartWithStubs);
        let is_lit = |lit: &BTreeMap<i64, Vec<Span>>, row: i64, column: i64| lit.get(&row).is_some_and(|spans| spans.iter().any(|(start, end)| (*start..*end).contains(&column)));
        // 行 (列) `line` の番号 `at` の所から、隣の行 (列) へ続く輪郭があるか。
        let goes_on = |along: &Lines, across: &Lines, line: i64, at: i64| {
            let before = at.wrapping_sub(1);
            let side = |next: i64, between: i64| along.count(next, at).saturating_add(across.count(before, between)).saturating_add(across.count(at, between)) >= 2;
            side(line.wrapping_add(1), line.wrapping_add(1)) && side(line.wrapping_sub(1), line)
        };
        for (row, spans) in pairs {
            for (at, _) in spans.iter().filter(|(start, end)| start == end) {
                let left = at.wrapping_sub(1);
                if !is_lit(lit, *row, left) && !is_lit(lit, *row, *at) && (stubs || goes_on(&self.rows, &self.columns, *row, *at)) {
                    let lone = self.rows.nearer(*row, *at).filter(|_| smart).absent(Absent::Omitted, left);
                    lit.entry(*row).or_default().push((lone, lone.wrapping_add(1)));
                }
            }
        }
        for (column, spans) in self.columns.pairs()? {
            for (at, _) in spans.iter().rev().filter(|(start, end)| start == end) {
                let below = at.wrapping_sub(1);
                if !is_lit(lit, below, column) && !is_lit(lit, *at, column) && (stubs || goes_on(&self.columns, &self.rows, column, *at)) {
                    let lone = self.columns.nearer(column, *at).filter(|_| smart).absent(Absent::Omitted, below);
                    lit.entry(lone).or_default().push((column, column.wrapping_add(1)));
                }
            }
        }
        Some(())
    }
}

/// 行ごとの、標本の真ん中を含む灯りの範囲 (補う前)。
///
/// # 契約
/// - 前: `pairs` は行の交わりの組
/// - 後: 並べた灯り始めと灯り終えを順に組にした、空でない範囲。逆の組 (輪郭が裏返しに重なる所) も、二つの番号の間を灯す @test(straight_edges_light_the_centers_on_both_sides) @test(a_reversed_overlap_is_lit)
fn bare(pairs: &[(i64, Vec<Span>)]) -> BTreeMap<i64, Vec<Span>> {
    let mut lit = BTreeMap::new();
    for (row, spans) in pairs {
        let mut kept: Vec<Span> = Vec::new();
        for &(start, end) in spans {
            if start != end {
                kept.push((start.min(end), start.max(end)));
            }
        }
        lit.insert(*row, kept);
    }
    lit
}

/// 二つの差の符号が反対か (どちらも 0 でない)。
const fn opposite(p: Units, q: Units) -> bool {
    p.0.signum().wrapping_mul(q.0.signum()) < 0
}

/// 曲線を、向きの変わる軸 (主の軸) の極値で分ける位置。引数は (主の軸, もう一つの軸) の組で、`before` は始点から制御点、`after` は制御点から
/// 終点への差。
///
/// # 契約
/// - 前: `before` と `after` の主の軸の符号は反対
/// - 後: (主の軸の極値, 前の片の制御点, 分ける点, 後ろの片の制御点)。主の軸の他は [`nearest`] で丸めた値 @test(curves_stay_near_the_exact_parabola)
fn extremum(from: At, control: At, before: (Units, Units), after: (Units, Units)) -> (Units, Units, Units, Units) {
    let whole = before.0 - after.0;
    let left = from.1 + over(before.1 * before.0, whole);
    let right = control.1 + over(after.1 * before.0, whole);
    let at = left + over((right - left) * before.0, whole);
    (from.0 + over(before.0 * before.0, whole), left, at, right)
}

#[cfg(test)]
mod tests;
