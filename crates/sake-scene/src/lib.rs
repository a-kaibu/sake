//! 画面の木。
//!
//! 画面の部品 ([`Element`]) を、役割 ([`Kind`])・名前・状態・操作できるか ([`Reach`]) を持つ値の木 ([`Scene`]) にする。
//! 互換層はウィンドウの状態から [`Element`] を作り、エージェントは木を文字で読んで ([`Scene`] の `Display`)、部品を
//! 名指しで探す ([`Scene::find`])。この crate は値を受けて値を返すだけで、ゲストもホストも知らない。
//!
//! 操作できる部品は、押す点を持つ [`Reach::At`] だけである。隠れた点や使えない部品を押す呼び出しは、点が無いので書けない。

pub mod keys;
mod menu;
mod select;
mod show;
mod text;

pub use self::menu::{MenuMiss, MenuStep, Ring};
pub use self::select::{Miss, Selector, Unreadable};
pub use self::text::Text;

/// 画面の座標の点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    /// 横。
    pub x: i32,
    /// 縦。
    pub y: i32,
}

/// 部品のハンドル。一つの実行の中で、部品がある間は変わらない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Id(pub u32);

/// 部品を押せるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// この点を押せば、この部品が受ける。
    At(Point),
    /// 点を持たず、部品を名指して操作する (アクセシビリティの操作)。
    Press,
    /// 別のウィンドウが上に重なっている。
    Covered,
    /// 押す点が画面の外にある。
    OffScreen,
    /// 部品か、その親が使えない (WS_DISABLED)。
    Disabled,
    /// 押しても受ける部品でない (文字や枠)、または押した結果を扱えない部品。
    Inert,
}

/// チェックボックスの印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// 無い。
    Off,
    /// ある。
    On,
    /// どちらとも言えない (混在)。
    Mixed,
}

/// 部品の役割。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 最上位のウィンドウ。
    Window,
    /// ウィンドウの中の、アプリが自分で描く部分。
    Pane,
    /// ダイアログ。
    Dialog,
    /// 押しボタン。
    Button {
        /// Enter で押される既定のボタンか。
        default: bool,
    },
    /// チェックボックス。
    CheckBox {
        /// 印の状態。
        check: Check,
    },
    /// ラジオボタン。
    RadioButton {
        /// 印の状態。
        check: Check,
    },
    /// オンオフのスイッチ。
    Switch {
        /// 印。
        check: Check,
    },
    /// 組の枠。
    Group,
    /// 文字。
    Label,
    /// ウィンドウに GDI で直接描いた文字 (部品でないので、ハンドルは描いたウィンドウのもの)。
    Drawn,
    /// 入力欄。
    Edit {
        /// 中身。伏せ字の欄 (ES_PASSWORD) は `None`。
        value: Option<Text>,
    },
    /// 選ぶ欄。
    ComboBox {
        /// 選んでいる文字。
        value: Text,
    },
    /// 一覧。中の項目は [`Kind::ListItem`]。
    ListBox,
    /// 一覧か、選ぶ欄の一覧の項目。
    ListItem {
        /// 選んでいる項目か。
        selected: bool,
    },
    /// タブの帯。中の見出しは [`Kind::TabItem`]。
    Tab,
    /// タブの見出し。
    TabItem {
        /// 選んでいる見出しか。
        selected: bool,
    },
    /// 進み具合の棒。
    Progress {
        /// 範囲の下端。
        low: Text,
        /// 範囲の上端。
        high: Text,
        /// 位置。どこまで進んだか分からない棒は `None`。
        position: Option<Text>,
    },
    /// つまみを動かして値を選ぶ棒。
    Slider {
        /// 値。
        value: Text,
        /// 範囲の下端。
        low: Text,
        /// 範囲の上端。
        high: Text,
    },
    /// 絵の欄。
    Image,
    /// 線や枠の飾り。
    Line,
    /// 動画を映す所。
    Video,
    /// 開いたポップアップメニュー。画面には絵を描いていない (中の項目は押せる)。
    UndrawnMenu,
    /// 開いたポップアップメニューの項目。
    MenuItem {
        /// 印があるか。
        checked: bool,
        /// 下の一覧を開くか。
        submenu: bool,
        /// 選んでいる (反転して見える) 項目か。
        selected: bool,
    },
    /// 中身を読み取れない部品。値は部品の種類の名前。
    Opaque(&'static str),
}

