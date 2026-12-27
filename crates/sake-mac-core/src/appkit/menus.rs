//! `NSMenu` と `NSMenuItem` の状態。作ったばかりの値と、有効になる決まりは kikizake の組 objc の appkit-menu と
//! appkit-mainmenu (macOS 26)。

use sake_ordered::BTreeMap;

/// `keyEquivalentModifierMask` の初めの値 (Command)。
const COMMAND: u64 = 0x10_0000;

/// `init` した項目の題。
const UNNAMED: &str = "NSMenuItem";

/// `NSMenu`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    /// 題。
    pub title: Vec<u16>,
    /// 項目の番地 (上から)。
    pub items: Vec<u64>,
}

/// `NSMenuItem`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// 画面の木の番号。
    pub serial: u32,
    /// 題。
    pub title: Vec<u16>,
    /// `keyEquivalent`。
    pub key: Vec<u16>,
    /// `keyEquivalentModifierMask`。
    pub mask: u64,
    /// 動作のセレクタの番地 (無ければ 0)。
    pub action: u64,
    /// 相手 (nil は 0)。
    pub target: u64,
    /// 下の一覧のメニュー。
    pub submenu: Option<u64>,
    /// 区切りの線か。
    pub separator: bool,
    /// プログラムに答える `isEnabled`。`update` と項目の実行が決め直す。
    pub enabled: bool,
    /// 画面で選べるか。アプリが操作を待つたびに決め直す。
    pub usable: bool,
}

impl Item {
    /// `init` した項目。
    #[must_use]
    pub fn new(serial: u32) -> Self {
        Self { serial, title: UNNAMED.encode_utf16().collect(), key: Vec::new(), mask: COMMAND, action: 0, target: 0, submenu: None, separator: false, enabled: true, usable: true }
    }

    /// `separatorItem`。
    #[must_use]
    pub fn separator(serial: u32) -> Self {
        Self { title: Vec::new(), separator: true, enabled: false, usable: false, ..Self::new(serial) }
    }

    /// 自動で有効を決めるメニューでの有効。`answered` は、動作を受けるもの (相手か応答の連なり) があるか。
    #[must_use]
    pub const fn validated(&self, answered: bool) -> bool {
        !self.separator && (self.submenu.is_some() || (self.action != 0 && answered))
    }
}

/// アプリの持つメニューの全て。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menus {
    /// 番地からメニュー。
    pub menus: BTreeMap<u64, Menu>,
    /// 番地から項目。
    pub items: BTreeMap<u64, Item>,
    /// `setMainMenu:` のメニュー (無ければ 0)。
    pub main: u64,
    /// アプリの名前。行の初めの項目は、この名前で出る。
    pub application: Vec<u16>,
    /// 画面を操作する呼ぶ側が開いたメニュー (下の一覧は後ろ)。
    pub open: Vec<u64>,
}

impl Menus {
    /// メニュー `menu` の一番下に項目 `item` を足す。メニューと項目でないものと、どこかに入っている項目は `false`
    /// (AppKit は例外を投げる)。
    pub fn add(&mut self, place: Place) -> bool {
        let Place { menu, item } = place;
        if !self.items.contains_key(&item) || self.menus.values().any(|held| held.items.contains(&item)) {
            return false;
        }
        let Some(menu) = self.menus.get_mut(&menu) else { return false };
        menu.items.push(item);
        true
    }

    /// 番号 `serial` の項目の番地。
    #[must_use]
    pub fn find(&self, serial: u32) -> Option<u64> {
        self.items.iter().find(|(_, item)| item.serial == serial).map(|(&at, _)| at)
    }

    /// 名指しで押せる項目: 開いたメニューがあれば一番下の一覧の項目、行の項目はいつでも。
    #[must_use]
    pub fn reachable(&self, item: u64) -> bool {
        let holds = |menu: u64| self.menus.get(&menu).is_some_and(|menu| menu.items.contains(&item));
        holds(self.main) || self.open.last().is_some_and(|&menu| holds(menu))
    }

    /// 行の項目 `item` か、開いた一覧の項目 `item` の下の一覧を開く。
    pub fn expand(&mut self, item: u64) {
        let Some(submenu) = self.items.get(&item).and_then(|item| item.submenu) else { return };
        if self.menus.get(&self.main).is_some_and(|bar| bar.items.contains(&item)) {
            self.open.clear();
        }
        self.open.push(submenu);
    }
}

/// メニューと、そこに足す項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// メニュー。
    pub menu: u64,
    /// 項目。
    pub item: u64,
}

#[cfg(test)]
mod tests;
