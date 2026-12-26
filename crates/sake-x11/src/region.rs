//! 長方形の集まり。X サーバーと同じ帯の形 ([`sake_geom::bands`]) で持つ。同じ点の集まりはいつも同じ並びになるので、`Expose` の長方形の並びが Xorg と一致する。

use sake_geom::{Point, Rect};
use sake_geom::bands::{self, Keep};

/// 点の集まり。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region(Vec<Rect<i32>>);

impl Region {
    /// 長方形一つ。幅か高さが無ければ空。
    #[must_use]
    pub fn new(rect: Rect<i32>) -> Region {
        Region(if rect.left < rect.right && rect.top < rect.bottom { vec![rect] } else { Vec::new() })
    }

    /// 帯の順の長方形。
    #[must_use]
    pub fn rects(&self) -> &[Rect<i32>] {
        &self.0
    }

    /// 点が無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `by` だけずらした集まり (座標は端で止まる)。
    pub(crate) fn moved(&self, by: Point<i32>) -> Region {
        let rects: Vec<Rect<i32>> = self
            .0
            .iter()
            .map(|rect| Rect {
                left: rect.left.saturating_add(by.x),
                top: rect.top.saturating_add(by.y),
                right: rect.right.saturating_add(by.x),
                bottom: rect.bottom.saturating_add(by.y),
            })
            .collect();
        // 端で潰れた長方形は落として、帯の形を作り直す。
        Region(bands::combine(&rects, &[], Keep::Either))
    }

    /// 長方形の点の和。
    pub(crate) fn covering(rects: &[Rect<i32>]) -> Region {
        Region(bands::combine(rects, &[], Keep::Either))
    }

    fn operate(&self, other: &Region, keep: Keep) -> Region {
        Region(bands::combine(&self.0, &other.0, keep))
    }

    /// どちらかにある点。
    #[must_use]
    pub fn union(&self, other: &Region) -> Region {
        self.operate(other, Keep::Either)
    }

    /// 両方にある点。
    #[must_use]
    pub fn intersection(&self, other: &Region) -> Region {
        self.operate(other, Keep::Both)
    }

    /// `other` に無い点。
    #[must_use]
    pub fn subtract(&self, other: &Region) -> Region {
        self.operate(other, Keep::First)
    }
}

#[cfg(test)]
mod tests;
