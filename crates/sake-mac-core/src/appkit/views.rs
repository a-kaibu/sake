//! 窓と部品の状態。番地はゲストのオブジェクトの番地で、文字は UTF-16。
//!
//! 作ったばかりの値は macOS 26 の記録 (`guest/mac/golden/appkit.stdout`)。

use sake_ordered::BTreeMap;

mod combo;
mod controls;
mod operate;
mod outcomes;
mod sheets;
mod tabs;
mod tuning;
mod windows;

pub use combo::{Choice, Combo, Offered};
pub use controls::{Caret, Ink, Look, Sends, Style, Switch, Toggle, Wiring};
pub use outcomes::{Click, Pressed, Refused};
pub use tabs::{Placing, TabItem};
pub use sheets::{Alert, Answer, Attaching, DEFAULT_TITLE, Sheet};
pub use tuning::Tuning;
pub use windows::{Opening, Window};

use super::range::{Bar, Level, Slider};

/// 部品の種類と、種類ごとの持ち物。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 素の `NSView`。
    View,
    /// `NSBox`: 題の付いた組の枠。
    Box {
        /// 題。
        title: Vec<u16>,
        /// 題を読み上げる文字の、画面の木の番号。
        caption: u32,
    },
    /// `NSTabView`。
    Tabs {
        /// 項目。並びの順。
        items: Vec<u64>,
        /// 選んでいる項目。
        selected: Option<u64>,
    },
    /// `NSScrollView`。
    Scroll {
        /// `borderType`。
        border: u64,
    },
    /// `NSComboBox`。
    Combo {
        /// 中身。
        list: Combo,
        /// 押したときに送る相手とセレクタ。
        wiring: Wiring,
    },
    /// `NSTextField`。
    Field {
        /// 中の文字。
        value: Vec<u16>,
        /// 打った文字の入る所。
        caret: Caret,
        /// 打てるか、選べるかと見た目。
        style: Style,
        /// 決めたフォントと文字の色。
        ink: Ink,
    },
    /// 押しボタン。
    Button {
        /// 上の文字。
        title: Vec<u16>,
        /// 押したときに送る相手とセレクタ。
        wiring: Wiring,
        /// `bezelStyle`。
        bezel: u64,
        /// 状態。`stringValue` は状態の数。
        toggle: Toggle,
        /// 見た目。
        look: Look,
    },
    /// `NSSwitch`。
    Switch {
        /// 状態。
        switch: Switch,
        /// 押したときに送る相手とセレクタ。
        wiring: Wiring,
    },
    /// `NSSlider`。
    Slider {
        /// 値と目盛り。
        slider: Slider,
        /// 値を動かしたときに送る相手とセレクタ。
        wiring: Wiring,
    },
    /// `NSProgressIndicator`。
    Bar {
        /// 値。
        bar: Bar,
        /// `startAnimation:` の後で、`stopAnimation:` の前。
        animating: bool,
    },
    /// `NSLevelIndicator`。
    Level {
        /// 形と値。
        level: Level,
    },
}

/// 押したときに送る相手の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target(pub u64);

/// 押したときに送るセレクタの番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action(pub u64);

/// 部品。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// 作った順の番号 (画面の木のハンドル)。
    pub serial: u32,
    /// 種類。
    pub kind: Kind,
    /// `autoresizingMask`。
    pub resizing: u64,
    /// 下の部品 (後に足したものが後ろ)。
    pub subviews: Vec<u64>,
    /// 上の部品。
    pub parent: Option<u64>,
}

/// `makeFirstResponder:` を受ける窓と、入力先にする相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handing {
    /// 窓。
    pub window: u64,
    /// 相手 (nil は 0)。
    pub target: u64,
}

/// 親と子の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Child {
    /// 上の部品。
    pub parent: u64,
    /// 下の部品。
    pub child: u64,
}

/// 窓と部品の全て。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screen {
    /// 番地から部品。
    pub views: BTreeMap<u64, View>,
    /// 番地から窓。
    pub windows: BTreeMap<u64, Window>,
    /// 打った文字を受ける欄。
    pub focus: Option<u64>,
    /// シートの付いた窓と、そのシート。
    pub sheets: BTreeMap<u64, Sheet>,
    /// 番地から `NSTabViewItem`。
    pub tab_items: BTreeMap<u64, TabItem>,
    /// これまでに配った番号。
    given: u32,
}

impl Kind {
    /// 打てない、枠の無い文の欄。
    #[must_use]
    pub fn label(value: Vec<u16>) -> Self {
        Self::Field { value, caret: Caret::End, style: Style::LABEL, ink: Ink::default() }
    }
}

