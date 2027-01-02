//! 書体の字の輪郭を道の点にする (`GdipAddPathString`)。
//!
//! 曲線は書体の em の単位で二次から三次にする。字の基準の点と字の中の点は、それぞれ大きさを掛けてから足す。図形の終わりの点には閉じる印、字の終わりの点には
//! 区切りの印が付く。測った出力は guest/gdipaps.golden。

use sake_vector::real::Real;

use crate::Point;
use crate::path::Node;
use crate::text::measure::{TRACKING, whole};

#[cfg(test)]
mod tests;

/// 図形の始まりの点の種類。
const START: u8 = 0;
/// 直線の点の種類。
const LINE: u8 = 1;
/// ベジエの点の種類。
const BEZIER: u8 = 3;
/// 図形を閉じる印。
const CLOSE: u8 = 0x80;
/// 区切りの印。
const MARKER: u8 = 0x20;
/// 二次の曲線を三次にするときの、端の重み (単精度の 1/3、最も近い数)。
const END_WEIGHT: Real = Real::from_bits(0x3eaa_aaab);
/// 二次の曲線の制御点の重み (2/3 より小さい側の単精度の数。[`END_WEIGHT`] の二倍でない)。
const CONTROL_WEIGHT: Real = Real::from_bits(0x3f2a_aaaa);

/// 字の左右に空ける所: em の 1/6 を、em を 2048 とする整数に切り捨てた数。
const PADDING: Real = Real::of(341.0);
/// [`PADDING`] の em。
const PADDING_EM: Real = Real::of(2048.0);

/// 字の左右の余白の、em が `em` 単位の書体の単位の数。
#[must_use]
pub fn padding(em: u16) -> Real {
    PADDING * Real::from_int(i32::from(em)) / PADDING_EM
}

/// 道にできる字か。測ったのは、形が文字の並びで替わらない、左から右へ並ぶ字。
#[must_use]
pub const fn plain(unit: u16) -> bool {
    matches!(unit, 0x20..=0x7e | 0xa0..=0x2ff | 0x3000..=0x3098 | 0x309b..=0x30ff | 0x4e00..=0x9fff | 0xff01..=0xff9d)
}

/// 字の送り幅の広げ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    /// 書体の em の単位の数。
    pub em: u16,
    /// 活字の並べ方か (字の間を広げない)。
    pub typographic: bool,
}

impl Spread {
    /// 送り幅 `width` の字の次の字までの、書体の単位の数。活字の並べ方の他は、em を 2048 とする単位で 1.03 倍して丸める。
    #[must_use]
    pub fn advance(self, width: u16) -> Real {
        let width = Real::from_int(i32::from(width));
        if self.typographic {
            return width;
        }
        let em = Real::from_int(i32::from(self.em));
        Real::from_int(whole(width * PADDING_EM / em * TRACKING)) * em / PADDING_EM
    }
}

/// 大きさを掛ける前の長さ (em を 2048 とする単位)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// 呼び元の長方形の辺の長さ。長さの無い辺は 0。
    pub given: Real,
    /// 文章の使う長さ。
    pub used: Real,
}

impl Room {
    /// 大きさ `size` の字の長方形の辺 `given` と、使う長さ `used`。辺の長さは単位の整数に丸める。
    #[must_use]
    pub fn of(given: Real, size: Real, used: Real) -> Room {
        Room { given: Real::from_int(whole(given / size * UNITS)), used }
    }

    /// 揃え `align` (手前・中央・向こう) の、文章を置く前にずらす長さ。余りは 0 の側へ切り捨てた整数。
    #[must_use]
    pub fn shift(self, align: u32) -> Real {
        let spare = self.given - self.used;
        let part = match align {
            0 => return Real::ZERO,
            1 => spare * Real::of(0.5),
            _ => spare,
        };
        let cut = part.abs().floored();
        Real::from_int(if part.below(Real::ZERO) { cut.saturating_neg() } else { cut })
    }
}

/// 下に残す em の 1/8 (em を 2048 とする単位)。
pub const BOTTOM: Real = Real::of(256.0);
/// 長さを測る単位の em。
pub const UNITS: Real = PADDING_EM;

