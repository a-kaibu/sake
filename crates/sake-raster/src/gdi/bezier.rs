//! 3 次のベジェを折れ線にする、GDI の hybrid forward differencing。
//!
//! 弦からのずれが 2/3 画素を超える所で分ける (kikizake の GDI.PATH.FLATTENHFD、FlattenPath の返す点と同じ)。

use sake_num::{Absent, Clamped, OrAbsent as _};

/// 28.4 から 18.14 へ。
const INITIAL_SHIFT: u32 = 10;
/// 18.14 から 15.17 へ。
const ADDITIONAL_SHIFT: u32 = 3;
const SHIFT: u32 = INITIAL_SHIFT + ADDITIONAL_SHIFT;
const ROUND: i128 = 1 << (SHIFT - 1);
/// 18.14 の 2/3 画素の 6 倍。
const TEST_INITIAL: i128 = 6 * 0x2aa0;
/// GDI+ の描き込みの、18.14 の 1/4 画素の 6 倍。
const QUARTER_INITIAL: i128 = 6 * 0x1000;
/// 32 ビットの平坦化の届く範囲。制御点のどれかが囲む箱の角からこれ以上離れると、GDI は 64 ビットの方を使う。
const MAX_SIZE: i128 = 0x4000 + 16;

#[derive(Clone, Copy)]
struct Basis {
    e0: i128,
    e1: i128,
    e2: i128,
    e3: i128,
}

impl Basis {
    /// ベジェの forward differencing の係数を作る。
    const fn new(p: [i128; 4]) -> Self {
        Basis {
            e0: p[0] << INITIAL_SHIFT,
            e1: p[3].saturating_sub(p[0]) << INITIAL_SHIFT,
            e2: p[1].saturating_sub(p[2].saturating_mul(2)).saturating_add(p[3]).saturating_mul(6) << INITIAL_SHIFT,
            e3: p[0].saturating_sub(p[1].saturating_mul(2)).saturating_add(p[2]).saturating_mul(6) << INITIAL_SHIFT,
        }
    }
    /// 曲線の弦からのずれの係数の大きさを返す。
    fn error(&self) -> i128 {
        self.e2.abs().max(self.e3.abs())
    }
    /// 倍の歩みへ戻したときの誤差係数の大きさを返す。
    fn parent_error_by4(&self) -> i128 {
        self.e3.abs().max(self.e2.saturating_mul(2).saturating_sub(self.e3).abs())
    }
    /// 現在の係数の丸めた 28.4 の座標を返す。
    const fn value(&self) -> i128 {
        self.e0.saturating_add(ROUND) >> SHIFT
    }
    /// 初期の誤差が収まるまで歩みを半分にする。
    #[flux_rs::spec(fn(&mut Self, u32))]
    const fn lazy_halve(&mut self, shift: u32) {
        self.e2 = self.e2.saturating_add(self.e3) >> 1;
        self.e1 = self.e1.saturating_sub(self.e2 >> shift) >> 1;
    }
    /// 係数を走査する精度へそろえる。
    #[flux_rs::spec(fn(&mut Self, u32))]
    const fn steady(&mut self, shift: u32) {
        self.e0 <<= ADDITIONAL_SHIFT;
        self.e1 <<= ADDITIONAL_SHIFT;
        if shift < ADDITIONAL_SHIFT {
            self.e2 <<= ADDITIONAL_SHIFT.saturating_sub(shift);
            self.e3 <<= ADDITIONAL_SHIFT.saturating_sub(shift);
        } else {
            self.e2 >>= shift.saturating_sub(ADDITIONAL_SHIFT);
            self.e3 >>= shift.saturating_sub(ADDITIONAL_SHIFT);
        }
    }
    /// 走査中の歩みを半分にする。
    const fn halve(&mut self) {
        self.e2 = self.e2.saturating_add(self.e3) >> 3;
        self.e1 = self.e1.saturating_sub(self.e2) >> 1;
        self.e3 >>= 2;
    }
    /// 走査中の歩みを倍にする。
    const fn double(&mut self) {
        self.e1 = self.e1.saturating_add(self.e1).saturating_add(self.e2);
        self.e3 <<= 2;
        self.e2 = (self.e2 << 3).saturating_sub(self.e3);
    }
    /// forward differencing を 1 歩進める。
    const fn step(&mut self) {
        self.e0 = self.e0.saturating_add(self.e1);
        let t = self.e2;
        self.e1 = self.e1.saturating_add(t);
        self.e2 = self.e2.saturating_add(t.saturating_sub(self.e3));
        self.e3 = t;
    }
}

