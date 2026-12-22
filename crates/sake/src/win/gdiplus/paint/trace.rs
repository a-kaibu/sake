//! 一画素の太さの、縁を滑らかにしない不透明な線。長い向きへ一画素ずつ進み、誤差の和で短い向きへ動く。
//!
//! 位置は 1/16 画素。端が画素の中心の菱形の中にあるかで、始めと終わりの画素が決まる。絵の外は先に切り落とし、切った所の
//! 端数は誤差の始めの値に入れる。誤差は x86 の 32 ビットで回る。

#[cfg(kani)]
mod proofs;

use std::ops::Range;

use crate::guest::host_len;
use crate::win::gdiplus::paint::shape::Spot;
use crate::win::gdiplus::real::Real;

/// 画素の幅。
const PIXEL: i32 = 16;
/// 画素の幅の半分。
const HALF: i32 = 8;

/// 線の端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct End {
    /// 長い向きの位置。
    along: i32,
    /// 短い向きの位置。
    aside: i32,
    /// 短い向きの位置の、切り落としで出た端数。
    rest: Real,
}

impl End {
    /// 位置 `spot` の端。縦に長い線 (`steep`) なら縦が長い向き。
    ///
    /// # 契約
    /// - 後: 端数は 0
    ///
    /// 篩型で絞らない: 位置はゲストの値でどの値でも
    #[flux_rs::spec(fn(Spot, bool) -> End)]
    const fn of((x, y): Spot, steep: bool) -> End {
        let (along, aside) = if steep { (y, x) } else { (x, y) };
        End { along, aside, rest: Real::ZERO }
    }

    /// 傾き `slope` の線の、長い向きの位置 `edge` で切った端。
    ///
    /// # 契約
    /// - 後: 短い向きの位置は、単精度で求めた値の整数の部分と端数に分ける @test(sake::guests gdipdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(Self, i32, Real) -> End)]
    fn cut_along(self, edge: i32, slope: Real) -> End {
        let place = Real::from_int(edge.wrapping_sub(self.along)) * slope + Real::from_int(self.aside);
        let aside = place.floored();
        End { along: edge, aside, rest: place - Real::from_int(aside) }
    }

    /// 傾きの逆数が `inverse` の線の、短い向きの位置 `edge` で切った端。
    ///
    /// # 契約
    /// - 後: 長い向きへ、単精度で求めた長さの整数の部分だけ動く。端数はそのまま残る @test(sake::guests gdipdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(Self, i32, Real) -> End)]
    fn cut_aside(self, edge: i32, inverse: Real) -> End {
        let moved = (Real::from_int(edge) - (Real::from_int(self.aside) + self.rest)) * inverse;
        End { along: self.along.wrapping_add(moved.floored()), aside: edge, rest: self.rest }
    }

    /// 傾き `slope` の線の、長い向きの画素の中心 `at` での、短い向きの位置。
    ///
    /// # 契約
    /// - 後: 単精度で求めた値の整数の部分 @test(sake::guests gdipdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, i32, Real) -> i32)]
    fn aside_at(&self, at: i32, slope: Real) -> i32 {
        (Real::from_int(at.wrapping_sub(self.along)) * slope + Real::from_int(self.aside) + self.rest).floored()
    }
}

/// 位置 `at` に近い画素の中心。ちょうど間なら前の中心。
///
/// # 契約
/// - 後: `at` から半画素より手前には無く、半画素以上は先に無い 16 の倍数 @kani(gdiplus_trace_centers)
///
/// 篩型で絞らない: 位置はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn(i32) -> i32)]
const fn center(at: i32) -> i32 {
    at.wrapping_add(HALF - 1) & !(PIXEL - 1)
}

