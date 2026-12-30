//! 曲がりを走査線でたどる計算。

use super::*;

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
pub(super) fn center(k: i64) -> Units {
    Wrapping(k) * Wrapping(64) + Wrapping(32)
}

/// 単調な片の歩み: 次の (列, 行) の真ん中での陰関数の値と、その差分。
pub(super) struct Walk {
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
    pub(super) fn new(from: At, control: At, to: At) -> Option<Walk> {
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
    pub(super) fn trace(mut self, rows: &mut Lines, columns: &mut Lines) {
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