/// つながった 3 次のベジェの列 (最初の点のあとに制御点 2 つと終点の組が続く) の折れ線。
///
/// # 契約
/// - 後: 最初の点から始まり、区間ごとに [`flatten`] の点が続く。点が無ければ空 @test(sake::guests gdicurve::the_default_host_matches_windows)
#[must_use]
pub fn chain(controls: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let Some((&first, rest)) = controls.split_first() else {
        return Vec::new();
    };
    let mut out = vec![first];
    let mut start = first;
    for &[c1, c2, end] in rest.as_chunks::<3>().0 {
        out.extend(flatten([start, c1, c2, end]));
        start = end;
    }
    out
}

/// 28.4 の 3 次のベジェの折れ線の、始点より後の点。
///
/// # 契約
/// - 後: 最後の点は終点から 一画素以内 @test(curves_end_where_they_should)
#[must_use]
pub fn flatten(p: [(i64, i64); 4]) -> Vec<(i64, i64)> {
    match placed(p) {
        Some(within) => stepped(within, TEST_INITIAL),
        None => flatten_large(p),
    }
}

/// GDI+ の描き込みが使う、弦からのずれを 1/4 画素にした [`flatten`]。制御点が 1024 画素より離れれば `None`。
///
/// # 契約
/// - 拒む: 制御点のどれかが囲む箱の角から [`MAX_SIZE`] 以上離れれば `None`
/// - 後: 始点より後の点 @test(sake::guests gdipelli::the_default_host_matches_windows)
#[must_use]
pub fn flatten_quarter(p: [(i64, i64); 4]) -> Option<Vec<(i64, i64)>> {
    placed(p).map(|within| stepped(within, QUARTER_INITIAL))
}

/// 箱の角からの位置にした制御点。
#[derive(Clone, Copy)]
struct Placed {
    left: i128,
    top: i128,
    px: [i128; 4],
    py: [i128; 4],
}

fn placed(p: [(i64, i64); 4]) -> Option<Placed> {
    let left = i128::from(p.iter().map(|q| q.0).min().absent(Absent::Empty, 0)).saturating_sub(16);
    let top = i128::from(p.iter().map(|q| q.1).min().absent(Absent::Empty, 0)).saturating_sub(16);
    let px = p.map(|q| i128::from(q.0).saturating_sub(left));
    let py = p.map(|q| i128::from(q.1).saturating_sub(top));
    px.iter().chain(py.iter()).all(|&v| v < MAX_SIZE).then_some(Placed { left, top, px, py })
}

/// 始めの誤りの限り `initial` で、歩みを分けながら点を出す。
fn stepped(Placed { left, top, px, py }: Placed, initial: i128) -> Vec<(i64, i64)> {
    let test = initial << ADDITIONAL_SHIFT;
    let mut x = Basis::new(px);
    let mut y = Basis::new(py);
    let mut steps: u128 = 1;
    let mut shift = 0u32;
    while x.error() > initial << shift || y.error() > initial << shift {
        shift = shift.saturating_add(2);
        x.lazy_halve(shift);
        y.lazy_halve(shift);
        steps <<= 1;
    }
    x.steady(shift);
    y.steady(shift);
    x.step();
    y.step();
    steps = steps.saturating_sub(1);
    let mut out = Vec::new();
    loop {
        out.push((i64::clamped(x.value().saturating_add(left)), i64::clamped(y.value().saturating_add(top))));
        if steps == 0 {
            return out;
        }
        if x.error().max(y.error()) > test {
            x.halve();
            y.halve();
            steps <<= 1;
        }
        while steps & 1 == 0 && x.parent_error_by4() <= test >> 2 && y.parent_error_by4() <= test >> 2 {
            x.double();
            y.double();
            steps >>= 1;
        }
        steps = steps.saturating_sub(1);
        x.step();
        y.step();
    }
}


/// 36.28 の点。
type Wide = [i128; 2];

