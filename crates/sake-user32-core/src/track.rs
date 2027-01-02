//! メニューの追跡の決まり: メニューの行と TrackPopupMenu で開いたメニューが、マウスとキーを受けて何をするか。
//!
//! 全て Windows 実機の記録 (`track/record.txt`。試験はこの記録の操作を同じ順に与えて、持ち主の窓が受けるメッセージを比べる)
//! で測った。
//! - メニューの行からの追跡を閉じるときは、開いたメニューを深い方から片付けて (WM_UNINITMENUPOPUP) からキャプチャを放す。
//!   TrackPopupMenu の追跡は、キャプチャを放してから片付ける。
//! - 開いたまま行の別の項目へ移ると、片付けてから、前の項目と次の項目の WM_MENUSELECT を続けて送る。
//! - キーで開いたメニューは初めの項目を選び、マウスで開いたメニューは何も選ばない。
//! - 区切りは上下のキーが飛ばし、灰色の項目は選べる。灰色の項目で Enter を押すと何もせずに全てを閉じ、クリックは何も閉じない。
//! - 行の端の先はシステムメニューで、その先は反対の端である。
//! - サブメニューの項目はマウスで指してから間を置くと開き、何も選ばない。EndMenu はキャプチャを先に放す。
//! - どの項目の文字でもないキーは WM_MENUCHAR を送り、行だけを選んでいるときはその後で追跡を終える。
//!
//! 記録に無い操作は [`Unmeasured`] を返す。

mod items;
mod keys;
mod looping;
mod model;
mod owner;
mod spot;
#[cfg(test)]
mod tests;
mod walk;

use sake_save::Save;

use self::items::{Way, item_at, neighbour};
use self::walk::{Below, Release};

pub use self::looping::{Looped, Pointer, looped, virtual_key};
pub use self::model::{Chosen, Effect, Event, Item, Key, MenuId, Menus, Pick, Root, Slot, Spot, Start, Unmeasured};
pub use self::owner::{Finished, Told, Tracked, finished};
pub use self::spot::{Opened, spot};

/// MF_GRAYED と MF_DISABLED: 選べるが実行できない。
const OFF: u32 = 0x0003;
/// MF_POPUP。
const POPUP: u32 = 0x0010;
/// MF_HILITE。
const HILITE: u32 = 0x0080;
/// MF_SYSMENU。
const SYSMENU: u32 = 0x2000;
/// MF_MOUSESELECT。
const MOUSESELECT: u32 = 0x8000;
/// 追跡を終えるときの WM_MENUSELECT の wParam (上位の語が 0xFFFF)。
const CLOSED: u32 = 0xFFFF_0000;

/// 開いたメニュー一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Level {
    menu: MenuId,
    system: bool,
    selected: Option<u32>,
}

/// 指し方。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hand {
    Mouse,
    Keys,
}

/// 追跡の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Track {
    root: Root,
    /// 開いたメニュー (浅い方から)。
    open: Vec<Level>,
    /// 行で選んでいる場所。
    bar: Option<Slot>,
    /// 開いている項目をもう一度押した (離せば閉じる)。
    again: bool,
}

impl Track {
    /// 追跡を始めて、初めにすることを答える。
    #[must_use]
    pub fn begin(root: Root, start: Start, menus: &impl Menus) -> (Self, Vec<Effect>) {
        let mut track = Self { root, open: Vec::new(), bar: None, again: false };
        let mut out = Vec::new();
        match root {
            Root::Bar { bar, .. } => {
                out.push(Effect::EnterLoop { popup: false });
                out.push(Effect::InitMenu(bar));
                match start {
                    Start::Click(slot) => track.go(slot, Hand::Mouse, Below::Open, menus, &mut out),
                    Start::Alt | Start::Popup => track.highlight(Slot::Item(0), Hand::Keys, menus, &mut out),
                }
            }
            Root::Popup { menu, notify } => {
                if notify {
                    out.push(Effect::EnterLoop { popup: true });
                    out.push(Effect::InitMenu(menu));
                    out.push(Effect::InitPopup { menu, position: 0, system: false });
                }
                out.push(Effect::Show(menu));
                track.open.push(Level { menu, system: false, selected: None });
            }
        }
        (track, out)
    }

    /// 開いたメニュー (浅い方から) と、それぞれで選んでいる項目。
    pub fn levels(&self) -> impl Iterator<Item = (MenuId, Option<u32>)> {
        self.open.iter().map(|level| (level.menu, level.selected))
    }

    /// 行で選んでいる場所。
    #[must_use]
    pub const fn bar_slot(&self) -> Option<Slot> {
        self.bar
    }

    /// 受けたものに応じてすること。
    ///
    /// # Errors
    /// 記録に無い操作は [`Unmeasured`]。
    pub fn step(&mut self, event: Event, menus: &impl Menus) -> Result<Vec<Effect>, Unmeasured> {
        let mut out = Vec::new();
        match event {
            Event::Press(Spot::Outside) => {
                self.close(None, &mut out);
                out.push(Effect::Replay);
            }
            Event::Press(Spot::Bar(slot)) if self.bar == Some(slot) && !self.open.is_empty() => self.again = true,
            Event::Press(spot) | Event::Move(spot) => self.point(spot, menus, &mut out)?,
            Event::Release(Spot::Bar(slot)) => {
                if std::mem::take(&mut self.again) {
                    self.close(None, &mut out);
                } else if self.bar == Some(slot)
                    && let Some((_, _, Item { pick: Pick::Command(id), state, .. })) = self.slot_item(slot, menus)
                    && state & OFF == 0
                {
                    self.close(Some(Chosen { id, system: false }), &mut out);
                }
            }
            Event::Release(Spot::Entry { depth, item }) => {
                if let Some(level) = self.open.get(depth).copied()
                    && level.selected == Some(item)
                    && self.open.len() == depth.saturating_add(1)
                    && let Some(chosen) = item_at(&menus.items(level.menu), item)
                    && chosen.state & OFF == 0
                {
                    match chosen.pick {
                        Pick::Command(id) => self.close(Some(Chosen { id, system: level.system }), &mut out),
                        Pick::Popup(sub) => self.open_sub(sub, item, level.system, &mut out),
                        Pick::Separator => {}
                    }
                }
            }
            Event::Release(Spot::Border | Spot::Outside) => self.again = false,
            Event::Key(key) => self.key(key, menus, &mut out)?,
            Event::Char(character) => self.character(character, menus, &mut out)?,
            Event::SelectFirst => {
                if let Some((depth, level, _)) = self.deepest(menus)
                    && let Some(first) = neighbour(&menus.items(level.menu), None, Way::Next)
                {
                    self.choose(depth, first, Hand::Keys, menus, &mut out);
                }
            }
            Event::Cancel => self.end(Release::BeforeFolding, None, &mut out),
            Event::Delay => {
                if let Some((_, level, Some((position, Item { pick: Pick::Popup(sub), state, .. })))) = self.deepest(menus)
                    && state & OFF == 0
                {
                    self.open_sub(sub, position, level.system, &mut out);
                }
            }
        }
        Ok(out)
    }
}
