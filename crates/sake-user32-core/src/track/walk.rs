//! 追跡の中の移り方: 行の項目を選ぶ、サブメニューを開く、閉じる。

use super::items::{Ring, SystemItem, Way, beside, hand_flag, item_at, select_param, system_flag};
use super::{Chosen, Effect, Hand, Item, Level, Menus, MenuId, Pick, Root, Slot, Spot, Track, Unmeasured};
use super::{CLOSED, OFF};

/// 選んだ項目のサブメニューを開くか。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Below {
    Open,
    Closed,
}

/// 全てを閉じるとき、キャプチャを放す時 (TrackPopupMenu の追跡と EndMenu は片付ける前)。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Release {
    BeforeFolding,
    AfterFolding,
}

impl Track {
    /// 行の場所の項目と、WM_MENUSELECT の lParam のメニューと、位置。
    pub(super) fn slot_item(&self, slot: Slot, menus: &impl Menus) -> Option<(MenuId, u32, Item)> {
        let Root::Bar { bar, system } = self.root else {
            return None;
        };
        let (menu, position) = match slot {
            Slot::System => (system?, 0),
            Slot::Item(position) => (bar, position),
        };
        item_at(&menus.items(menu), position).map(|item| (menu, position, item))
    }

    pub(super) fn highlight(&mut self, slot: Slot, hand: Hand, menus: &impl Menus, out: &mut Vec<Effect>) {
        if let Some((menu, position, item)) = self.slot_item(slot, menus) {
            self.bar = Some(slot);
            let flags = hand_flag(hand) | system_flag(slot == Slot::System);
            out.push(Effect::Select { param: select_param(&item, position, flags), menu: Some(menu) });
        }
    }

    pub(super) fn open_sub(&mut self, menu: MenuId, position: u32, system: bool, out: &mut Vec<Effect>) {
        out.push(Effect::InitPopup { menu, position, system });
        out.push(Effect::Show(menu));
        self.open.push(Level { menu, system, selected: None });
    }

    /// 行の `slot` を選び、`below` が [`Below::Open`] でサブメニューのある項目なら開く。
    pub(super) fn go(&mut self, slot: Slot, hand: Hand, below: Below, menus: &impl Menus, out: &mut Vec<Effect>) {
        self.highlight(slot, hand, menus, out);
        let Some((_, position, Item { pick: Pick::Popup(sub), .. })) = self.slot_item(slot, menus) else {
            return;
        };
        if below == Below::Closed {
            return;
        }
        let system = slot == Slot::System;
        self.open_sub(sub, if system { 0 } else { position }, system, out);
        if hand == Hand::Keys {
            out.push(Effect::SelectFirst);
        }
    }

    /// 行の別の場所へ移る。開いていれば片付けて、開いたまま移る。
    pub(super) fn switch(&mut self, slot: Slot, hand: Hand, menus: &impl Menus, out: &mut Vec<Effect>) {
        let opening = !self.open.is_empty();
        self.fold(0, out);
        if opening && let Some(old) = self.bar {
            self.highlight(old, hand, menus, out);
        }
        let below = if opening || hand == Hand::Mouse { Below::Open } else { Below::Closed };
        self.go(slot, hand, below, menus, out);
    }

    /// 深さ `depth` より深いメニューを、深い方から閉じる。
    pub(super) fn fold(&mut self, depth: usize, out: &mut Vec<Effect>) {
        while self.open.len() > depth {
            let Some(level) = self.open.pop() else {
                return;
            };
            out.push(Effect::Hide(level.menu));
            if !matches!(self.root, Root::Popup { notify: false, .. }) {
                out.push(Effect::Uninit { menu: level.menu, system: level.system });
            }
        }
    }

    /// 全てを閉じる。
    pub(super) fn end(&mut self, release: Release, chosen: Option<Chosen>, out: &mut Vec<Effect>) {
        if release == Release::BeforeFolding {
            out.push(Effect::ReleaseCapture);
        }
        self.fold(0, out);
        if release == Release::AfterFolding {
            out.push(Effect::ReleaseCapture);
        }
        out.push(Effect::Select { param: CLOSED, menu: None });
        match self.root {
            Root::Bar { .. } => out.push(Effect::ExitLoop { popup: false }),
            Root::Popup { notify: true, .. } => out.push(Effect::ExitLoop { popup: true }),
            Root::Popup { notify: false, .. } => {}
        }
        self.bar = None;
        out.push(Effect::Finish(chosen));
    }

