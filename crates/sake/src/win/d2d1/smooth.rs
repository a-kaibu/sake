//! 三次のベジェを、離れ方の限りに入る線に分ける浮動小数点の計算。
//!
//! 前進差分で歩き、二次の差分の大きさで歩幅を半分か倍にする。線を太らせるときは倍精度で、遠くの曲線を切るときは単精度で計算する
//! (guest/d2dstroke.golden の trace.curve と ring の行、guest/d2dshape.golden の edge.odd の行)。

use crate::win::real::{Double, Real};

/// 曲線を分ける計算の数。
pub(super) trait Number: Copy {
    /// 和。
    ///
    /// # 契約
    /// - 後: 丸めた和
    fn plus(self, other: Self) -> Self;

    /// 差。
    ///
    /// # 契約
    /// - 後: 丸めた差
    fn minus(self, other: Self) -> Self;

    /// 積。
    ///
    /// # 契約
    /// - 後: 丸めた積
    fn times(self, other: Self) -> Self;

    /// 単精度の数 `value` と同じ値の数。
    ///
    /// # 契約
    /// - 後: 同じ値
    fn wide(value: Real) -> Self;

    /// 大きさが `most` より大きいか。
    ///
    /// # 契約
    /// - 後: 符号を除いた数が `most` より大きければ `true`。NaN なら `false`
    fn past(self, most: Self) -> bool;

    /// 二つの大きさの大きい方。
    ///
    /// # 契約
    /// - 後: 符号を除いた自身が大きければ自身、他は (NaN でも) 符号を除いた `other`
    fn greater(self, other: Self) -> Self;
}

impl Number for Real {
    fn plus(self, other: Real) -> Real {
        self + other
    }

    fn minus(self, other: Real) -> Real {
        self - other
    }

    fn times(self, other: Real) -> Real {
        self * other
    }

    fn wide(value: Real) -> Real {
        value
    }

    fn past(self, most: Real) -> bool {
        most.below(self.abs())
    }

    fn greater(self, other: Real) -> Real {
        self.abs().larger(other.abs())
    }
}

impl Number for Double {
    fn plus(self, other: Double) -> Double {
        self + other
    }

    fn minus(self, other: Double) -> Double {
        self - other
    }

    fn times(self, other: Double) -> Double {
        self * other
    }

    fn wide(value: Real) -> Double {
        Double::of(value)
    }

    fn past(self, most: Double) -> bool {
        most.below(self.abs())
    }

    fn greater(self, other: Double) -> Double {
        self.abs().larger(other.abs())
    }
}

/// 歩幅を半分にできる回数。
const DEEPEST: u32 = 10;

/// 横と縦の一組。
type Pair<T> = [T; 2];

/// 曲線の前進差分。
#[derive(Clone, Copy, Debug)]
struct Strider<T> {
    /// 位置。
    at: Pair<T>,
    /// 一歩の進み。
    step: Pair<T>,
    /// 終わりの側の二次の差分。
    bend: Pair<T>,
    /// 始めの側の二次の差分。
    turn: Pair<T>,
    /// 残りの歩みの数。
    left: u32,
    /// 歩幅を半分にした回数。
    depth: u32,
}

/// 向きごとの計算。
///
/// # 契約
/// - 後: 横どうし、縦どうしの `change` の答え
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn<T, F>([T; 2], [T; 2], F) -> [T; 2])]
fn each<T: Copy, F: Fn(T, T) -> T>([a, b]: Pair<T>, [c, d]: Pair<T>, change: F) -> Pair<T> {
    [change(a, c), change(b, d)]
}

/// 二つの向きの差分の大きさ。
///
/// # 契約
/// - 後: 大きい方の大きさ @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn<T>([T; 2]) -> T)]
fn size<T: Number>([x, y]: Pair<T>) -> T {
    x.greater(y)
}

