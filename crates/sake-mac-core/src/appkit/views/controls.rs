//! 部品の持ち物の値: ボタンの状態と見た目、欄の形と色、送る相手、カーソル。

use sake_num::{Absent, OrAbsent as _};
use sake_scene::Check;

use super::{Action, Target};

/// ボタンの状態。混在は、許したボタンだけが持つ。
///
/// 移り変わりは macOS 26 の記録 (`guest/mac/golden/state.stdout`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    /// 混在を許さないボタンの、印の有無。
    Two(bool),
    /// `allowsMixedState` のボタン。
    Three(Check),
}

impl Toggle {
    /// `state` の値: 0、1、混在の -1。
    ///
    /// # 契約
    /// - 後: macOS と同じ値 @test(sake-mac-core appkit::views::tests::a_toggle_moves_as_on_macos)
    #[must_use]
    pub const fn value(self) -> i64 {
        match self {
            Self::Two(false) | Self::Three(Check::Off) => 0,
            Self::Two(true) | Self::Three(Check::On) => 1,
            Self::Three(Check::Mixed) => -1,
        }
    }

    /// `setState:` の後。
    ///
    /// # 契約
    /// - 後: 混在を許すなら符号、許さないなら 0 かどうか @test(sake-mac-core appkit::views::tests::a_toggle_moves_as_on_macos)
    #[must_use]
    pub const fn set(self, value: i64) -> Self {
        match self {
            Self::Two(_) => Self::Two(value != 0),
            Self::Three(_) => Self::Three(match value.signum() {
                0 => Check::Off,
                1 => Check::On,
                _ => Check::Mixed,
            }),
        }
    }

    /// 押した後。混在を許すと、無し・混在・有りの順に回る。
    ///
    /// # 契約
    /// - 後: macOS と同じ順 @test(sake-mac-core appkit::views::tests::a_toggle_moves_as_on_macos)
    #[must_use]
    pub const fn clicked(self) -> Self {
        match self {
            Self::Two(on) => Self::Two(!on),
            Self::Three(Check::Off) => Self::Three(Check::Mixed),
            Self::Three(Check::Mixed) => Self::Three(Check::On),
            Self::Three(Check::On) => Self::Three(Check::Off),
        }
    }

    /// `setAllowsMixedState:` の後。許すのをやめると、混在は有りになる。
    ///
    /// # 契約
    /// - 後: 許すかは `allowed` で、0 かどうかは変わらない @test(sake-mac-core appkit::views::tests::a_toggle_moves_as_on_macos)
    #[must_use]
    pub const fn with_mixed(self, allowed: bool) -> Self {
        let value = self.value();
        if allowed { Self::Three(Check::Off).set(value) } else { Self::Two(value != 0) }
    }
}

/// `NSSwitch` の状態。最後に `setState:` した数を覚える (作ったばかりは無い)。
///
/// 移り変わりは macOS 26 の記録 (`guest/mac/golden/appkit-switch.stdout`)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switch(pub Option<i64>);

impl Switch {
    /// `state`: 0 は 0、-1 は混在の -1、ほかは 1。
    ///
    /// # 契約
    /// - 後: macOS と同じ値 @test(sake-mac-core appkit::views::tests::a_switch_keeps_the_number_it_was_given)
    #[must_use]
    pub const fn state(self) -> i64 {
        match self.0 {
            None | Some(0) => 0,
            Some(-1) => -1,
            Some(_) => 1,
        }
    }

    /// `stringValue`: 覚えた数。作ったばかりは空。
    ///
    /// # 契約
    /// - 後: 覚えた数の十進 @test(sake-mac-core appkit::views::tests::a_switch_keeps_the_number_it_was_given)
    #[must_use]
    pub fn written(self) -> Vec<u16> {
        self.0.map(|value| value.to_string().encode_utf16().collect()).absent_default(Absent::Omitted)
    }