/// 画素の中心からの差 (長い向き、短い向き) の端が、画素の菱形の中にあるか。
///
/// # 契約
/// - 後: 差の絶対値の和が半画素より小さければ真。境では、長い向きと短い向きの先の角だけが中 @kani(gdiplus_trace_diamond)
///
/// 篩型で絞らない: 差はどの値でも
#[flux_rs::spec(fn(i32, i32) -> bool)]
const fn in_diamond(along: i32, aside: i32) -> bool {
    let away = along.unsigned_abs().saturating_add(aside.unsigned_abs());
    away < HALF.unsigned_abs() || (along == 0 && aside == HALF) || (aside == 0 && along == HALF)
}

impl End {
    /// 端の近くの、菱形を通る始めの画素の中心と、終わりの画素の中心。
    ///
    /// # 契約
    /// - 後: 始めは、端が画素の中心を過ぎて菱形の外なら次の画素。終わりは、端が画素の中心に届かず菱形の外なら前の画素 @test(sake::guests gdipdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&Self) -> (i32, i32))]
    const fn pixels(&self) -> (i32, i32) {
        let near = center(self.along);
        let outside = !in_diamond(self.along.wrapping_sub(near), self.aside.wrapping_sub(center(self.aside)));
        let past = self.along & (PIXEL - 1);
        let first = if outside && past <= HALF { near.wrapping_add(PIXEL) } else { near };
        let last = if outside && past > HALF { near.wrapping_sub(PIXEL) } else { near };
        (first, last)
    }
}

/// 線の歩み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Walk {
    /// 短い向きの画素。
    aside: i32,
    /// 短い向きの、越えない画素。
    end: i32,
    /// 誤差の和。正なら短い向きへ動く。
    error: i32,
    /// 一画素ごとの誤差。
    gain: i32,
    /// 短い向きの一画素の誤差。
    whole: i32,
    /// 短い向きの動き。1 か -1。
    turn: i32,
}

impl Walk {
    /// 長い向きへ一画素進む。
    ///
    /// # 契約
    /// - 後: 短い向きの終わりの画素を越えたら真で、その画素に留まる @kani(gdiplus_trace_steps)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 誤差は 32 ビットで回る
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    const fn step(&mut self) -> bool {
        self.error = self.error.wrapping_add(self.gain);
        if self.error <= 0 {
            return false;
        }
        self.error = self.error.wrapping_sub(self.whole);
        if self.end.wrapping_sub(self.aside).wrapping_mul(self.turn) <= 0 {
            self.aside = self.end;
            return true;
        }
        self.aside = self.aside.wrapping_add(self.turn);
        false
    }
}

/// 絵の中に残る線。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Kept {
    /// 長い向きの始めの端。
    from: End,
    /// 長い向きの終わりの端。
    to: End,
}

impl Kept {
    /// 線 `from`-`to` (長い向きへ進む) を、長い向きに `length` 画素、短い向きに `limit` 画素の絵で切る。傾きは `slope`。
    ///
    /// # 契約
    /// - 拒む: 線が絵の外なら `None`
    /// - 後: 両端とも、絵の始めの画素の半画素前から、終わりの画素の中心の半画素後までに入る。短い向きは、線が絵へ向かう側の端だけを切る @test(sake::guests gdipdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(End, End, Real, (u32, u32)) -> Option<Kept>)]
    fn of(mut from: End, mut to: End, slope: Real, (length, limit): (u32, u32)) -> Option<Kept> {
        const LEAST: i32 = HALF.wrapping_neg();
        let edge = |side: u32| side.cast_signed().wrapping_mul(PIXEL).wrapping_sub(HALF);
        let inverse = if slope.equals(Real::ZERO) { Real::ZERO } else { Real::ONE / slope };
        let (most, far) = (edge(length), edge(limit));
        let falling = to.aside < from.aside;
        if to.along < LEAST || most < from.along {
            return None;
        }
        if from.along < LEAST {
            from = from.cut_along(LEAST, slope);
        }
        if most < to.along {
            to = to.cut_along(most, slope);
        }
        let (enter, leave) = if falling { (far, LEAST) } else { (LEAST, far) };
        let before = |a: i32, b: i32| if falling { b < a } else { a < b };
        if before(from.aside, enter) {
            from = from.cut_aside(enter, inverse);
        }
        if before(leave, to.aside) {
            to = to.cut_aside(leave, inverse);
        }
        if !to.rest.equals(Real::ZERO) && to.aside & (PIXEL - 1) == HALF {
            to.aside = to.aside.wrapping_add(1);
        }
        (from.along <= to.along).then_some(Kept { from, to })
    }
}