impl<T: Number> Strider<T> {
    /// 曲線 `[a, b, c, d]` を一歩で歩く差分。
    ///
    /// # 契約
    /// - 後: 始めの点にいて、一歩で終わりの点に着く差分 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn([[T; 2]; 4]) -> Strider<T>)]
    fn new([a, b, c, d]: [Pair<T>; 4]) -> Strider<T> {
        let [two, six] = [2.0, 6.0].map(|value| T::wide(Real::of(value)));
        let bend = |first: Pair<T>, middle: Pair<T>, last: Pair<T>| {
            each(each(first, middle, |first, middle| first.minus(middle.times(two))), last, |held, last| held.plus(last).times(six))
        };
        Strider { at: a, step: each(d, a, Number::minus), bend: bend(b, c, d), turn: bend(a, b, c), left: 1, depth: 0 }
    }

    /// 歩幅を半分にする。
    ///
    /// # 契約
    /// - 後: 同じ曲線を倍の数の点で歩く差分 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn halved(self) -> Strider<T> {
        let [eighth, half, quarter] = [0.125, 0.5, 0.25].map(|value| T::wide(Real::of(value)));
        let bend = each(self.bend, self.turn, |bend, turn| bend.plus(turn).times(eighth));
        Strider {
            at: self.at,
            step: each(self.step, bend, |step, bend| step.minus(bend).times(half)),
            bend,
            turn: self.turn.map(|turn| turn.times(quarter)),
            left: self.left.saturating_mul(2),
            depth: self.depth.saturating_add(1),
        }
    }

    /// 残りの歩みが偶数で、離れ方が限りの四分の一 `quarter` に入る間、歩幅を倍にする。
    ///
    /// # 契約
    /// - 後: 倍にできなくなった差分 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn widened(mut self, quarter: T) -> Strider<T> {
        let [two, four] = [2.0, 4.0].map(|value| T::wide(Real::of(value)));
        while self.left & 1 == 0 && self.left != 0 {
            let next = each(self.bend, self.turn, |bend, turn| bend.times(two).minus(turn));
            if self.turn.iter().chain(&next).any(|value| value.past(quarter)) {
                break;
            }
            self.step = each(self.step, self.bend, |step, bend| step.times(two).plus(bend));
            self.turn = self.turn.map(|turn| turn.times(four));
            self.bend = next.map(|next| next.times(four));
            self.left >>= 1;
            self.depth = self.depth.saturating_sub(1);
        }
        self
    }

    /// 一歩進む。
    ///
    /// # 契約
    /// - 後: 位置が一歩先にある差分 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn stepped(self) -> Strider<T> {
        let held = self.bend;
        Strider {
            at: each(self.at, self.step, Number::plus),
            step: each(self.step, held, Number::plus),
            bend: each(each(held, held, Number::plus), self.turn, Number::minus),
            turn: held,
            left: self.left.saturating_sub(1),
            depth: self.depth,
        }
    }

    /// 今の位置の、曲線の向き。
    ///
    /// # 契約
    /// - 後: 曲線の微分の倍数 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn tangent(&self) -> Pair<T> {
        let [two, six] = [2.0, 6.0].map(|value| T::wide(Real::of(value)));
        each(each(self.step, self.bend, |step, bend| step.times(six).minus(bend)), self.turn, |held, turn| held.minus(turn.times(two)))
    }
}

/// 三次のベジェ `curve` を、離れ方の限り `most` で分けた、両端の間の (点、曲線の向き) の並び。
///
/// # 契約
/// - 後: 隣の点を結ぶ線と曲線の離れ方が限りに入る点。歩幅は 1/1024 まで @test(sake::guests d2dstroke::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn<T>([[T; 2]; 4], T) -> Vec<([T; 2], [T; 2])>)]
pub(super) fn divided<T: Number>(curve: [[T; 2]; 4], most: T) -> Vec<([T; 2], [T; 2])> {
    let most = most.times(T::wide(Real::of(6.0)));
    let quarter = most.times(T::wide(Real::of(0.25)));
    let mut strider = Strider::new(curve);
    while (size(strider.bend).past(most) || size(strider.turn).past(most)) && strider.depth < DEEPEST {
        strider = strider.halved();
    }
    let mut points = Vec::new();
    while strider.left > 1 {
        strider = strider.stepped();
        points.push((strider.at, strider.tangent()));
        strider = if size(strider.bend).past(most) && strider.depth < DEEPEST { strider.halved() } else { strider.widened(quarter) };
    }
    points
}
