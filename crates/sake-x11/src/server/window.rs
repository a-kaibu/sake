//! ウィンドウの木と、見えている所。

use sake_num::{Absent, OrAbsent as _};
use sake_geom::{Point, Rect, Size};
use sake_ordered::BTreeMap as Map;

use super::draw::Written;
use super::id::WindowId;
use super::property::Property;
use super::{Client, ROOT, owner};
use crate::atom::Atom;
use crate::region::Region;

/// 出来事を選ぶ旗の集まり。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct EventMask(pub(super) u32);

impl EventMask {
    /// どちらかにある旗。
    pub(super) const fn or(self, other: EventMask) -> EventMask {
        EventMask(self.0 | other.0)
    }

    /// 両方にある旗。
    pub(super) const fn and(self, other: EventMask) -> EventMask {
        EventMask(self.0 & other.0)
    }

    /// `other` の旗を除いたもの。
    pub(super) const fn without(self, other: EventMask) -> EventMask {
        EventMask(self.0 & !other.0)
    }

    /// 同じ旗があるか。
    pub(super) const fn intersects(self, other: EventMask) -> bool {
        self.0 & other.0 != 0
    }

    /// 全ての旗が `other` にあるか。
    pub(super) const fn within(self, other: EventMask) -> bool {
        self.0 & !other.0 == 0
    }

    /// 旗が一つも無いか。
    pub(super) const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// 旗の一つと、その組。
pub(super) mod mask {
    use super::EventMask;

    pub(crate) const KEY_PRESS: EventMask = EventMask(1);
    pub(crate) const KEY_RELEASE: EventMask = EventMask(1 << 1);
    pub(crate) const BUTTON_PRESS: EventMask = EventMask(1 << 2);
    pub(crate) const BUTTON_RELEASE: EventMask = EventMask(1 << 3);
    pub(crate) const ENTER: EventMask = EventMask(1 << 4);
    pub(crate) const LEAVE: EventMask = EventMask(1 << 5);
    /// ボタンを押していないときの動き (PointerMotion)。
    pub(crate) const MOTION: EventMask = EventMask(1 << 6);
    pub(crate) const MOTION_HINT: EventMask = EventMask(1 << 7);
    /// ボタンを押したままの動き (Button1Motion から Button5Motion と ButtonMotion)。
    pub(crate) const DRAG: EventMask = EventMask(0x3F00);
    pub(crate) const KEYMAP: EventMask = EventMask(1 << 14);
    pub(crate) const EXPOSURE: EventMask = EventMask(1 << 15);
    pub(crate) const VISIBILITY: EventMask = EventMask(1 << 16);
    pub(crate) const STRUCTURE: EventMask = EventMask(1 << 17);
    pub(crate) const RESIZE_REDIRECT: EventMask = EventMask(1 << 18);
    pub(crate) const SUBSTRUCTURE: EventMask = EventMask(1 << 19);
    pub(crate) const SUBSTRUCTURE_REDIRECT: EventMask = EventMask(1 << 20);
    pub(crate) const PROPERTY: EventMask = EventMask(1 << 22);
    /// 一つの接続だけが選べる出来事。
    pub(crate) const EXCLUSIVE: EventMask = BUTTON_PRESS.or(RESIZE_REDIRECT).or(SUBSTRUCTURE_REDIRECT);
    /// 子で止めて親に送らないようにできる出来事 (キー、ボタン、ポインタの動き)。
    pub(crate) const PROPAGATABLE: EventMask = EventMask(0x3F4F);
    /// 定義のある旗の全部。
    pub(crate) const ALL: EventMask = EventMask(0x01FF_FFFF);
}

/// ウィンドウに残して `GetWindowAttributes` で返すだけの属性。
#[derive(Clone, Copy, Debug)]
pub(super) struct Kept {
    pub(super) bit_gravity: u8,
    pub(super) win_gravity: u8,
    pub(super) backing_store: u8,
    pub(super) backing_planes: u32,
    pub(super) backing_pixel: u32,
    pub(super) save_under: u8,
}

impl Default for Kept {
    /// 作った時の値 (NorthWest の win-gravity は 1)。
    fn default() -> Kept {
        Kept { bit_gravity: 0, win_gravity: 1, backing_store: 0, backing_planes: u32::MAX, backing_pixel: 0, save_under: 0 }
    }
}

#[derive(Debug)]
pub(super) struct Window {
    /// 根は `None`。
    pub(super) parent: Option<WindowId>,
    /// 下から上の順。
    pub(super) children: Vec<WindowId>,
    /// 親の中の、縁の外側の左上。
    pub(super) at: Point<i32>,
    /// 縁の内側の大きさ。
    pub(super) size: Size<i32>,
    pub(super) border: i32,
    /// `InputOnly` は描けず、出来事だけ受ける。
    pub(super) input_only: bool,
    pub(super) depth: u8,
    pub(super) mapped: bool,
    pub(super) override_redirect: bool,
    pub(super) kept: Kept,
    /// 接続ごとの、選んだ出来事。
    pub(super) selected: Map<Client, EventMask>,
    pub(super) do_not_propagate: EventMask,
    pub(super) properties: Map<Atom, Property>,
    /// 描いて残っている文字。
    pub(super) written: Vec<Written>,
    /// 最後に知らせた覆われ方。見えうるウィンドウでなければ `None`。
    pub(super) visibility: Option<Visibility>,
}

impl Window {
    /// どれかの接続が `events` のどれかを選んでいるか。
    pub(super) fn selects(&self, events: EventMask) -> bool {
        self.selected.values().any(|selected| selected.intersects(events))
    }

