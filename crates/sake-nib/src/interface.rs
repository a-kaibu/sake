//! nib が表す画面: 窓・部品・メニュー・自分で作る物と、それらを結ぶ接続。
//!
//! どれも nib の中の番号 ([`Reference`]) で名指す。接続の両端もその番号で指す。

use crate::archive::Reference;

/// 位置と大きさ (点)。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// 左端。
    pub x: f64,
    /// 下端。
    pub y: f64,
    /// 幅。
    pub width: f64,
    /// 高さ。
    pub height: f64,
}

/// ボタンの見かけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// 押すボタン。
    Push,
    /// チェックボックス。
    Check,
    /// ラジオボタン。
    Radio,
}

/// 部品の種類と中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `NSView`。
    Plain,
    /// `NSButton`。`on` は入っているか。
    Button {
        /// 見出し。
        title: String,
        /// 見かけ。
        style: Style,
        /// 入っているか。
        on: bool,
        /// `bezelStyle`。
        bezel: u64,
    },
    /// `NSTextField`。
    TextField {
        /// 入っている文字列。
        text: String,
        /// 打ち替えられるか。
        editable: bool,
        /// 選べるか。
        selectable: bool,
        /// 枠があるか。
        bordered: bool,
        /// くぼんだ枠があるか。
        bezeled: bool,
        /// 地を塗るか。
        background: bool,
    },
}

/// 一つの部品と、その中の部品。
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// nib の中の番号。
    pub id: Reference,
    /// 種類と中身。
    pub kind: Kind,
    /// 親の中の位置と大きさ。
    pub frame: Rect,
    /// 使えるか。
    pub enabled: bool,
    /// 中の部品。
    pub children: Vec<View>,
}

/// メニューの一つの項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    /// nib の中の番号。
    pub id: Reference,
    /// 見出し。
    pub title: String,
    /// ショートカットの文字。
    pub key: String,
    /// 修飾キーの組 (`NSEventModifierFlags`)。
    pub modifiers: u64,
    /// 区切りの線か。
    pub separator: bool,
    /// 使えるか。
    pub enabled: bool,
    /// 下に開くメニュー。
    pub submenu: Option<Menu>,
}

/// メニュー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    /// nib の中の番号。
    pub id: Reference,
    /// 見出し。
    pub title: String,
    /// アプリのメニューの帯になるか。
    pub main: bool,
    /// 項目。
    pub items: Vec<MenuItem>,
}

/// 窓。
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// nib の中の番号。
    pub id: Reference,
    /// クラスの名前。
    pub class: String,
    /// 見出し。
    pub title: String,
    /// `NSWindowStyleMask`。
    pub style: u64,
    /// 中身の位置と大きさ。
    pub content_rect: Rect,
    /// 読み込んだら出すか。
    pub visible: bool,
    /// 中身の部品。
    pub content: View,
}

/// nib が作る物。
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// 窓。
    Window(Window),
    /// メニュー。
    Menu(Menu),
    /// 名前のクラスのオブジェクト。
    Custom {
        /// nib の中の番号。
        id: Reference,
        /// クラスの名前。
        class: String,
    },
}

/// 物と物の結び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    /// `source` の `name` に `destination` を入れる。
    Outlet {
        /// 接続の元。
        source: Reference,
        /// 入れる物。
        destination: Reference,
        /// 持ち先の名前。
        name: String,
    },
    /// `control` を押すと `target` へ `action` を送る。`target` が無ければ最初の応答者へ。
    Action {
        /// 押される物。
        control: Reference,
        /// 送る先。
        target: Option<Reference>,
        /// 送るメッセージ。
        action: String,
    },
}

/// nib の画面。
#[derive(Clone, Debug, PartialEq)]
pub struct Interface {
    /// ファイルの持ち主を表す物の番号と、そのクラスの名前。
    pub owner: Reference,
    /// ファイルの持ち主のクラスの名前。
    pub owner_class: String,
    /// アプリ (`NSApplication`) を表す物の番号。
    pub application: Option<Reference>,
    /// 項目。
    pub items: Vec<Item>,
    /// 接続。
    pub connections: Vec<Connection>,
}
