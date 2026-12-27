//! ウィンドウの画面に見えている所。

use sake_num::{Absent, OrAbsent as _};

use super::{Visibility, Windows};
use crate::region::Region;
use crate::server::id::WindowId;

impl Windows {
    /// `id` の中身が画面に見えている所 (画面の座標)。子と、自分や先祖より上の兄弟に覆われた所は除く。
    pub(in crate::server) fn visible(&self, id: WindowId) -> Region {
        let empty = Region::default();
        if !self.viewable(id) || self.0.get(&id).is_none_or(|window| window.input_only) {
            return empty;
        }
        let Some(own) = self.inner(id) else { return empty };
        let mut region = Region::new(own);
        for child in self.0.get(&id).map(|window| window.children.as_slice()).absent_default(Absent::NotFound) {
            region = region.subtract(&self.covering(*child));
        }
        self.clip(id, region, true)
    }

    /// `id` の縁と子を含めて画面に見えている所。自分や先祖より上の兄弟に覆われた所は除く。
    pub(in crate::server) fn border_clip(&self, id: WindowId) -> Region {
        if !self.viewable(id) || self.0.get(&id).is_none_or(|window| window.input_only) {
            return Region::default();
        }
        self.outer(id).map_or_else(Region::default, |outer| self.clip(id, Region::new(outer), true))
    }

    /// `id` の今の覆われ方。`InputOnly` と、見えうるのでないウィンドウには無い。
    pub(in crate::server) fn visibility(&self, id: WindowId) -> Option<Visibility> {
        if !self.viewable(id) || self.0.get(&id).is_none_or(|window| window.input_only) {
            return None;
        }
        let shown = self.border_clip(id);
        Some(if shown.is_empty() {
            Visibility::FullyObscured
        } else if self.outer(id).is_some_and(|outer| Region::new(outer) == shown) {
            Visibility::Unobscured
        } else {
            Visibility::PartiallyObscured
        })
    }

    /// `id` の中身の長方形を、先祖の中身に切り詰めたもの (兄弟と子に覆われた所も含む)。
    pub(in crate::server) fn clipped_inner(&self, id: WindowId) -> Region {
        if !self.viewable(id) {
            return Region::default();
        }
        self.bounds(id)
    }

    /// [`Windows::clipped_inner`] を、見えていないウィンドウでも求める。
    pub(in crate::server) fn bounds(&self, id: WindowId) -> Region {
        self.inner(id).map_or_else(Region::default, |inner| self.clip(id, Region::new(inner), false))
    }

    /// `region` を先祖の中身に切り詰め、`covered` なら自分や先祖より上の兄弟に覆われた所を除く。
    fn clip(&self, id: WindowId, mut region: Region, covered: bool) -> Region {
        let empty = Region::default();
        let lineage = self.lineage(id);
        for pair in lineage.windows(2) {
            let &[below, parent] = pair else { continue };
            let Some(bounds) = self.inner(parent) else { return empty };
            region = region.intersection(&Region::new(bounds));
            if !covered {
                continue;
            }
            let Some(siblings) = self.0.get(&parent).map(|window| window.children.as_slice()) else { return empty };
            let mut higher = false;
            for &sibling in siblings {
                if higher {
                    region = region.subtract(&self.covering(sibling));
                }
                higher = higher || sibling == below;
            }
        }
        region
    }

    /// `id` が下を覆う所。mapped でないか `InputOnly` なら空。
    fn covering(&self, id: WindowId) -> Region {
        match (self.0.get(&id), self.outer(id)) {
            (Some(window), Some(outer)) if window.mapped && !window.input_only => Region::new(outer),
            (Some(_) | None, Some(_) | None) => Region::default(),
        }
    }
}