/// 36.28 の値を最も近い 28.4 へ (中央は上へ)。
const fn rounded(value: i128) -> i128 {
    value.saturating_add(1 << 27) >> 28
}

/// 二つの点の中央。
const fn middle(a: Wide, b: Wide) -> Wide {
    [a[0].saturating_add(b[0]) >> 1, a[1].saturating_add(b[1]) >> 1]
}

/// 曲線を中央で二つに分ける。
const fn halves([a, b, c, d]: [Wide; 4]) -> [[Wide; 4]; 2] {
    let (ab, bc, cd) = (middle(a, b), middle(b, c), middle(c, d));
    let (left, right) = (middle(ab, bc), middle(bc, cd));
    let center = middle(left, right);
    [[a, ab, left, center], [center, right, cd, d]]
}

/// 制御点の折れの大きさの 6 倍。
fn bend([a, b, c, d]: [Wide; 4]) -> i128 {
    let turn = |start: i128, middle: i128, end: i128| start.saturating_sub(middle.saturating_mul(2)).saturating_add(end).saturating_abs().saturating_mul(6);
    [turn(a[0], b[0], c[0]), turn(a[1], b[1], c[1]), turn(b[0], c[0], d[0]), turn(b[1], c[1], d[1])].into_iter().max().absent(Absent::Empty, 0)
}

/// 折れが `limit` 以下になるまで二つずつに分けた曲線を、始点の側から並べる。
fn pieces(curve: [Wide; 4], limit: i128) -> Vec<[Wide; 4]> {
    let mut out = Vec::new();
    let mut left = vec![curve];
    while let Some(curve) = left.pop() {
        if bend(curve) <= limit {
            out.push(curve);
        } else {
            let [first, second] = halves(curve);
            left.extend([second, first]);
        }
    }
    out
}

/// 大きい曲線の平坦化。36.28 で粗く分け、制御点を 28.4 へ丸め直してから細かく分ける。
fn flatten_large(p: [(i64, i64); 4]) -> Vec<(i64, i64)> {
    let whole = p.map(|(x, y)| [i128::from(x) << 28, i128::from(y) << 28]);
    let coarse = pieces(whole, 196_608 << 28).into_iter().map(|curve| curve.map(|point| point.map(|v| rounded(v) << 28)));
    let fine = coarse.flat_map(|curve| pieces(curve, 4 << 32));
    fine.map(|[.., end]| end.map(|v| i64::clamped(rounded(v)))).map(|[x, y]| (x, y)).collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{flatten, flatten_quarter};

    fn point() -> impl Strategy<Value = (i64, i64)> {
        prop_oneof![(-9000i64..9000, -9000i64..9000), (-(1i64 << 31)..1 << 31, -(1i64 << 31)..1 << 31)]
    }

    proptest! {
        /// 小さい曲線でも大きい曲線でも、最後の点は終点から 一画素以内で、どの点も制御点を囲む箱の一画素外までに入る。
        #[test]
        fn curves_end_where_they_should(a in point(), b in point(), c in point(), d in point()) {
            let line = flatten([a, b, c, d]);
            prop_assert!(line.last().is_some_and(|end| end.0.abs_diff(d.0) < 16 && end.1.abs_diff(d.1) < 16));
            let around = |v: i64, all: [i64; 4]| all.iter().min().is_some_and(|low| v >= low.saturating_sub(16)) && all.iter().max().is_some_and(|high| v <= high.saturating_add(16));
            for (x, y) in line {
                prop_assert!(around(x, [a.0, b.0, c.0, d.0]) && around(y, [a.1, b.1, c.1, d.1]), "({x}, {y})");
            }
        }
    }

    proptest! {
        /// 1024 画素より小さい曲線の細かい折れ線も、終点の一画素以内で終わる。
        #[test]
        fn a_finer_line_ends_where_it_should(a in (0i64..8000, 0i64..8000), b in (0i64..8000, 0i64..8000), c in (0i64..8000, 0i64..8000), d in (0i64..8000, 0i64..8000)) {
            let line = flatten_quarter([a, b, c, d]);
            prop_assert!(line.is_some_and(|line| line.last().is_some_and(|end| end.0.abs_diff(d.0) < 16 && end.1.abs_diff(d.1) < 16)));
        }
    }
}