impl Kind {
    /// 文字にするときと、名指すときの役割の名前。
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Kind::Window => "window",
            Kind::Pane => "pane",
            Kind::Dialog => "dialog",
            Kind::Button { .. } => "button",
            Kind::CheckBox { .. } => "checkbox",
            Kind::RadioButton { .. } => "radio",
            Kind::Switch { .. } => "switch",
            Kind::Group => "group",
            Kind::Label => "text",
            Kind::Drawn => "drawn",
            Kind::Edit { .. } => "edit",
            Kind::ComboBox { .. } => "combobox",
            Kind::ListBox => "listbox",
            Kind::ListItem { .. } => "listitem",
            Kind::Tab => "tabcontrol",
            Kind::TabItem { .. } => "tab",
            Kind::Progress { .. } => "progressbar",
            Kind::Slider { .. } => "slider",
            Kind::Image => "image",
            Kind::Line => "line",
            Kind::Video => "video",
            Kind::UndrawnMenu => "undrawn-menu",
            Kind::MenuItem { .. } => "menuitem",
            Kind::Opaque(name) => name,
        }
    }

    /// 自分の文字を持たず、直前の文字の部品が名前になる役割か (UI Automation と同じ)。
    const fn labelled(&self) -> bool {
        matches!(self, Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::ListBox | Kind::Progress { .. } | Kind::Slider { .. })
    }
}

/// メニューの項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    /// 区切りの線。
    Separator,
    /// 選べる項目か、下の一覧を開く項目。
    Item {
        /// 名前。
        name: Text,
        /// 名前の後に書かれたキー (`Ctrl+S` など)。
        shortcut: Option<Text>,
        /// 番号。Windows は WM_COMMAND の番号 (下の一覧を開く項目は `None`)、AppKit は名指して押すための項目の番号。
        command: Option<u32>,
        /// 印があるか。
        checked: bool,
        /// 灰色で選べないか。
        disabled: bool,
        /// 下の一覧。
        items: Vec<MenuEntry>,
    },
}

/// ウィンドウのメニューの行の項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarEntry {
    /// 項目と、その下の一覧。
    pub entry: MenuEntry,
    /// 行の項目を押せるか。
    pub reach: Reach,
}

/// 画面の部品一つと、その中の部品。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    /// ハンドル。
    pub id: Id,
    /// 役割。
    pub kind: Kind,
    /// 名前 (題名やボタンの文字)。
    pub name: Text,
    /// 押せるか。
    pub reach: Reach,
    /// キーボードの入力を受けるか。
    pub focused: bool,
    /// ウィンドウのメニューの行。
    pub menu: Vec<BarEntry>,
    /// 中の部品 (ウィンドウを作った順)。
    pub children: Vec<Element>,
}

impl Element {
    /// 値 (値を持つ欄はその中身、他は名前)。
    #[must_use]
    pub const fn value(&self) -> &Text {
        if let Kind::Edit { value: Some(value) } | Kind::ComboBox { value } | Kind::Slider { value, .. } = &self.kind { value } else { &self.name }
    }
}

/// 画面の木。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scene {
    /// 見える最上位のウィンドウ (前のものから)。
    pub windows: Vec<Element>,
}

impl Scene {
    /// 見える最上位のウィンドウ `windows` の木。文字を持たない入力欄などは、直前の文字の部品の名前を持つ。
    #[must_use]
    pub fn new(mut windows: Vec<Element>) -> Scene {
        for window in &mut windows {
            name_by_labels(window);
        }
        Scene { windows }
    }

    /// 全ての部品を、親を子より先に、前から並べる。
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        let mut rest: Vec<&Element> = self.windows.iter().rev().collect();
        core::iter::from_fn(move || {
            let element = rest.pop()?;
            rest.extend(element.children.iter().rev());
            Some(element)
        })
    }
}

/// `parent` の子孫の、文字を持たない欄の名前を、直前の兄弟の文字にする。
fn name_by_labels(parent: &mut Element) {
    let mut label: Option<Text> = None;
    for child in &mut parent.children {
        if child.kind.labelled()
            && child.name.is_empty()
            && let Some(label) = label.take()
        {
            child.name = label;
        }
        label = matches!(child.kind, Kind::Label).then(|| child.name.clone());
        name_by_labels(child);
    }
}

#[cfg(test)]
mod tests;
