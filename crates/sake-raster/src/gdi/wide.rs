//! 太いペンの輪郭: 輪郭を太いペンでなぞった跡の、塗れば跡になる閉じた輪 (WidenPath と、太いペンの線)。
//!
//! 画素は書かない。輪は 28.4 固定小数点で、WINDING で塗る。規則は WidenPath と GetPath で測った
//! (guest/widenpath.golden と kikizake の GDI.PEN.WIDE)。
mod nib;

pub use self::nib::{Cap, Join, Nib};

/// 装置の上のペンの直径 (1/16 画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diameter {
    /// 横。
    pub across: u32,
    /// 縦。
    pub down: u32,
}

use sake_num::{Absent, Clamped, OrAbsent as _};

use super::figure::{Figure, Spot};
use crate::division::floor_div;

mod broken;
mod pen;
mod track;

pub use broken::{Broken, Uncut};

use pen::{Hand, Ring, add, cross, extension, half_pixel, mul, opposite, plus, round_ratio, sub};
use track::{Track, bend};

/// 28.4 固定小数点の点。32 ビットの座標の積の積まで収まる。
type Pt = (i128, i128);

/// 輪 `spots` を座標の幅に収める。
fn narrowed(spots: &[Pt]) -> Vec<Spot> {
    spots.iter().map(|&(x, y)| (i64::clamped(x), i64::clamped(y))).collect()
}

/// 組み立てている輪。
struct Trail<'a> {
    /// なぞるペン。
    nib: &'a Nib,
    /// 輪の点。
    spots: Vec<Pt>,
}

