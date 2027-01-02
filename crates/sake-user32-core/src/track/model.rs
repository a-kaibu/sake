//! 追跡が受けるもの、読むもの、返すもの。

use sake_save::Save;

/// メニューのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct MenuId(pub u32);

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
    System,
    /// 行の項目の位置。
    Item(u32),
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
    pub id: u32,
    /// システムメニューの項目 (WM_COMMAND でなく WM_SYSCOMMAND)。
    pub system: bool,
}

/// 追跡がすること (この順にする)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Effect {
    /// WM_ENTERMENULOOP。
    EnterLoop {
        /// TrackPopupMenu の追跡。
        popup: bool,
    },
    /// WM_INITMENU。
    InitMenu(MenuId),
    /// WM_INITMENUPOPUP。
    InitPopup {
        /// 開くメニュー。
        menu: MenuId,
        /// 親の中の位置。
        position: u32,
        /// システムメニュー。
        system: bool,
    },
    /// メニューのウィンドウを見せる。
    Show(MenuId),
    /// メニューのウィンドウを消す。
    Hide(MenuId),
    /// WM_UNINITMENUPOPUP。
    Uninit {
        /// 閉じるメニュー。
        menu: MenuId,
        /// システムメニュー。
        system: bool,
    },
    /// WM_MENUSELECT。
    Select {
        /// wParam。
        param: u32,
        /// lParam (閉じるときは無い)。
        menu: Option<MenuId>,
    },
    /// WM_MENUCHAR。
    MenuChar {
        /// wParam。
        param: u32,
        /// lParam。
        menu: MenuId,
    },
    /// キャプチャを放す。
    ReleaseCapture,
    /// WM_EXITMENULOOP。
    ExitLoop {
        /// TrackPopupMenu の追跡。
        popup: bool,
    },
    /// 前の列を送ってから [`Event::SelectFirst`] を与える (開いたメニューの中身は WM_INITMENUPOPUP で決まる)。
    SelectFirst,
    /// 追跡の終わり。実行する項目があれば、この後で持ち主へ知らせる。
    Finish(Option<Chosen>),
    /// 追跡を閉じたクリックを、ウィンドウにも届ける。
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
    Bar {
        /// 行のメニュー。
        bar: MenuId,
        /// システムメニューを唯一の項目に持つ行 (題名の欄にシステムメニューが無ければ無い)。
        system: Option<MenuId>,
    },
    /// TrackPopupMenu。
    Popup {
        /// メニュー。
        menu: MenuId,
        /// TPM_NONOTIFY が無い。
        notify: bool,
    },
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