    /// `events` のどれかを選んでいる接続。
    pub(super) fn listeners(&self, events: EventMask) -> Vec<Client> {
        let mut found = Vec::new();
        for (client, selected) in &self.selected {
            if selected.intersects(events) {
                found.push(*client);
            }
        }
        found
    }
}

/// 見えうるウィンドウの、縁を含めた覆われ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Visibility {
    Unobscured,
    PartiallyObscured,
    FullyObscured,
}

impl Visibility {
    /// `VisibilityNotify` の欄の番号。
    pub(super) const fn number(self) -> u8 {
        match self {
            Visibility::Unobscured => 0,
            Visibility::PartiallyObscured => 1,
            Visibility::FullyObscured => 2,
        }
    }
}

#[derive(Debug)]
pub(super) struct Windows(Map<WindowId, Window>);

impl Windows {
    pub(super) fn new(screen: Size<u16>) -> Windows {
        let mut windows = Map::new();
        windows.insert(
            ROOT,
            Window {
                parent: None,
                children: Vec::new(),
                at: Point { x: 0, y: 0 },
                size: Size { width: i32::from(screen.width), height: i32::from(screen.height) },
                border: 0,
                input_only: false,
                depth: 24,
                mapped: true,
                override_redirect: false,
                kept: Kept::default(),
                selected: Map::new(),
                do_not_propagate: EventMask::default(),
                properties: Map::new(),
                written: Vec::new(),
                visibility: Some(Visibility::Unobscured),
            },
        );
        Windows(windows)
    }

    pub(super) fn get(&self, id: WindowId) -> Option<&Window> {
        self.0.get(&id)
    }

    pub(super) fn get_mut(&mut self, id: WindowId) -> Option<&mut Window> {
        self.0.get_mut(&id)
    }

    /// `window` を、親の子の一番上に置く。
    pub(super) fn insert(&mut self, id: WindowId, window: Window) {
        if let Some(parent) = window.parent.and_then(|parent| self.0.get_mut(&parent)) {
            parent.children.push(id);
        }
        self.0.insert(id, window);
    }

    /// `id` とその子孫を木から外して、子孫から順の番号を返す。
    pub(super) fn remove(&mut self, id: WindowId) -> Vec<WindowId> {
        let mut removed = Vec::new();
        if let Some(parent) = self.0.get(&id).and_then(|window| window.parent)
            && let Some(parent) = self.0.get_mut(&parent)
        {
            parent.children.retain(|child| *child != id);
        }
        let mut rest = vec![id];
        while let Some(id) = rest.pop() {
            if let Some(window) = self.0.remove(&id) {
                rest.extend(window.children);
                removed.push(id);
            }
        }
        removed.reverse();
        removed
    }

    /// `client` の選んだ出来事を捨てる。
    pub(super) fn forget(&mut self, client: Client) {
        for window in self.0.values_mut() {
            window.selected.remove(&client);
        }
    }

    /// `client` の作ったウィンドウ。
    pub(super) fn made_by(&self, client: Client) -> Vec<WindowId> {
        let mut found = Vec::new();
        for &id in self.0.keys() {
            if owner(id.0) == Some(client) {
                found.push(id);
            }
        }
        found
    }

    /// `id` と先祖。`id` が先頭で、根が末尾。
    pub(super) fn lineage(&self, id: WindowId) -> Vec<WindowId> {
        core::iter::successors(self.0.contains_key(&id).then_some(id), |id| self.0.get(id).and_then(|window| window.parent)).collect()
    }

