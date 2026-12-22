//! 塗る曲線 (三次のベジェ) を、28.4 の固定小数点で線に分ける。
//!
//! 前進差分で歩き、差分の大きさで歩幅を半分か倍にする。小さい曲線は 32 ビットの差分、入らない曲線は粗く分けてから細かく分ける 64 ビットの
//! 差分 (guest/d2dshape.golden の ellipse.*、guest/d2dgeom.golden の curve.* の全ての画素で確かめた)。

use super::fine::Fine;

/// 28.4 の点 (横、縦)。
pub(super) type Mark = [i32; 2];

/// 一方の向きの前進差分 (位置、進み、進みの変わり方の終わりの側と始めの側)。
#[derive(Clone, Copy, Debug)]
struct Walk([Fine; 4]);

impl Walk {
    /// 歩幅を半分にした差分。
    ///
    /// # 契約
    /// - 後: 同じ曲線を倍の数の点で歩く差分 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn halved(self) -> Walk {
        let Walk([at, step, bend, turn]) = self;
        let bend = (bend + turn).lowered(3);
        Walk([at, (step - bend).lowered(1), bend, turn.lowered(2)])
    }

    /// 歩幅を倍にした差分。
    ///
    /// # 契約
    /// - 後: 同じ曲線を半分の数の点で歩く差分 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn doubled(self) -> Walk {
        let Walk([at, step, bend, turn]) = self;
        let turn = turn.lifted(2);
        Walk([at, step + step + bend, bend.lifted(3) - turn, turn])
    }

    /// 一歩進んだ差分。
    ///
    /// # 契約
    /// - 後: 位置が一歩先にある差分 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn stepped(self) -> Walk {
        let Walk([at, step, bend, turn]) = self;
        Walk([at + step, step + bend, bend + (bend - turn), bend])
    }

    /// 線と曲線の離れ方の大きさ。
    ///
    /// # 契約
    /// - 後: 二つの変わり方の大きい方 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn error(self) -> Fine {
        let Walk([_, _, bend, turn]) = self;
        bend.size().max(turn.size())
    }

    /// 歩幅を倍にしたときの、離れ方の大きさ。
    ///
    /// # 契約
    /// - 後: 倍にした差分の大きさ @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn doubled_error(self) -> Fine {
        let Walk([_, _, bend, turn]) = self;
        turn.lifted(2).size().max((bend.lifted(3) - turn.lifted(2)).size())
    }
}

/// 曲線を歩く決まり。
#[derive(Clone, Copy, Debug)]
struct Rule {
    /// 位置の小数の桁の数。
    fraction: u32,
    /// 許す離れ方。
    most: Fine,
}

/// 両方の向きの差分と、残りの歩みの数。
#[derive(Clone, Copy, Debug)]
struct Trace {
    /// 横と縦の差分。
    walks: [Walk; 2],
    /// 残りの歩みの数。
    left: u64,
}

impl Trace {
    /// 残りの歩みがあり、離れ方が限りより大きい間、歩幅を半分にする。
    ///
    /// # 契約
    /// - 後: 離れ方が限りに入った歩み @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn refined(mut self, most: Fine, once: bool) -> Trace {
        while self.walks.iter().any(|walk| walk.error() > most) {
            self.walks = self.walks.map(Walk::halved);
            self.left = self.left.saturating_mul(2);
            if once {
                break;
            }
        }
        self
    }

    /// 離れ方が限りに入る間、歩幅を倍にする。
    ///
    /// # 契約
    /// - 後: 残りの歩みが奇数か、倍にすると離れ方が限り `most` を超える歩み @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn widened(mut self, most: Fine) -> Trace {
        while self.left != 0 && self.left & 1 == 0 && self.walks.iter().all(|walk| walk.doubled_error() <= most) {
            self.walks = self.walks.map(Walk::doubled);
            self.left >>= 1;
        }
        self
    }

    /// 一歩進む。
    ///
    /// # 契約
    /// - 後: 差分が一歩先にあり、残りが一つ減った歩み @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn stepped(self) -> Trace {
        Trace { walks: self.walks.map(Walk::stepped), left: self.left.saturating_sub(1) }
    }

    /// 今の位置。
    ///
    /// # 契約
    /// - 後: 小数の `fraction` 桁を丸めた点 (半分は大きい方) @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (32 ビットの端で止まる)
    #[flux_rs::spec(fn(&Self, u32) -> [Fine; 2])]
    fn place(&self, fraction: u32) -> [Fine; 2] {
        let half = Fine::of(1).lifted(fraction.saturating_sub(1));
        self.walks.map(|Walk([at, ..])| (at + half).lowered(fraction))
    }
}