    pub(super) fn close(&mut self, chosen: Option<Chosen>, out: &mut Vec<Effect>) {
        let release = match self.root {
            Root::Popup { .. } => Release::BeforeFolding,
            Root::Bar { .. } => Release::AfterFolding,
        };
        self.end(release, chosen, out);
    }

    /// 深さ `depth` のメニューの `position` を選ぶ。
    pub(super) fn choose(&mut self, depth: usize, position: u32, hand: Hand, menus: &impl Menus, out: &mut Vec<Effect>) {
        let Some(level) = self.open.get_mut(depth) else {
            return;
        };
        let Some(item) = item_at(&menus.items(level.menu), position) else {
            return;
        };
        level.selected = Some(position);
        let flags = hand_flag(hand) | system_flag(level.system);
        out.push(Effect::Select { param: select_param(&item, position, flags), menu: Some(level.menu) });
    }

    /// 一番深いメニューと、その選んでいる項目。
    pub(super) fn deepest(&self, menus: &impl Menus) -> Option<(usize, Level, Option<(u32, Item)>)> {
        let depth = self.open.len().checked_sub(1)?;
        let level = *self.open.get(depth)?;
        let selected = level.selected.and_then(|position| item_at(&menus.items(level.menu), position).map(|item| (position, item)));
        Some((depth, level, selected))
    }

    /// 選んだ項目を実行するか開く。灰色なら `false`。
    pub(super) fn activate(&mut self, position: u32, item: Item, system: bool, out: &mut Vec<Effect>) -> bool {
        if item.state & OFF != 0 {
            return false;
        }
        match item.pick {
            Pick::Command(id) => self.close(Some(Chosen { id, system }), out),
            Pick::Popup(sub) => {
                self.open_sub(sub, position, system, out);
                out.push(Effect::SelectFirst);
            }
            Pick::Separator => return false,
        }
        true
    }

    /// 一段閉じて、親 (のメニューか行) の選んでいる項目を選び直す。
    pub(super) fn back(&mut self, menus: &impl Menus, out: &mut Vec<Effect>) {
        let depth = self.open.len().saturating_sub(1);
        self.fold(depth, out);
        match depth.checked_sub(1) {
            Some(parent) => {
                if let Some(position) = self.open.get(parent).and_then(|level| level.selected) {
                    self.choose(parent, position, Hand::Keys, menus, out);
                }
            }
            None => {
                if let Some(slot) = self.bar {
                    self.highlight(slot, Hand::Keys, menus, out);
                }
            }
        }
    }

    /// 行の隣へ移る。TrackPopupMenu のメニューには行が無く、何もしない。
    pub(super) fn side(&mut self, way: Way, menus: &impl Menus, out: &mut Vec<Effect>) {
        let Root::Bar { bar, system } = self.root else {
            return;
        };
        let system = if system.is_some() { SystemItem::Present } else { SystemItem::Absent };
        if let Some(slot) = self.bar.and_then(|at| beside(at, Ring { items: &menus.items(bar), system }, way)) {
            self.switch(slot, Hand::Keys, menus, out);
        }
    }

    pub(super) fn point(&mut self, spot: Spot, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        match spot {
            Spot::Bar(slot) if self.bar != Some(slot) => self.switch(slot, Hand::Mouse, menus, out),
            Spot::Bar(_) | Spot::Border | Spot::Outside => {}
            Spot::Entry { depth, item } => {
                let Some(level) = self.open.get(depth).copied() else {
                    return Ok(());
                };
                if level.selected == Some(item) {
                    return Ok(());
                }
                if self.open.len() > depth.saturating_add(1) {
                    return Err(Unmeasured::PointAtParent);
                }
                if item_at(&menus.items(level.menu), item).is_some_and(|item| item.pick == Pick::Separator) {
                    return Err(Unmeasured::PointAtSeparator);
                }
                self.choose(depth, item, Hand::Mouse, menus, out);
            }
        }
        Ok(())
    }
}