    /// 自分と先祖が全て mapped か。
    pub(super) fn viewable(&self, id: WindowId) -> bool {
        let lineage = self.lineage(id);
        !lineage.is_empty() && lineage.iter().all(|id| self.0.get(id).is_some_and(|window| window.mapped))
    }

    /// 縁の内側の左上の、画面の座標。
    pub(super) fn origin(&self, id: WindowId) -> Point<i32> {
        self.lineage(id).iter().filter_map(|id| self.0.get(id)).fold(Point { x: 0, y: 0 }, |sum, window| Point {
            x: sum.x.saturating_add(window.at.x).saturating_add(window.border),
            y: sum.y.saturating_add(window.at.y).saturating_add(window.border),
        })
    }

    /// 縁の内側の、画面の座標の長方形。
    pub(super) fn inner(&self, id: WindowId) -> Option<Rect<i32>> {
        let window = self.0.get(&id)?;
        let Point { x, y } = self.origin(id);
        Some(Rect { left: x, top: y, right: x.saturating_add(window.size.width), bottom: y.saturating_add(window.size.height) })
    }

    /// 縁を含む、画面の座標の長方形。
    pub(super) fn outer(&self, id: WindowId) -> Option<Rect<i32>> {
        let border = self.0.get(&id)?.border;
        let inner = self.inner(id)?;
        Some(Rect {
            left: inner.left.saturating_sub(border),
            top: inner.top.saturating_sub(border),
            right: inner.right.saturating_add(border),
            bottom: inner.bottom.saturating_add(border),
        })
    }

    /// `id` の中身が画面に見えている所 (画面の座標)。子と、自分や先祖より上の兄弟に覆われた所は除く。
    pub(super) fn visible(&self, id: WindowId) -> Region {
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
    pub(super) fn border_clip(&self, id: WindowId) -> Region {
        if !self.viewable(id) || self.0.get(&id).is_none_or(|window| window.input_only) {
            return Region::default();
        }
        self.outer(id).map_or_else(Region::default, |outer| self.clip(id, Region::new(outer), true))
    }

    /// `id` の今の覆われ方。`InputOnly` と、見えうるのでないウィンドウには無い。
    pub(super) fn visibility(&self, id: WindowId) -> Option<Visibility> {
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
    pub(super) fn clipped_inner(&self, id: WindowId) -> Region {
        if !self.viewable(id) {
            return Region::default();
        }
        self.bounds(id)
    }

    /// [`Windows::clipped_inner`] を、見えていないウィンドウでも求める。
    pub(super) fn bounds(&self, id: WindowId) -> Region {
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

    /// `id` と子孫を、親を子より先に、兄弟は上から並べる。
    pub(super) fn subtree(&self, id: WindowId) -> Vec<WindowId> {
        let mut found = Vec::new();
        let mut rest = vec![id];
        while let Some(id) = rest.pop() {
            if let Some(window) = self.0.get(&id) {
                found.push(id);
                for &child in &window.children {
                    rest.push(child);
                }
            }
        }
        found
    }

    /// `id` と子孫を、子を親より先に、兄弟は上から並べる (Xorg が `DestroyNotify` を送る順)。
    pub(super) fn leaves_first(&self, id: WindowId) -> Vec<WindowId> {
        let mut found = Vec::new();
        let mut rest = vec![id];
        // 兄弟を下から辿った親が先の並びを、逆にする。
        while let Some(id) = rest.pop() {
            if let Some(window) = self.0.get(&id) {
                found.push(id);
                for &child in window.children.iter().rev() {
                    rest.push(child);
                }
            }
        }
        found.reverse();
        found
    }

    /// 画面の点 `at` にある、一番深い viewable なウィンドウ。
    pub(super) fn at(&self, at: Point<i32>) -> WindowId {
        let holds = |rect: Rect<i32>| rect.left <= at.x && at.x < rect.right && rect.top <= at.y && at.y < rect.bottom;
        let mut found = ROOT;
        loop {
            let children = self.0.get(&found).map(|window| window.children.as_slice()).absent_default(Absent::NotFound);
            let mut next = None;
            for &child in children.iter().rev() {
                if self.0.get(&child).is_some_and(|window| window.mapped) && self.outer(child).is_some_and(holds) {
                    next = Some(child);
                    break;
                }
            }
            match next {
                Some(next) => found = next,
                None => return found,
            }
        }
    }
}