/// 曲線の一方の向きの四つの点 `[p, q, r, s]` の、二次の差 (終わりの側、始めの側) の 6 倍。
///
/// # 契約
/// - 後: 6 (q - 2 r + s) と 6 (p - 2 q + r) @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Fine; 4]) -> [Fine; 2])]
fn bends([p, q, r, s]: [Fine; 4]) -> [Fine; 2] {
    [(q - r - r + s).times(6), (p - q - q + r).times(6)]
}

/// 四つの点を囲む長方形を 1 画素広げた範囲 (左、上、右、下)。
type Frame = [Fine; 4];

/// 点の並び `curve` を囲む範囲。
///
/// # 契約
/// - 後: 向きごとの最も小さい数から 16 を引いた数と、最も大きい数に 16 を足した数 @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([[Fine; 4]; 2]) -> Frame)]
fn frame([xs, ys]: [[Fine; 4]; 2]) -> Frame {
    let least = |[a, b, c, d]: [Fine; 4]| a.min(b).min(c).min(d) - Fine::of(16);
    let most = |[a, b, c, d]: [Fine; 4]| a.max(b).max(c).max(d) + Fine::of(16);
    [least(xs), least(ys), most(xs), most(ys)]
}

/// 二つの範囲が重なるか。
///
/// # 契約
/// - 後: 縁だけが触れるのは重ならない @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(Frame, Frame) -> bool)]
fn meets([left, top, right, bottom]: Frame, [first, above, last, below]: Frame) -> bool {
    left < last && top < below && right > first && bottom > above
}

/// 小さい曲線 `curve` (向きごとの四つの点) を分けた点の並び。見える範囲は `seen`。
///
/// # 契約
/// - 拒む: 囲む範囲が 2^14 より大きいか、差分が 32 ビットに入らなければ `None`
/// - 後: 始めの点の次から終わりの点まで @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([[Fine; 4]; 2], Frame) -> Option<Vec<[i32; 2]>>)]
fn short(curve: [[Fine; 4]; 2], seen: Frame) -> Option<Vec<Mark>> {
    const INITIAL: u32 = 10;
    const EXTRA: u32 = 3;
    let bound = frame(curve);
    let [left, top, right, bottom] = bound;
    if (right - left).max(bottom - top) >= Fine::of(1).lifted(14) + Fine::of(16) {
        return None;
    }
    let [xs, ys] = curve;
    let local = [(xs, left), (ys, top)].map(|(line, least)| line.map(|at| at - least));
    if local.iter().any(|line| bends(*line).iter().any(|bend| bend.size() >= Fine::of(24).lifted(6))) {
        return None;
    }
    let mut walks = local.map(|line| {
        let ([bend, turn], [from, _, _, to]) = (bends(line), line);
        Walk([from, to - from, bend, turn].map(|value| value.lifted(INITIAL)))
    });
    let (mut left_over, mut shift) = (1_u64, 0_u32);
    if meets(bound, seen) {
        while walks.iter().any(|walk| walk.error() > Fine::of(24).lifted(INITIAL).lifted(shift)) {
            shift = shift.saturating_add(2);
            walks = walks.map(|Walk([at, step, bend, turn])| {
                let bend = (bend + turn).lowered(1);
                Walk([at, (step - bend.lowered(shift)).lowered(1), bend, turn])
            });
            left_over = left_over.saturating_mul(2);
        }
    }
    let settled = |value: Fine| if shift < EXTRA { value.lifted(EXTRA.saturating_sub(shift)) } else { value.lowered(shift.saturating_sub(EXTRA)) };
    let walks = walks.map(|Walk([at, step, bend, turn])| Walk([at.lifted(EXTRA), step.lifted(EXTRA), settled(bend), settled(turn)]));
    let rule = Rule { fraction: INITIAL.saturating_add(EXTRA), most: Fine::of(24).lifted(INITIAL).lifted(EXTRA) };
    let mut trace = Trace { walks, left: left_over }.stepped();
    let mut points = Vec::new();
    loop {
        let [x, y] = trace.place(rule.fraction);
        points.push([(x + left).narrow(), (y + top).narrow()]);
        if trace.left == 0 {
            return Some(points);
        }
        trace = trace.refined(rule.most, true).widened(rule.most).stepped();
    }
}

