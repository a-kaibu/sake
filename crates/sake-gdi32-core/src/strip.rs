//! 画像の並び (comctl32 の ImageList) の帯の画素の計算。

use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_raster::gdi::region::Area;
use sake_save::Save;

use crate::dc::Hgdi;
use crate::surface::Depth;

/// 帯の画素の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Grain {
    /// 画面と同じ 32 ビットの装置のビットマップ。
    Screen,
    /// 白黒の装置のビットマップ。
    Mono,
    /// DIB セクション (上の行が後)。
    Section(Depth),
}

/// 写す先か写す元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// ビットマップ。
    Bitmap(Hgdi),
    /// DC (その論理座標と clip に従う)。
    Dc(u32),
}

/// 写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stamp {
    /// そのまま写す。
    Copy,
    /// 転送先との論理積 (マスクの白を残し、黒を消す)。
    And,
    /// 転送先との論理和。
    Or,
    /// 転送元の白い所の色を消す (上の 8 ビットは残る)。
    Without,
    /// 転送先との排他的論理和。
    Xor,
}

/// 写す先の左上と大きさ、転送元の左上。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// 写す先の左上。
    pub to: (i32, i32),
    /// 大きさ。
    pub size: (i32, i32),
    /// 転送元の左上。
    pub from: (i32, i32),
}

impl Place {
    /// 写す先の矩形 (幅と高さが負なら 0)。
    #[must_use]
    pub fn onto(self) -> Area {
        asked(Point { x: self.to.0, y: self.to.1 }, Size { width: self.size.0, height: self.size.1 })
    }

    /// 写す先の点から、対応する転送元の点へのずれ。
    #[must_use]
    pub fn shift(self) -> Point<i64> {
        Point { x: i64::from(self.from.0).saturating_sub(i64::from(self.to.0)), y: i64::from(self.from.1).saturating_sub(i64::from(self.to.1)) }
    }
}

/// 頼まれた左上と大きさ (負なら 0) の矩形。
#[must_use]
pub fn asked(at: Point<i32>, size: Size<i32>) -> Area {
    Area::at(Point { x: i64::from(at.x), y: i64::from(at.y) }, Size { width: i64::from(size.width.max(0)), height: i64::from(size.height.max(0)) })
}

/// 頼まれた矩形と、その中のビットマップにある部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// 頼まれた矩形。
    pub asked: Area,
    /// ビットマップにある部分。
    pub within: Area,
}

/// 頼まれた矩形の画素を左上から行の順に並べる。ビットマップにある部分の画素は `read` から順に取り、外は `None`。`read` が
/// 足りなければ `None` を返す。
pub fn spread(window: Window, read: impl IntoIterator<Item = u32>) -> Option<Vec<Option<u32>>> {
    let Window { asked, within } = window;
    let mut read = read.into_iter();
    let mut pixels = Vec::new();
    for y in asked.top..asked.bottom {
        for x in asked.left..asked.right {
            let inside = x >= within.left && x < within.right && y >= within.top && y < within.bottom;
            pixels.push(if inside { Some(read.next()?) } else { None });
        }
    }
    Some(pixels)
}

/// 混ぜる割合。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Share {
    /// 画像と相手を半分ずつ。
    Half,
    /// 画像を 3、相手を 1。
    Quarter,
}

/// 画素の値に三つ並ぶ成分の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// 5 ビット (16 ビットの 5・5・5)。
    Five,
    /// 8 ビット (24・32 ビット)。
    Eight,
}

impl Channel {
    const fn bits(self) -> u32 {
        match self {
            Channel::Five => 5,
            Channel::Eight => 8,
        }
    }
}

/// 混ぜる二つの画素の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 画像の画素。
    pub image: u32,
    /// 相手の画素。
    pub partner: u32,
}

/// 成分が三つ並ぶ画素の値の組を混ぜた値。各成分は、`Half` は和の半分 (8 ビットより短い成分は、それぞれの半分の切り捨ての和)、
/// `Quarter` は画像の 3 倍と相手の和の 4 分の 1 (切り捨て)。三つの成分の外のビットは 0。
#[must_use]
pub const fn mixed(pair: Pair, channel: Channel, share: Share) -> u32 {
    let Pair { image: one, partner: other } = pair;
    let bits = channel.bits();
    let low = 1u32.wrapping_shl(bits).wrapping_sub(1);
    let mut whole = 0;
    let mut place = 0;
    while place < 3 {
        let shift = bits.wrapping_mul(place);
        let (image, partner) = (one.wrapping_shr(shift) & low, other.wrapping_shr(shift) & low);
        let part = match (share, channel) {
            (Share::Half, Channel::Five) => (image >> 1).wrapping_add(partner >> 1),
            (Share::Half, Channel::Eight) => image.midpoint(partner),
            (Share::Quarter, Channel::Five | Channel::Eight) => image.wrapping_mul(3).wrapping_add(partner).wrapping_shr(2),
        };
        whole |= (part & low).wrapping_shl(shift);
        place = place.wrapping_add(1);
    }
    whole
}

/// 帯の一部を混ぜて写す注文。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Veil {
    /// 帯の大きさ。
    pub size: Size<i32>,
    /// 写す先と写す元。
    pub place: Place,
    /// 混ぜる相手の画素の値 (`None` なら写す先に今ある画素)。
    pub other: Option<u32>,
    /// 成分の幅。
    pub channel: Channel,
    /// 割合。
    pub share: Share,
}

impl Veil {
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.size.width || y >= self.size.height {
            return None;
        }
        usize::try_from(i64::from(y).saturating_mul(i64::from(self.size.width)).saturating_add(i64::from(x))).ok()
    }

    /// 帯の画素 `pixels` (上の行から、`None` は無い画素) の上で、上の行から順に、左の画素から順に、写す先の画素を写す元の画素と
    /// 相手の色の [`mixed`] にする (写す先と元が重なれば、書いた後の画素を読む)。写す先か写す元が帯の外の画素は変えない。
    pub fn apply(&self, pixels: &mut [Option<u32>]) {
        let Place { to: (x, y), size: (width, height), from: (sx, sy) } = self.place;
        // 帯の外の行と列は何も変えないので、走査は帯の大きさまでで足りる。
        let span = |start: i32, from: i32, length: i32, limit: i32| {
            let first = 0.max(start.saturating_neg()).max(from.saturating_neg());
            first..length.min(limit.saturating_sub(start)).min(limit.saturating_sub(from))
        };
        for row in span(y, sy, height, self.size.height) {
            for column in span(x, sx, width, self.size.width) {
                let from = self.index(sx.saturating_add(column), sy.saturating_add(row)).and_then(|at| pixels.get(at).copied()).flatten();
                let to = self.index(x.saturating_add(column), y.saturating_add(row));
                let (Some(image), Some(slot)) = (from, to.and_then(|at| pixels.get_mut(at))) else { continue };
                *slot = slot.map(|old| mixed(Pair { image, partner: self.other.absent(Absent::Omitted, old) }, self.channel, self.share));
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
