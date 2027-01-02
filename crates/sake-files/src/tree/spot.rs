//! 繋ぎの番号と、繋ぎを通って着いた所。

use super::{NodeId, Tree};

/// 繋ぎの番号。二度と使い回さない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct MountId(pub(super) u32);

impl MountId {
    /// `mountinfo` に出す番号の元。
    pub(crate) const fn number(self) -> u32 {
        self.0
    }

    /// 始めの名前空間の根の繋ぎ。
    pub(crate) const BUILT: MountId = MountId(0);
}

/// 木の中の所。同じものでも、どの繋ぎを通って着いたかで `..` と名前が変わる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    pub(crate) mount: MountId,
    pub(crate) node: NodeId,
}

impl Spot {
    /// 木の根。
    pub(crate) const ROOT: Spot = Spot::built(Tree::ROOT);

    /// 起動のときからある木の中のもの。
    pub(crate) const fn built(node: NodeId) -> Spot {
        Spot { mount: MountId::BUILT, node }
    }

    /// 同じ繋ぎの中の `node`。
    pub(crate) const fn at(self, node: NodeId) -> Spot {
        Spot { mount: self.mount, node }
    }
}

/// 繋ぎのある所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Point {
    /// 名前空間の根の繋ぎ。何の上にも無い。
    Top,
    /// 所の上に繋いである。
    On(Spot),
}

impl Point {
    /// 繋いだ先。根の繋ぎには無い。
    pub(crate) const fn on(self) -> Option<Spot> {
        match self {
            Point::Top => None,
            Point::On(spot) => Some(spot),
        }
    }

    /// 繋いだ先の繋ぎが `old` なら `new` にする。
    pub(crate) fn renamed(&mut self, old: MountId, new: MountId) {
        if let Point::On(spot) = self
            && spot.mount == old
        {
            spot.mount = new;
        }
    }
}