/// GPOS の表 `gpos` に字の組の詰め (`kern` の機能) があるか。読めない表はあるとする。
#[must_use]
pub fn kerns(gpos: &[u8]) -> bool {
    let word = |at: usize| gpos.get(at..).and_then(|rest| rest.first_chunk::<2>()).map(|pair| usize::from(u16::from_be_bytes(*pair)));
    let Some(list) = word(6) else { return true };
    let Some(count) = word(list) else { return true };
    let records = gpos.get(list.saturating_add(2)..).and_then(|rest| rest.get(..count.saturating_mul(6)));
    records.is_none_or(|records| records.as_chunks::<6>().0.iter().any(|record| record.starts_with(b"kern")))
}

/// 輪郭の点 (em の単位)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    /// 位置。
    pub at: Point,
    /// 曲線の上の点か (偽なら制御点)。
    pub on: bool,
}

/// 字を置く所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stand {
    /// 呼び元の長方形の左上。
    pub origin: Point,
    /// 左上から字の基準の点までの、em の単位の数 (縦は下向き)。
    pub pen: Point,
    /// em の単位の長さを掛ける数 (大きさ / em)。
    pub scale: Real,
    /// 基準の点までの長さを割る数 (em / 大きさ)。Windows は字の中の点には掛け、基準の点は割る。
    pub per: Real,
}

impl Stand {
    /// 字の中の点 `at` (em の単位、縦は上向き) の道の点。
    fn node(self, at: Point, kind: u8) -> Node {
        let base = Point { x: self.origin.x + self.pen.x / self.per, y: self.origin.y + self.pen.y / self.per };
        Node { at: Point { x: base.x + at.x * self.scale, y: base.y - at.y * self.scale }, kind }
    }

    /// `from` から制御点 `control` の二次の曲線で `to` へ行く三次のベジエの点を足す。
    fn curve(self, nodes: &mut Vec<Node>, [from, control, to]: [Point; 3]) {
        let toward = |end: Point| Point { x: end.x * END_WEIGHT + control.x * CONTROL_WEIGHT, y: end.y * END_WEIGHT + control.y * CONTROL_WEIGHT };
        for at in [toward(from), toward(to), to] {
            nodes.push(self.node(at, BEZIER));
        }
    }
}

/// 二つの点の中ほど。
fn middle(first: Point, second: Point) -> Point {
    let half = Real::of(0.5);
    Point { x: (first.x + second.x) * half, y: (first.y + second.y) * half }
}

/// 一つの輪郭 `contour` の図形を足す。曲線の上にない点で始まる輪郭は、曲線の上にある終わりの点から始める。両端とも上にない輪郭は測っていないので `None`。
fn figure(nodes: &mut Vec<Node>, contour: &[Corner], stand: Stand) -> Option<()> {
    let (first, rest) = match (contour.split_first()?, contour.split_last()?) {
        ((first, rest), _) if first.on => (first, rest),
        (_, (last, before)) if last.on => (last, before),
        _ => return None,
    };
    let start = first.at;
    nodes.push(stand.node(start, START));
    let (mut from, mut control) = (start, None);
    for corner in rest {
        let at = corner.at;
        match (corner.on, control) {
            (true, None) => {
                nodes.push(stand.node(at, LINE));
                from = at;
            }
            (true, Some(held)) => {
                stand.curve(nodes, [from, held, at]);
                (from, control) = (at, None);
            }
            (false, None) => control = Some(at),
            (false, Some(held)) => {
                let between = middle(held, at);
                stand.curve(nodes, [from, held, between]);
                (from, control) = (between, Some(at));
            }
        }
    }
    if let Some(held) = control {
        stand.curve(nodes, [from, held, start]);
    }
    if let Some(last) = nodes.last_mut() {
        last.kind |= CLOSE;
    }
    Some(())
}

/// 字の輪郭 `contours` を `stand` に置いた道の点。輪郭の無い字 (空白) は点が無い。
///
/// # 契約
/// - 拒む: 両端とも曲線の上にない輪郭があれば `None`
/// - 後: 図形ごとに始まりの点と直線と三次のベジエの点。終わりの点に閉じる印、字の終わりに区切りの印
#[must_use]
pub fn glyph(contours: &[Vec<Corner>], stand: Stand) -> Option<Vec<Node>> {
    let mut nodes = Vec::new();
    for contour in contours {
        figure(&mut nodes, contour, stand)?;
    }
    if let Some(last) = nodes.last_mut() {
        last.kind |= MARKER;
    }
    Some(nodes)
}