impl Trail<'_> {
    /// 点 `at` からずれた点を足す。
    fn push(&mut self, at: Pt, beside: Pt) {
        self.spots.push(plus(at, beside));
    }

    /// ペンの頂点を点 `at` の周りに足す。`at` が画素の点なら 1/16 画素だけ中心へ寄せる。
    fn stamp(&mut self, at: Pt, index: usize) {
        let spot = self.nib.ring.spot(index);
        let whole = at.0.rem_euclid(16) == 0 && at.1.rem_euclid(16) == 0;
        self.push(at, if whole { (sub(spot.0, spot.0.signum()), sub(spot.1, spot.1.signum())) } else { spot });
    }

    /// `from` の頂点から `to` の前の頂点まで足す。
    fn fan(&mut self, at: Pt, from: usize, to: usize) {
        let mut index = from;
        while index != to {
            self.stamp(at, index);
            index = self.nib.ring.ahead(index, 1);
        }
    }

    /// 左の側の扇は、半分の輪の最後の頂点 `to` で終わるなら、その頂点も足す。
    fn tail(&mut self, at: Pt, to: usize, hand: Hand) {
        if hand == Hand::Left && self.nib.ring.closes_half(to) {
            self.stamp(at, to);
        }
    }

    /// 端のキャップ。`way` は輪が回り込む端から外へ出る向き。
    fn cap(&mut self, at: Pt, way: Pt, start: bool) {
        let nib = self.nib;
        let (ring, drawn) = (&nib.ring, nib.rounded());
        // 始まりは左から右へ、終わりは右から左へ回る。
        let (from, to) = if start { (Hand::Left, Hand::Right) } else { (Hand::Right, Hand::Left) };
        let (first, second) = (nib.beside(way, from, drawn), nib.beside(way, to, drawn));
        match nib.cap {
            Cap::Round => {
                self.push(at, first);
                if drawn {
                    self.fan(at, ring.ahead(ring.drawn(way, from), 1), ring.drawn(way, to));
                } else {
                    self.fan(at, ring.beyond(way, from), ring.beyond(way, to));
                }
                self.push(at, second);
            }
            Cap::Square => {
                let out = extension(mul(i128::from(nib.width), 8), way);
                let out = if start { opposite(out) } else { out };
                self.push(at, plus(first, out));
                self.push(at, plus(second, out));
            }
            Cap::Flat => {
                self.push(at, first);
                self.push(at, second);
            }
        }
    }

    /// 通り道の点 `index` の、片側の折れ目。右の側は進み、左の側は戻る。
    fn corner(&mut self, track: &Track, index: usize, hand: Hand) {
        let (Some(stop), Some((before, after))) = (track.stops.get(index), track.turn(index)) else { return };
        let nib = self.nib;
        let ring = &nib.ring;
        let at = stop.at;
        let (first, second) = if hand == Hand::Right { (before.heading, after.heading) } else { (after.heading, before.heading) };
        let drawn = stop.smooth || (nib.join == Join::Round && nib.cap != Cap::Flat);
        let (a, b) = (nib.beside(first, hand, drawn), nib.beside(second, hand, drawn));
        let (from, to) = (ring.drawn(first, hand), ring.drawn(second, hand));
        self.push(at, a);
        if a == b && (from == to || !drawn) {
            return;
        }
        let bend = bend(before.heading, after.heading);
        let outer = if hand == Hand::Right { bend < 0 } else { bend > 0 };
        if outer {
            if drawn {
                self.fan(at, ring.ahead(from, 1), to);
                self.tail(at, to, hand);
            } else {
                let (came, goes) = if hand == Hand::Right { (a, b) } else { (b, a) };
                match nib.join {
                    Join::Round => {
                        if from != to {
                            self.fan(at, ring.beyond(first, hand), ring.beyond(second, hand));
                            self.tail(at, to, hand);
                        }
                    }
                    Join::Bevel => {}
                    Join::Miter(limit) => {
                        if let Some(tip) = nib.miter((came, before.chord), (goes, after.chord), hand, limit) {
                            self.push(at, tip);
                        }
                    }
                }
            }
        } else {
            self.push(at, (0, 0));
            let around = if stop.smooth { nib.join != Join::Round || nib.cap == Cap::Flat } else { nib.join == Join::Round && nib.cap == Cap::Flat };
            if around {
                self.push(at, b);
                // 内側の扇は戻る向きに回る。隣り合う頂点の間では、右の側が半分の輪を終えるときだけ回る。
                let next = ring.ahead(to, 1) == from;
                if from != to && ring.ahead(from, 1) != to && (!next || (hand == Hand::Right && ring.closes_half(from))) {
                    if stop.smooth {
                        self.fan(at, ring.ahead(to, 1), from);
                    } else {
                        self.fan(at, ring.beyond(second, hand), ring.beyond(first, hand));
                    }
                    self.tail(at, from, hand);
                }
                self.push(at, a);
                self.push(at, (0, 0));
            }
        }
        self.push(at, b);
    }

    /// 長さの無い輪郭。丸いペンだけが、右へ進む線の始まりと終わりのキャップを残す。
    fn dot(&mut self, at: Pt) {
        if self.nib.cap == Cap::Round {
            self.cap(at, (1, 0), true);
            self.cap(at, (1, 0), false);
        }
    }

    /// 開いた通り道: 始まりのキャップ、右の側、終わりのキャップ、左の側。
    ///
    /// 閉じた輪郭の終わりと始まりをつないだ通り道は、つないだ点 `seam` の左の側から始める。
    fn along(&mut self, track: &Track, seam: Option<usize>) {
        let (Some(start), Some(end), Some(&entry), Some(&leave)) = (track.stops.first(), track.stops.last(), track.ways.first(), track.ways.last()) else { return };
        let inner = 1..track.len().saturating_sub(1);
        self.cap(start.at, entry.heading, true);
        for index in inner.clone() {
            self.corner(track, index, Hand::Right);
        }
        self.cap(end.at, leave.heading, false);
        // つないだ点から後の左の側を、輪の先頭へ移す。
        let mut turned = None;
        for index in inner.rev() {
            if seam == Some(index) {
                turned = Some(self.spots.len());
            }
            self.corner(track, index, Hand::Left);
        }
        if let Some(tail) = turned.and_then(|at| (at <= self.spots.len()).then(|| self.spots.split_off(at))) {
            self.spots.splice(0..0, tail);
        }
    }
}

#[cfg(test)]
mod tests;