/// 続く画素 `row` に、画素 `x` を足した範囲。
///
/// # 契約
/// - 後: 空なら `x` だけ、他は `row` と `x` を含む最も狭い範囲 @test(sake::guests gdipdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素の位置はどの値でも (始まりが終わりを超えないことは範囲の型が決める)
#[flux_rs::spec(fn(&Range<u32>, u32) -> Range<u32>)]
const fn with(row: &Range<u32>, x: u32) -> Range<u32> {
    let next = x.wrapping_add(1);
    let after = if next < x { x } else { next };
    if row.start == row.end {
        return x..after;
    }
    let start = if row.start < x { row.start } else { x };
    let end = if row.end > after { row.end } else { after };
    start..end
}

/// 大きさ `size` の絵の、線 `from`-`to` の通る画素。行ごとの、続く画素。
///
/// # 契約
/// - 拒む: 両端が同じ位置か、線が絵に触れなければ `None`
/// - 後: 絵の行の数だけの並び @test(sake::guests gdipdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はゲストの値でどの値でも
#[flux_rs::spec(fn(Spot, Spot, (u32, u32)) -> Option<Vec<Range<u32>>>)]
pub(super) fn trace(from: Spot, to: Spot, size: (u32, u32)) -> Option<Vec<Range<u32>>> {
    if from == to {
        return None;
    }
    let steep = to.0.wrapping_sub(from.0).unsigned_abs() <= to.1.wrapping_sub(from.1).unsigned_abs();
    let (one, other) = (End::of(from, steep), End::of(to, steep));
    let (start, stop) = if other.along < one.along { (other, one) } else { (one, other) };
    let (length, limit) = if steep { (size.1, size.0) } else { size };
    let (run, rise) = (stop.along.wrapping_sub(start.along), stop.aside.wrapping_sub(start.aside));
    let slope = Real::from_int(rise) / Real::from_int(run);
    let Kept { from, to } = Kept::of(start, stop, slope, (length, limit))?;
    let ((first, _), (_, last)) = (from.pixels(), to.pixels());
    let (entry, exit) = (from.aside_at(first, slope), to.aside_at(last, slope));
    let turn = if rise < 0 { -1 } else { 1 };
    let whole = run.wrapping_mul(2);
    let early = if from.rest.equals(Real::ZERO) { 0 } else { (Real::from_int(whole.wrapping_mul(turn)) * from.rest).floored() };
    let ahead = center(entry).wrapping_sub(entry).wrapping_mul(turn).wrapping_add(HALF);
    let edge = limit.cast_signed().wrapping_sub(1);
    let end = exit.wrapping_add(HALF - 1) >> 4;
    let mut walk = Walk {
        aside: center(entry) >> 4,
        end: if turn < 0 { end.max(0) } else { end.min(edge) },
        error: early.wrapping_sub(ahead.wrapping_mul(whole)) >> 4,
        gain: rise.wrapping_abs().wrapping_mul(2),
        whole,
        turn,
    };
    let mut rows = vec![0..0; host_len(size.1)];
    let mut drawing = false;
    for along in first >> 4..=(last >> 4).min(length.cast_signed().wrapping_sub(1)) {
        let place = u32::try_from(along).ok().zip(u32::try_from(walk.aside).ok().filter(|aside| *aside < limit));
        if let Some((along, aside)) = place {
            drawing = true;
            let (x, y) = if steep { (aside, along) } else { (along, aside) };
            if let Some(row) = rows.get_mut(host_len(y)) {
                *row = with(row, x);
            }
        }
        if walk.step() && drawing {
            break;
        }
    }
    Some(rows)
}
