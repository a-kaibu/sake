//! ウィンドウの木と、見えている所。

use crate::server::xinput::Selections;
use super::screen::Background;
use sake_num::{Absent, OrAbsent as _};
use sake_geom::{Point, Rect, Size};
use sake_ordered::BTreeMap as Map;

mod clip;
mod events;

pub(super) use self::events::{EventMask, mask};

use super::draw::Written;
use super::id::WindowId;
use super::property::Properties;
use super::{Client, ROOT, owner};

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
    pub(super) background: Background,
    /// 色の表の番号。`InputOnly` と、表を捨てられたウィンドウは 0。
    pub(super) colormap: u32,
    /// 接続ごとの、選んだ出来事。
    pub(super) selected: Map<Client, EventMask>,
    /// XInput2 の選び。
    pub(super) xinput: Selections,
    pub(super) do_not_propagate: EventMask,
    pub(super) properties: Properties,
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
                background: Background::None,
                input_only: false,
                depth: 24,
                mapped: true,
                override_redirect: false,
                kept: Kept::default(),
                colormap: super::COLORMAP,
                selected: Map::new(),
                xinput: Selections::default(),
                do_not_propagate: EventMask::default(),
                properties: Properties::default(),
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

    /// `id` を `parent` の子の一番上に移して、親の中の `at` に置く。`parent` は `id` の子孫ではないこと。
    pub(super) fn adopt(&mut self, id: WindowId, (parent, at): (WindowId, Point<i32>)) {
        let Some(window) = self.0.get_mut(&id) else { return };
        window.at = at;
        let old = window.parent.replace(parent);
        if let Some(old) = old.and_then(|old| self.0.get_mut(&old)) {
            old.children.retain(|child| *child != id);
        }
        if let Some(parent) = self.0.get_mut(&parent) {
            parent.children.push(id);
        }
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
            window.xinput.forget(client);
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
