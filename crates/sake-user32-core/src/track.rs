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

mod owner;
mod spot;
#[cfg(test)]
mod tests;

use sake_save::Save;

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

/// メニューのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct MenuId(#[save(1)] pub u32);

/// 項目を選んだときにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// 番号を実行する。
    Command(u32),
    /// サブメニューを開く。
    Popup(MenuId),
    /// 区切り (選べない)。
    Separator,
}

/// 追跡が読む項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// 選んだときにすること。
    pub pick: Pick,
    /// WM_MENUSELECT の上位の語に載る、項目の状態の旗 (灰色・無効・印)。
    pub state: u32,
    /// 名前の `&` の次の文字 (ASCII は大文字)。
    pub mnemonic: Option<u16>,
}

/// メニューの中身。WM_INITMENUPOPUP の中で変わるので、追跡は操作のたびに読み直す。
pub trait Menus {
    /// メニューの項目 (位置の順)。
    fn items(&self, menu: MenuId) -> Vec<Item>;
}

/// メニューの行の上の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Slot {
    /// 題名の欄のシステムメニュー。
    #[save(1)]
    System,
    /// 行の項目の位置。
    #[save(2)]
    Item(#[save(1)] u32),
}

/// マウスのある所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// メニューの行の項目。
    Bar(Slot),
    /// 開いたメニューの項目。
    Entry {
        /// 開いたメニューの深さ (初めが 0)。
        depth: usize,
        /// 項目の位置。
        item: u32,
    },
    /// 開いたメニューの、項目でない所 (枠)。
    Border,
    /// どのメニューでもない所。
    Outside,
}

/// 追跡が受けるキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// VK_UP。
    Up,
    /// VK_DOWN。
    Down,
    /// VK_LEFT。
    Left,
    /// VK_RIGHT。
    Right,
    /// VK_RETURN。
    Enter,
    /// VK_ESCAPE。
    Escape,
}

/// 追跡が受けるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// マウスの左のボタンを押した。
    Press(Spot),
    /// 離した。
    Release(Spot),
    /// 動いた。
    Move(Spot),
    /// キー。
    Key(Key),
    /// 文字。
    Char(u16),
    /// [`Effect::SelectFirst`] の前の列を送り終えた。
    SelectFirst,
    /// EndMenu。
    Cancel,
    /// サブメニューのある項目をマウスで指してから、開くまでの時間が過ぎた。
    Delay,
}

/// 実行する項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Chosen {
    /// 項目の番号。
    #[save(1)]
    pub id: u32,
    /// システムメニューの項目 (WM_COMMAND でなく WM_SYSCOMMAND)。
    #[save(2)]
    pub system: bool,
}