impl Screen {
    /// `at` に、どこにも入っていない部品を置く。
    ///
    /// # 契約
    /// - 後: 下の部品の無い部品 @test(sake-mac-core appkit::views::tests::a_view_moves_to_its_new_parent)
    pub fn place(&mut self, at: u64, kind: Kind) {
        let serial = self.number();
        let mut kind = kind;
        if let Kind::Box { caption, .. } = &mut kind {
            *caption = self.number();
        }
        self.views.insert(at, View { serial, kind, resizing: 0, subviews: Vec::new(), parent: None });
    }

    /// 次の番号。
    const fn number(&mut self) -> u32 {
        self.given = self.given.wrapping_add(1);
        self.given
    }

    /// 欄 `at` を入力先にする。
    fn focus_field(&mut self, at: u64) {
        self.focus = Some(at);
        if let Some(Kind::Field { value, caret, .. }) = self.views.get_mut(&at).map(|view| &mut view.kind) {
            *caret = Caret::after_setting(value);
        }
    }

    /// 欄 `at` に、アプリが `setStringValue:` で `units` を入れる。欄でなければ `false`。
    ///
    /// # 契約
    /// - 後: 打っている欄は全体が選ばれる @test(sake-mac-core appkit::views::tests::a_first_responder_selects_the_whole_field)
    pub fn assign(&mut self, at: u64, units: Vec<u16>) -> bool {
        // (選ぶ欄は、入れた文字で選んでいる項目が変わらない)
        if let Some(Kind::Combo { list, .. }) = self.views.get_mut(&at).map(|view| &mut view.kind) {
            list.value = units;
            return true;
        }
        let editing = self.focus == Some(at);
        let Some(Kind::Field { value, caret, .. }) = self.views.get_mut(&at).map(|view| &mut view.kind) else { return false };
        *caret = if editing { Caret::All } else { Caret::after_setting(&units) };
        *value = units;
        true
    }

    /// 窓 `window` の `makeFirstResponder:`。`target` は打てる欄、ラベル、素の部品、窓そのもの、nil (0)。
    ///
    /// 打てる欄は全体が選ばれて入力先になり、ほかは入力先が無くなる。
    ///
    /// # 契約
    /// - 拒む: 測っていない相手と、ほかの窓が入力先を持つ形は `false`
    /// - 後: 打てる欄は入力先で、全体が選ばれる @test(sake-mac-core appkit::views::tests::a_first_responder_selects_the_whole_field)
    pub fn respond(&mut self, handing: Handing) -> bool {
        let Handing { window, target } = handing;
        let Some(content) = self.windows.get(&window).map(|window| window.content) else { return false };
        if self.focus.is_some_and(|focused| !self.holds(content, focused)) {
            return false;
        }
        if target == 0 || target == window {
            self.focus = None;
            return true;
        }
        if !self.holds(content, target) {
            return false;
        }
        match self.views.get_mut(&target).map(|view| &mut view.kind) {
            Some(Kind::Field { caret, style, .. }) if style.editable => {
                *caret = Caret::All;
                self.focus = Some(target);
                true
            }
            Some(Kind::Field { style, .. }) if !style.selectable() => {
                self.focus = None;
                true
            }
            Some(Kind::View) => {
                self.focus = None;
                true
            }
            Some(Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Level { .. }) | None => false,
        }
    }

    /// `ancestor` が `view` 自身かその上か。
    fn holds(&self, ancestor: u64, view: u64) -> bool {
        let mut at = Some(view);
        // (上をたどる回数は部品の数まで)
        for _ in 0..=self.views.len() {
            match at {
                Some(found) if found == ancestor => return true,
                Some(found) => at = self.views.get(&found).and_then(|view| view.parent),
                None => return false,
            }
        }
        false
    }

    /// `pair.child` を `pair.parent` の下の一番後ろに移す。部品でないものと、自分の下に自分を入れる形は `false`。
    ///
    /// # 契約
    /// - 後: 前の親からは外れ、新しい親の一番後ろにある @test(sake-mac-core appkit::views::tests::a_view_moves_to_its_new_parent)
    pub fn add(&mut self, pair: Child) -> bool {
        let Child { parent, child } = pair;
        if !self.views.contains_key(&parent) || !self.views.contains_key(&child) || self.holds(child, parent) {
            return false;
        }
        let before = self.views.get(&child).and_then(|view| view.parent);
        if let Some(old) = before.and_then(|before| self.views.get_mut(&before)) {
            old.subviews.retain(|at| *at != child);
        }
        if let Some(view) = self.views.get_mut(&child) {
            view.parent = Some(parent);
        }
        if let Some(view) = self.views.get_mut(&parent) {
            view.subviews.push(child);
        }
        true
    }
}

#[cfg(test)]
mod tests;