/// 位置の小数が 28 桁の差分。
///
/// # 契約
/// - 後: 四つの点の曲線を一歩で歩く差分 @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Fine; 4]) -> Walk)]
fn long_walk(line: [Fine; 4]) -> Walk {
    let ([bend, turn], [from, _, _, to]) = (bends(line), line);
    Walk([from, to - from, bend, turn].map(|value| value.lifted(FRACTION)))
}

/// 大きい曲線の位置の小数の桁の数。
const FRACTION: u32 = 28;

impl Walk {
    /// 次の一歩の、四つの点の曲線。
    ///
    /// # 契約
    /// - 後: 差分の一歩を整数に丸めた四つの点 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(Self) -> [Fine; 4])]
    fn controls(self) -> [Fine; 4] {
        let Walk([at, step, bend, turn]) = self;
        let first = step.times(6) - bend;
        let second = (first + first - turn).split(18);
        let first = (first - turn - turn).split(18);
        [at, at + first, at + second, at + step].map(|value| (value + Fine::of(1).lifted(27)).lowered(FRACTION))
    }
}

/// 大きい曲線 `curve` を分けた点の並び。見える範囲は `seen`。
///
/// # 契約
/// - 後: 始めの点の次から終わりの点まで。見えない所は粗いまま @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([[Fine; 4]; 2], Frame) -> Vec<[i32; 2]>)]
fn long(curve: [[Fine; 4]; 2], seen: Frame) -> Vec<Mark> {
    let (coarse, close) = (Fine::of(6 << 11).lifted(32), Fine::of(3).lifted(31));
    let mut whole = Trace { walks: curve.map(long_walk), left: 1 }.refined(coarse, false);
    let mut points = Vec::new();
    while whole.left != 0 {
        let part = whole.walks.map(Walk::controls);
        let mut trace = Trace { walks: part.map(long_walk), left: 1 };
        if meets(frame(part), seen) {
            trace = trace.refined(close, false);
        }
        whole = whole.stepped();
        if whole.left != 0 {
            whole = whole.refined(coarse, true).widened(coarse);
        }
        while trace.left != 0 {
            trace = trace.stepped();
            points.push(trace.place(FRACTION).map(Fine::narrow));
            if trace.left != 0 {
                trace = trace.refined(close, true).widened(close);
            }
        }
    }
    points
}

/// 曲線 `curve` (始めの点、二つの引く点、終わりの点) を線に分けた点の並び。`seen` は塗る先の範囲 (左、上、右、下)。
///
/// # 契約
/// - 後: 始めの点の次から終わりの点まで、線との離れ方が決まった大きさに入る点。塗る先に掛からない曲線は粗いまま @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 点はどの値でも (128 ビットで計算する)
#[flux_rs::spec(fn([[i32; 2]; 4], [i32; 4]) -> Vec<[i32; 2]>)]
pub(super) fn flattened(curve: [Mark; 4], seen: [i32; 4]) -> Vec<Mark> {
    let lines = [curve.map(|[x, _]| Fine::of(x)), curve.map(|[_, y]| Fine::of(y))];
    let seen = seen.map(Fine::of);
    short(lines, seen).unwrap_or_else(|| long(lines, seen))
}
