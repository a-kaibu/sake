//! 部品の種類。

use super::{Caret, Combo, Ink, Look, Style, Switch, Toggle, Wiring};
use crate::appkit::range::{Bar, Level, Slider};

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
    /// `NSImageView`。画像は持たない (束のリソースが無く `imageNamed:` は nil)。
    Image {
        /// `imageFrameStyle`。
        frame: u64,
    },
    /// `NSTabView`。
    Tabs {
        /// 項目。並びの順。
        items: Vec<u64>,
        /// 選んでいる項目。
        selected: Option<u64>,
        /// `tabPosition` (1 は上、2 は下)。
        position: u64,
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
    /// `NSTextView`: 打てて選べる、書式のある文章の欄。
    Text {
        /// 中の文字。
        value: Vec<u16>,
        /// `drawsBackground`。
        background: bool,
    },
    /// `NSLevelIndicator`。
    Level {
        /// 形と値。
        level: Level,
    },
}