    /// 押した後。混在を押す形は測っていないので `None`。
    ///
    /// # 契約
    /// - 後: 0 と 1 が入れ替わる @test(sake-mac-core appkit::views::tests::a_switch_keeps_the_number_it_was_given)
    #[must_use]
    pub const fn clicked(self) -> Option<Self> {
        match self.state() {
            0 => Some(Self(Some(1))),
            1 => Some(Self(Some(0))),
            _ => None,
        }
    }
}

/// ボタンの見た目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// 押しボタン。
    Push,
    /// 状態を持つ押しボタン (`NSButtonTypePushOnPushOff`・`Toggle`・`OnOff`)。アクセシビリティではチェックボックス。
    Toggle,
    /// チェックボックス (`NSButtonTypeSwitch`)。
    CheckBox,
    /// ラジオボタン (`NSButtonTypeRadio`)。押すと印が付き、もう一度押しても消えない。
    Radio,
}

/// `NSTextField` の真偽の持ち物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// 打てる。
    pub editable: bool,
    /// 最後に `setSelectable:` で決めた値。
    pub kept: bool,
    /// 縁がある。
    pub bezeled: bool,
    /// 地を塗る。
    pub background: bool,
}

impl Style {
    /// `initWithFrame:` で作った欄。
    pub const FIELD: Self = Self { editable: true, kept: false, bezeled: true, background: true };
    /// `labelWithString:` で作った欄。
    pub const LABEL: Self = Self { editable: false, kept: false, bezeled: false, background: false };

    /// 選べるか。打てる欄は必ず選べる。
    ///
    /// # 契約
    /// - 後: macOS と同じ移り変わり (`guest/mac/golden/applications.stdout`) @test(sake-mac-core appkit::views::tests::selectable_follows_the_setters)
    #[must_use]
    pub const fn selectable(self) -> bool {
        self.editable || self.kept
    }

    /// `setSelectable:`。選べなくすると打てなくもなる。
    ///
    /// # 契約
    /// - 後: 選べるのは `on` のとき @test(sake-mac-core appkit::views::tests::selectable_follows_the_setters)
    #[must_use]
    pub const fn with_selectable(self, on: bool) -> Self {
        Self { editable: self.editable && on, kept: on, ..self }
    }
}

/// 欄に決めたフォントと文字の色のオブジェクト。`None` は作ったときのもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ink {
    /// `setFont:`。
    pub font: Option<u64>,
    /// `setTextColor:`。
    pub color: Option<u64>,
}

/// ボタンに設定した相手とセレクタ。0 は設定していない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wiring {
    /// `target`。
    pub target: u64,
    /// `action`。
    pub action: u64,
}

/// 押したボタンが送るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sends {
    /// セレクタが無いので何も送らない。
    Nothing,
    /// 相手が無いので応答の連なりを辿る。
    Chain,
    /// 相手にセレクタを送る。
    To(Target, Action),
}

impl Wiring {
    /// 押したときに送るもの。
    ///
    /// # 契約
    /// - 後: セレクタが無ければ `Nothing`、相手が無ければ `Chain` @test(sake-mac-core appkit::views::tests::wiring_decides_what_a_button_sends)
    #[must_use]
    pub const fn sends(self) -> Sends {
        match self {
            Self { action: 0, .. } => Sends::Nothing,
            Self { target: 0, .. } => Sends::Chain,
            Self { target, action } => Sends::To(Target(target), Action(action)),
        }
    }
}

/// 欄に打った文字の入る所。
///
/// macOS で測ったのは、空の欄と、打った文字の後ろに続けて打つ形 (`guest/mac/golden/events.stdout`) と、
/// `makeFirstResponder:` や打っている間の `setStringValue:` で全体が選ばれる形 (`guest/mac/golden/appkit-focus.stdout`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caret {
    /// 文字の終わり。
    End,
    /// 全体が選ばれていて、打つと置き換わる。
    All,
    /// アプリが文字を入れた後など、測っていない所。
    Unknown,
}

impl Caret {
    /// 中身が `value` の欄に、アプリが文字を入れたか、入力先が移ったときの所。
    #[must_use]
    pub const fn after_setting(value: &[u16]) -> Self {
        if value.is_empty() { Self::End } else { Self::Unknown }
    }
}