/// 追跡がすること (この順にする)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Effect {
    /// WM_ENTERMENULOOP。
    #[save(1)]
    EnterLoop {
        /// TrackPopupMenu の追跡。
        #[save(1)]
        popup: bool,
    },
    /// WM_INITMENU。
    #[save(2)]
    InitMenu(#[save(1)] MenuId),
    /// WM_INITMENUPOPUP。
    #[save(3)]
    InitPopup {
        /// 開くメニュー。
        #[save(1)]
        menu: MenuId,
        /// 親の中の位置。
        #[save(2)]
        position: u32,
        /// システムメニュー。
        #[save(3)]
        system: bool,
    },
    /// メニューのウィンドウを見せる。
    #[save(4)]
    Show(#[save(1)] MenuId),
    /// メニューのウィンドウを消す。
    #[save(5)]
    Hide(#[save(1)] MenuId),
    /// WM_UNINITMENUPOPUP。
    #[save(6)]
    Uninit {
        /// 閉じるメニュー。
        #[save(1)]
        menu: MenuId,
        /// システムメニュー。
        #[save(2)]
        system: bool,
    },
    /// WM_MENUSELECT。
    #[save(7)]
    Select {
        /// wParam。
        #[save(1)]
        param: u32,
        /// lParam (閉じるときは無い)。
        #[save(2)]
        menu: Option<MenuId>,
    },
    /// WM_MENUCHAR。
    #[save(8)]
    MenuChar {
        /// wParam。
        #[save(1)]
        param: u32,
        /// lParam。
        #[save(2)]
        menu: MenuId,
    },
    /// キャプチャを放す。
    #[save(9)]
    ReleaseCapture,
    /// WM_EXITMENULOOP。
    #[save(10)]
    ExitLoop {
        /// TrackPopupMenu の追跡。
        #[save(1)]
        popup: bool,
    },
    /// 前の列を送ってから [`Event::SelectFirst`] を与える (開いたメニューの中身は WM_INITMENUPOPUP で決まる)。
    #[save(11)]
    SelectFirst,
    /// 追跡の終わり。実行する項目があれば、この後で持ち主へ知らせる。
    #[save(12)]
    Finish(#[save(1)] Option<Chosen>),
    /// 追跡を閉じたクリックを、ウィンドウにも届ける。
    #[save(13)]
    Replay,
}

/// 記録に無い操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// 区切りの上のマウス。
    PointAtSeparator,
    /// サブメニューを開いたまま親のメニューを指す。
    PointAtParent,
    /// 同じ文字の項目が複数ある。
    SharedMnemonic,
    /// 灰色の項目の文字。
    DisabledMnemonic,
    /// 行の番号の項目を Enter・上下・文字で選ぶ。
    KeyOnBarCommand,
}

/// 追跡を始めた形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Root {
    /// メニューの行。
    #[save(1)]
    Bar {
        /// 行のメニュー。
        #[save(1)]
        bar: MenuId,
        /// システムメニューを唯一の項目に持つ行 (題名の欄にシステムメニューが無ければ無い)。
        #[save(2)]
        system: Option<MenuId>,
    },
    /// TrackPopupMenu。
    #[save(2)]
    Popup {
        /// メニュー。
        #[save(1)]
        menu: MenuId,
        /// TPM_NONOTIFY が無い。
        #[save(2)]
        notify: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Level {
    #[save(1)]
    menu: MenuId,
    #[save(2)]
    system: bool,
    #[save(3)]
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
    #[save(1)]
    root: Root,
    /// 開いたメニュー (浅い方から)。
    #[save(2)]
    open: Vec<Level>,
    /// 行で選んでいる場所。
    #[save(3)]
    bar: Option<Slot>,
    /// 開いている項目をもう一度押した (離せば閉じる)。
    #[save(4)]
    again: bool,
}

/// 追跡の始め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// 行の項目をマウスで押した (SC_MOUSEMENU)。
    Click(Slot),
    /// Alt を離した (SC_KEYMENU)。
    Alt,
    /// TrackPopupMenu。
    Popup,
}

const fn select_param(item: &Item, position: u32, extra: u32) -> u32 {
    let (low, popup) = match item.pick {
        Pick::Command(id) => (id, 0),
        Pick::Popup(_) => (position, POPUP),
        Pick::Separator => (position, 0),
    };
    ((item.state | HILITE | popup | extra) << 16) | (low & 0xFFFF)
}

const fn hand_flag(hand: Hand) -> u32 {
    match hand {
        Hand::Mouse => MOUSESELECT,
        Hand::Keys => 0,
    }
}

const fn system_flag(system: bool) -> u32 {
    if system { SYSMENU } else { 0 }
}

fn item_at(items: &[Item], position: u32) -> Option<Item> {
    match usize::try_from(position) {
        Ok(index) => items.get(index).copied(),
        Err(std::num::TryFromIntError { .. }) => None,
    }
}

/// 区切りを飛ばして、`from` の次 (`forward`) か前の項目。`from` が無ければ端から。
fn neighbour(items: &[Item], from: Option<u32>, forward: bool) -> Option<u32> {
    let Ok(count) = u32::try_from(items.len()) else {
        return None;
    };
    let mut at = from;
    for _ in 0..count {
        let next = match at {
            Some(position) if forward => position.checked_add(1).filter(|next| *next < count),
            Some(position) => position.checked_sub(1),
            None => None,
        };
        // 端の先は反対の端。
        let position = next.or(if forward { Some(0) } else { count.checked_sub(1) })?;
        if item_at(items, position).is_some_and(|item| item.pick != Pick::Separator) {
            return Some(position);
        }
        at = Some(position);
    }
    None
}

fn matching(items: &[Item], character: u16) -> Vec<(u32, Item)> {
    let wanted = match u8::try_from(character) {
        Ok(byte) => u16::from(byte.to_ascii_uppercase()),
        Err(_) => character,
    };
    let mut found = Vec::new();
    let mut position = 0u32;
    for item in items {
        if item.mnemonic == Some(wanted) {
            found.push((position, *item));
        }
        position = position.saturating_add(1);
    }
    found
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
                    Start::Click(slot) => track.go(slot, Hand::Mouse, true, menus, &mut out),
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

    /// 行の場所の項目と、WM_MENUSELECT の lParam のメニューと、位置。
    fn slot_item(&self, slot: Slot, menus: &impl Menus) -> Option<(MenuId, u32, Item)> {
        let Root::Bar { bar, system } = self.root else {
            return None;
        };
        let (menu, position) = match slot {
            Slot::System => (system?, 0),
            Slot::Item(position) => (bar, position),
        };
        item_at(&menus.items(menu), position).map(|item| (menu, position, item))
    }

    fn highlight(&mut self, slot: Slot, hand: Hand, menus: &impl Menus, out: &mut Vec<Effect>) {
        if let Some((menu, position, item)) = self.slot_item(slot, menus) {
            self.bar = Some(slot);
            let flags = hand_flag(hand) | system_flag(slot == Slot::System);
            out.push(Effect::Select { param: select_param(&item, position, flags), menu: Some(menu) });
        }
    }

    fn open_sub(&mut self, menu: MenuId, position: u32, system: bool, out: &mut Vec<Effect>) {
        out.push(Effect::InitPopup { menu, position, system });
        out.push(Effect::Show(menu));
        self.open.push(Level { menu, system, selected: None });
    }

    /// 行の `slot` を選び、`opening` でサブメニューのある項目なら開く。
    fn go(&mut self, slot: Slot, hand: Hand, opening: bool, menus: &impl Menus, out: &mut Vec<Effect>) {
        self.highlight(slot, hand, menus, out);
        let Some((_, position, Item { pick: Pick::Popup(sub), .. })) = self.slot_item(slot, menus) else {
            return;
        };
        if !opening {
            return;
        }
        let system = slot == Slot::System;
        self.open_sub(sub, if system { 0 } else { position }, system, out);
        if hand == Hand::Keys {
            out.push(Effect::SelectFirst);
        }
    }

    /// 行の別の場所へ移る。開いていれば片付けて、開いたまま移る。
    fn switch(&mut self, slot: Slot, hand: Hand, menus: &impl Menus, out: &mut Vec<Effect>) {
        let opening = !self.open.is_empty();
        self.fold(0, out);
        if opening && let Some(old) = self.bar {
            self.highlight(old, hand, menus, out);
        }
        self.go(slot, hand, opening || hand == Hand::Mouse, menus, out);
    }

    /// 深さ `depth` より深いメニューを、深い方から閉じる。
    fn fold(&mut self, depth: usize, out: &mut Vec<Effect>) {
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

    /// 全てを閉じる。`release_first` は、片付ける前にキャプチャを放す (TrackPopupMenu の追跡と EndMenu)。
    fn end(&mut self, release_first: bool, chosen: Option<Chosen>, out: &mut Vec<Effect>) {
        if release_first {
            out.push(Effect::ReleaseCapture);
        }
        self.fold(0, out);
        if !release_first {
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

    fn close(&mut self, chosen: Option<Chosen>, out: &mut Vec<Effect>) {
        self.end(matches!(self.root, Root::Popup { .. }), chosen, out);
    }

    /// 深さ `depth` のメニューの `position` を選ぶ。
    fn choose(&mut self, depth: usize, position: u32, hand: Hand, menus: &impl Menus, out: &mut Vec<Effect>) {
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
    fn deepest(&self, menus: &impl Menus) -> Option<(usize, Level, Option<(u32, Item)>)> {
        let depth = self.open.len().checked_sub(1)?;
        let level = *self.open.get(depth)?;
        let selected = level.selected.and_then(|position| item_at(&menus.items(level.menu), position).map(|item| (position, item)));
        Some((depth, level, selected))
    }

    /// 選んだ項目を実行するか開く。灰色なら `false`。
    fn activate(&mut self, position: u32, item: Item, system: bool, out: &mut Vec<Effect>) -> bool {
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
    fn back(&mut self, menus: &impl Menus, out: &mut Vec<Effect>) {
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

    /// 行の場所 (システムメニュー、項目の順の輪) の隣。
    fn beside(&self, forward: bool, menus: &impl Menus) -> Option<Slot> {
        let Root::Bar { bar, system } = self.root else {
            return None;
        };
        let Ok(count) = u32::try_from(menus.items(bar).len()) else {
            return None;
        };
        let last = count.checked_sub(1)?;
        let edge = if system.is_some() { Slot::System } else if forward { Slot::Item(0) } else { Slot::Item(last) };
        Some(match (self.bar?, forward) {
            (Slot::System, true) => Slot::Item(0),
            (Slot::System, false) => Slot::Item(last),
            (Slot::Item(position), true) => match position.checked_add(1) {
                Some(next) if next < count => Slot::Item(next),
                Some(_) | None => edge,
            },
            (Slot::Item(position), false) => match position.checked_sub(1) {
                Some(previous) => Slot::Item(previous),
                None => edge,
            },
        })
    }

    /// 行の隣へ移る。TrackPopupMenu のメニューには行が無く、何もしない。
    fn side(&mut self, forward: bool, menus: &impl Menus, out: &mut Vec<Effect>) {
        if let Some(slot) = self.beside(forward, menus) {
            self.switch(slot, Hand::Keys, menus, out);
        }
    }

    fn key(&mut self, key: Key, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        let Some((depth, level, selected)) = self.deepest(menus) else {
            return self.bar_key(key, menus, out);
        };
        match key {
            Key::Up | Key::Down => {
                if let Some(next) = neighbour(&menus.items(level.menu), level.selected, key == Key::Down) {
                    self.choose(depth, next, Hand::Keys, menus, out);
                }
            }
            Key::Right => match selected {
                Some((position, item @ Item { pick: Pick::Popup(_), .. })) if item.state & OFF == 0 => {
                    self.activate(position, item, level.system, out);
                }
                _ => self.side(true, menus, out),
            },
            Key::Left if depth > 0 => self.back(menus, out),
            Key::Left => self.side(false, menus, out),
            Key::Enter => {
                let done = match selected {
                    Some((position, item)) => self.activate(position, item, level.system, out),
                    None => false,
                };
                if !done {
                    self.close(None, out);
                }
            }
            Key::Escape => match (depth, self.root) {
                (0, Root::Popup { .. }) => self.close(None, out),
                _ => self.back(menus, out),
            },
        }
        Ok(())
    }

    fn bar_key(&mut self, key: Key, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        match key {
            Key::Left => self.side(false, menus, out),
            Key::Right => self.side(true, menus, out),
            Key::Escape => self.close(None, out),
            Key::Up | Key::Down | Key::Enter => {
                let Some(slot) = self.bar else {
                    return Ok(());
                };
                let Some((_, position, Item { pick: Pick::Popup(sub), .. })) = self.slot_item(slot, menus) else {
                    return Err(Unmeasured::KeyOnBarCommand);
                };
                let system = slot == Slot::System;
                self.open_sub(sub, if system { 0 } else { position }, system, out);
                out.push(Effect::SelectFirst);
            }
        }
        Ok(())
    }

    fn character(&mut self, character: u16, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        match self.deepest(menus) {
            Some((depth, level, _)) => self.entry_character(depth, level, character, menus, out),
            None => self.bar_character(character, menus, out),
        }
    }

    /// 開いたメニューの項目の文字。
    fn entry_character(&mut self, depth: usize, level: Level, character: u16, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        let found = matching(&menus.items(level.menu), character);
        if found.len() > 1 {
            return Err(Unmeasured::SharedMnemonic);
        }
        let Some((position, item)) = found.first().copied() else {
            let flags = POPUP | system_flag(level.system);
            out.push(Effect::MenuChar { param: (flags << 16) | u32::from(character), menu: level.menu });
            return Ok(());
        };
        if item.state & OFF != 0 {
            return Err(Unmeasured::DisabledMnemonic);
        }
        self.choose(depth, position, Hand::Keys, menus, out);
        self.activate(position, item, level.system, out);
        Ok(())
    }

    /// 行だけを選んでいるときの文字。
    fn bar_character(&mut self, character: u16, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        let Root::Bar { bar, .. } = self.root else {
            return Ok(());
        };
        let found = matching(&menus.items(bar), character);
        if found.len() > 1 {
            return Err(Unmeasured::SharedMnemonic);
        }
        let Some((position, item)) = found.first().copied() else {
            out.push(Effect::MenuChar { param: u32::from(character), menu: bar });
            self.close(None, out);
            return Ok(());
        };
        match item.pick {
            Pick::Popup(_) => self.go(Slot::Item(position), Hand::Keys, true, menus, out),
            Pick::Command(_) | Pick::Separator => return Err(Unmeasured::KeyOnBarCommand),
        }
        Ok(())
    }

    fn point(&mut self, spot: Spot, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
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
                    && let Some(first) = neighbour(&menus.items(level.menu), None, true)
                {
                    self.choose(depth, first, Hand::Keys, menus, &mut out);
                }
            }
            Event::Cancel => self.end(true, None, &mut out),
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
