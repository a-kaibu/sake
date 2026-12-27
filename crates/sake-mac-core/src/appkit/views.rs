//! 窓と部品の状態。番地はゲストのオブジェクトの番地で、文字は UTF-16。
//!
//! 作ったばかりの値は macOS 26 の記録 (`guest/mac/golden/appkit.stdout`)。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_scene::Check;

use super::range::{Amount, Bar, Ends, Level, LevelStyle, Slider};

/// 部品の種類と、種類ごとの持ち物。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 素の `NSView`。
    View,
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

/// 範囲を持つ部品の持ち物を変える操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tuning {
    /// `setDoubleValue:`
    Value(Amount),
    /// `setMinValue:`
    Low(Amount),
    /// `setMaxValue:`
    High(Amount),
    /// `setNumberOfTickMarks:`
    Ticks(u32),
    /// `setAllowsTickMarkValuesOnly:`
    OnlyTicks(bool),
    /// `setIndeterminate:`
    Indeterminate(bool),
    /// `setLevelIndicatorStyle:`
    Style(LevelStyle),
    /// `incrementBy:`
    Increment(Amount),
    /// `startAnimation:` と `stopAnimation:`
    Animate(bool),
}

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

/// ボタンを押した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// ボタンでない。
    NotButton,
    /// 混在のスイッチ。押した後は測っていない。
    Mixed,
    /// 押せて、これを送る。
    Sends(Sends),
}

/// 名指しで押した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// ボタンの動作を送る。
    Send {
        /// 相手。
        target: Target,
        /// セレクタ。
        action: Action,
        /// 押したボタンの番地。
        sender: u64,
    },
    /// 相手の無い動作を、応答の連なりの受けるものに送る。
    Chain {
        /// セレクタ。
        action: Action,
        /// 操作した部品の番地。
        sender: u64,
    },
    /// 欄が入力先になった。
    Focused,
    /// 動作の無いボタンで、何も起きない。
    Nothing,
}

impl Pressed {
    /// 部品 `sender` が `wiring` で送るもの。
    const fn from_sends(sends: Sends, wiring: Wiring, sender: u64) -> Self {
        match sends {
            Sends::To(target, action) => Self::Send { target, action, sender },
            Sends::Chain => Self::Chain { action: Action(wiring.action), sender },
            Sends::Nothing => Self::Nothing,
        }
    }
}

/// 操作できない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// その番号の部品が無いか、押せる部品でない。
    NotPressable,
    /// 入力先の欄が無い。
    NoFocus,
    /// 打った文字の入る所を測っていない。
    Caret,
    /// 混在のスイッチを押す形は測っていない。
    Mixed,
    /// 中身を置き換えられる欄でない。
    NotEditable,
    /// スライダーの値が数でない。
    NotNumber,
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

/// 窓。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    /// 作った順の番号 (画面の木のハンドル)。
    pub serial: u32,
    /// 前に出した順 (大きいほど前)。
    pub raised: u32,
    /// 中身の部品。
    pub content: u64,
    /// 題。
    pub title: Vec<u16>,
    /// 画面に出ているか。
    pub visible: bool,
    /// 閉じるボタンがある (`styleMask` の `NSWindowStyleMaskClosable`)。
    pub closable: bool,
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

/// 開く窓と、その中身の部品の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// 窓。
    pub window: u64,
    /// 中身の部品。
    pub content: u64,
    /// `styleMask`。
    pub style: u64,
}

/// `NSWindowStyleMaskClosable`。
const CLOSABLE: u64 = 2;

/// 窓と部品の全て。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screen {
    /// 番地から部品。
    pub views: BTreeMap<u64, View>,
    /// 番地から窓。
    pub windows: BTreeMap<u64, Window>,
    /// 打った文字を受ける欄。
    pub focus: Option<u64>,
    /// これまでに配った番号。
    given: u32,
}

impl Screen {
    /// `at` に、どこにも入っていない部品を置く。
    ///
    /// # 契約
    /// - 後: 下の部品の無い部品 @test(sake-mac-core appkit::views::tests::a_view_moves_to_its_new_parent)
    pub fn place(&mut self, at: u64, kind: Kind) {
        let serial = self.number();
        self.views.insert(at, View { serial, kind, resizing: 0, subviews: Vec::new(), parent: None });
    }

    /// 次の番号。
    const fn number(&mut self) -> u32 {
        self.given = self.given.wrapping_add(1);
        self.given
    }

    /// 中身の部品を持つ、題の無い出ていない窓を置く。
    ///
    /// # 契約
    /// - 後: 題は空で、出ていない @test(sake-mac-core appkit::views::tests::only_the_last_window_closing_counts)
    pub fn open(&mut self, opening: Opening) {
        let Opening { window, content, style } = opening;
        self.place(content, Kind::View);
        let serial = self.number();
        self.windows.insert(window, Window { serial, raised: 0, content, title: Vec::new(), visible: false, closable: style & CLOSABLE != 0 });
    }

    /// 窓 `at` を出して前に置く。入力先は変えない (`setIsVisible:`)。
    ///
    /// # 契約
    /// - 後: 出ていて一番前 @test(sake-mac-core appkit::views::tests::showing_a_window_does_not_take_the_keys)
    pub fn show(&mut self, at: u64) {
        let raised = self.number();
        if let Some(window) = self.windows.get_mut(&at) {
            (window.visible, window.raised) = (true, raised);
        }
    }

    /// 窓 `at` を前に出す。入力先が無く、窓の中の欄が一つなら、それが入力先になる (欄が複数の窓の順は測っていない)。
    ///
    /// # 契約
    /// - 後: 出ていて一番前。欄が一つの窓は、それが入力先 @test(sake-mac-core appkit::views::tests::typing_goes_to_the_only_field)
    pub fn order_front(&mut self, at: u64) {
        self.show(at);
        let Some(content) = self.windows.get(&at).map(|window| window.content) else { return };
        if self.focus.is_none() {
            let fields: Vec<u64> = self.views.keys().copied().filter(|view| matches!(self.views.get(view).map(|view| &view.kind), Some(Kind::Field { style: Style { editable: true, .. }, .. })) && self.holds(content, *view)).collect();
            if let &[field] = fields.as_slice() {
                self.focus_field(field);
            }
        }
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
            Some(Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Level { .. }) | None => false,
        }
    }

    /// `at` のボタンを押す (`performClick:`)。ラジオボタンは印が付き、同じ組のほかが消える。
    ///
    /// # 契約
    /// - 後: ボタンなら送るもの @test(sake-mac-core appkit::views::tests::a_radio_button_turns_off_its_group)
    pub fn click(&mut self, at: u64) -> Click {
        if let Some(Kind::Switch { switch, wiring }) = self.views.get_mut(&at).map(|view| &mut view.kind) {
            let Some(next) = switch.clicked() else { return Click::Mixed };
            *switch = next;
            return Click::Sends(wiring.sends());
        }
        let Some((look, toggle, wiring)) = self.button(at) else { return Click::NotButton };
        let next = if look == Look::Radio { toggle.set(1) } else { toggle.clicked() };
        self.turn(at, next);
        Click::Sends(wiring.sends())
    }

    /// `at` のボタンの `setState:`。ボタンでなければ `false`。
    ///
    /// # 契約
    /// - 後: 印の付いたラジオボタンは、同じ組のほかを消す @test(sake-mac-core appkit::views::tests::a_radio_button_turns_off_its_group)
    pub fn set_state(&mut self, at: u64, value: i64) -> bool {
        if let Some(Kind::Switch { switch, .. }) = self.views.get_mut(&at).map(|view| &mut view.kind) {
            *switch = Switch(Some(value));
            return true;
        }
        let Some((_, toggle, _)) = self.button(at) else { return false };
        self.turn(at, toggle.set(value));
        true
    }

    /// `at` のボタンの `setAllowsMixedState:`。組に印の残るラジオボタンが混在をやめて印が付く形は測っていないので `false`。
    ///
    /// # 契約
    /// - 拒む: ボタンでないものと、測っていない形は `false` @test(sake-mac-core appkit::views::tests::a_radio_button_turns_off_its_group)
    pub fn allow_mixed(&mut self, at: u64, allowed: bool) -> bool {
        let Some((look, toggle, _)) = self.button(at) else { return false };
        let next = toggle.with_mixed(allowed);
        let turned_on = look == Look::Radio && toggle.value() != 1 && next.value() == 1;
        let others = self.group(at).into_iter().any(|other| self.button(other).is_some_and(|(_, toggle, _)| toggle.value() != 0));
        if turned_on && others {
            return false;
        }
        self.turn(at, next);
        true
    }

    /// `at` のボタンの `setButtonType:`。ラジオボタンをほかの種類にした後の組は測っていないので `false`。
    ///
    /// # 契約
    /// - 拒む: ボタンでないものと、ラジオボタンをほかの種類にするのは `false` @test(sake-mac-core appkit::views::tests::a_radio_button_turns_off_its_group)
    pub fn restyle(&mut self, at: u64, next: Look) -> bool {
        match self.views.get_mut(&at).map(|view| &mut view.kind) {
            Some(Kind::Button { look, .. }) if *look != Look::Radio || next == Look::Radio => {
                *look = next;
                true
            }
            Some(Kind::Button { .. } | Kind::View | Kind::Field { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Level { .. }) | None => false,
        }
    }

    /// `at` のスライダーか進み具合の棒を変える。その部品に無い操作と、測っていない値は `false`。
    ///
    /// # 契約
    /// - 拒む: スライダーでも棒でもない部品 @test(sake-mac-core appkit::views::tests::a_range_is_tuned_by_its_own_setters)
    /// - 後: 値の決まりは [`Slider`] と [`Bar`] @test(sake-mac-core appkit::views::tests::a_range_is_tuned_by_its_own_setters)
    pub fn tune(&mut self, at: u64, tuning: Tuning) -> bool {
        match self.views.get_mut(&at).map(|view| &mut view.kind) {
            Some(Kind::Slider { slider, .. }) => {
                let next = match tuning {
                    Tuning::Value(value) => slider.set(value),
                    Tuning::Low(low) => slider.with_ends(Ends { low, ..slider.ends() }),
                    Tuning::High(high) => slider.with_ends(Ends { high, ..slider.ends() }),
                    Tuning::Ticks(ticks) => slider.with_ticks(ticks),
                    Tuning::OnlyTicks(only) => slider.with_only_ticks(only),
                    Tuning::Indeterminate(_) | Tuning::Style(_) | Tuning::Increment(_) | Tuning::Animate(_) => None,
                };
                next.map(|next| *slider = next).is_some()
            }
            Some(Kind::Bar { bar, animating }) => match tuning {
                Tuning::Value(value) => bar.set(value).map(|next| *bar = next).is_some(),
                Tuning::Increment(by) => bar.increment(by).map(|next| *bar = next).is_some(),
                Tuning::Low(low) => {
                    *bar = bar.with_ends(Ends { low, ..bar.ends() });
                    true
                }
                Tuning::High(high) => {
                    *bar = bar.with_ends(Ends { high, ..bar.ends() });
                    true
                }
                Tuning::Indeterminate(indeterminate) => {
                    bar.indeterminate = indeterminate;
                    true
                }
                Tuning::Animate(on) => {
                    *animating = on;
                    true
                }
                Tuning::Ticks(_) | Tuning::OnlyTicks(_) | Tuning::Style(_) => false,
            },
            Some(Kind::Level { level }) => match tuning {
                Tuning::Value(value) => {
                    level.value = value;
                    true
                }
                Tuning::Low(low) => {
                    level.ends.low = low;
                    true
                }
                Tuning::High(high) => {
                    level.ends.high = high;
                    true
                }
                Tuning::Style(style) => {
                    level.style = style;
                    true
                }
                Tuning::Ticks(_) | Tuning::OnlyTicks(_) | Tuning::Indeterminate(_) | Tuning::Increment(_) | Tuning::Animate(_) => false,
            },
            Some(Kind::View | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. }) | None => false,
        }
    }

    /// ボタン `at` の見た目と状態と配線。
    fn button(&self, at: u64) -> Option<(Look, Toggle, Wiring)> {
        match self.views.get(&at).map(|view| &view.kind) {
            Some(Kind::Button { look, toggle, wiring, .. }) => Some((*look, *toggle, *wiring)),
            Some(Kind::View | Kind::Field { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Level { .. }) | None => None,
        }
    }

    /// `at` の組のほか: 同じ上の部品の下の、同じ動作のラジオボタン。動作の無いボタンは組にならない。
    fn group(&self, at: u64) -> Vec<u64> {
        let action = |found: u64| self.button(found).filter(|(look, _, wiring)| *look == Look::Radio && wiring.action != 0).map(|(_, _, wiring)| wiring.action);
        let Some(own) = action(at) else { return Vec::new() };
        let parent = self.views.get(&at).and_then(|view| view.parent).and_then(|parent| self.views.get(&parent));
        parent.map(|parent| parent.subviews.iter().copied().filter(|&other| other != at && action(other) == Some(own)).collect()).absent_default(Absent::NotFound)
    }

    /// ボタン `at` を `next` にする。ラジオボタンに印が付いたときは、組のほかを消す。
    fn turn(&mut self, at: u64, next: Toggle) {
        let Some((look, last, _)) = self.button(at) else { return };
        let others = if look == Look::Radio && last.value() != 1 && next.value() == 1 { self.group(at) } else { Vec::new() };
        for (found, value) in others.into_iter().map(|other| (other, Some(0))).chain([(at, None)]) {
            if let Some(Kind::Button { toggle, .. }) = self.views.get_mut(&found).map(|view| &mut view.kind) {
                *toggle = match value {
                    Some(value) => toggle.set(value),
                    None => next,
                };
            }
        }
    }

    /// 番号 `serial` の部品を名指しで押す。
    ///
    /// # 契約
    /// - 拒む: 無い番号と、押せる部品でないものは `NotPressable`
    /// - 後: ボタンは送る動作を返し、欄は入力先になる @test(sake-mac-core appkit::views::tests::typing_goes_to_the_only_field)
    pub fn press(&mut self, serial: u32) -> Result<Pressed, Refused> {
        let found = self.views.keys().copied().find(|at| self.views.get(at).is_some_and(|view| view.serial == serial));
        let at = found.ok_or(Refused::NotPressable)?;
        match self.click(at) {
            Click::Sends(sends) => return Ok(Pressed::from_sends(sends, self.wiring(at), at)),
            Click::Mixed => return Err(Refused::Mixed),
            Click::NotButton => {}
        }
        match self.views.get(&at).map(|view| &view.kind) {
            Some(Kind::Field { style: Style { editable: true, .. }, .. }) => {
                // (入力先の欄をもう一度押しても、打った所は変わらない)
                if self.focus != Some(at) {
                    self.focus_field(at);
                }
                Ok(Pressed::Focused)
            }
            Some(Kind::View | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Level { .. }) | None => Err(Refused::NotPressable),
        }
    }

    /// `at` の部品の配線。
    fn wiring(&self, at: u64) -> Wiring {
        match self.views.get(&at).map(|view| &view.kind) {
            Some(Kind::Button { wiring, .. } | Kind::Switch { wiring, .. } | Kind::Slider { wiring, .. }) => *wiring,
            Some(Kind::View | Kind::Field { .. } | Kind::Bar { .. } | Kind::Level { .. }) | None => Wiring::default(),
        }
    }

    /// `sender` を操作したときの応答の連なりの、部品と窓の所: 窓の入力先 (無ければ窓) から上の部品を辿り、窓で終わる。
    /// 操作した窓はキーウィンドウになる。
    ///
    /// # 契約
    /// - 後: macOS の記録 (`guest/mac/golden/appkit-chain.stdout`) と同じ順 @test(sake-mac-core appkit::views::tests::an_action_without_a_target_starts_at_the_first_responder)
    #[must_use]
    pub fn chain(&self, sender: u64) -> Vec<u64> {
        let Some((&window, content)) = self.windows.iter().find(|(_, window)| self.holds(window.content, sender)).map(|(at, window)| (at, window.content)) else { return Vec::new() };
        let mut chain = Vec::new();
        let mut at = self.focus.filter(|focus| self.holds(content, *focus));
        // (上をたどる回数は部品の数まで)
        for _ in 0..=self.views.len() {
            let Some(found) = at else { break };
            chain.push(found);
            at = self.views.get(&found).and_then(|view| view.parent);
        }
        chain.push(window);
        chain
    }

    /// 番号 `serial` の欄の中身を `units` にする (アクセシビリティの値の設定)。
    ///
    /// # 契約
    /// - 拒む: 無い番号と、欄でもスライダーでもない部品は `NotEditable`。スライダーに数でない文字は `NotNumber`
    /// - 後: 欄の中身は `units`。打った文字の入る所は、アプリが文字を入れたときと同じ @test(sake-mac-core appkit::views::tests::setting_replaces_the_value)
    /// - 後: スライダーは値を範囲に入れて、動作を送る @test(sake-mac-core appkit::views::tests::setting_a_slider_sends_its_action)
    pub fn put(&mut self, serial: u32, units: &[u16]) -> Result<Pressed, Refused> {
        let found = self.views.keys().copied().find(|at| self.views.get(at).is_some_and(|view| view.serial == serial));
        let at = found.ok_or(Refused::NotEditable)?;
        let view = self.views.get_mut(&at).ok_or(Refused::NotEditable)?;
        match &mut view.kind {
            Kind::Field { value, caret, style: Style { editable: true, .. }, .. } => {
                (*caret, *value) = (Caret::after_setting(units), units.to_vec());
                Ok(Pressed::Nothing)
            }
            Kind::Slider { slider, wiring } => {
                // (数の文字は ASCII だけ)
                let bytes: Option<Vec<u8>> = units.iter().map(|&unit| u8::try_from(unit).ok()).collect();
                let number = bytes.as_deref().and_then(|bytes| core::str::from_utf8(bytes).ok()).and_then(|text| text.trim().parse().ok()).and_then(Amount::new);
                *slider = slider.set(number.ok_or(Refused::NotNumber)?).ok_or(Refused::NotEditable)?;
                let wiring = *wiring;
                Ok(Pressed::from_sends(wiring.sends(), wiring, at))
            }
            Kind::View | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Bar { .. } | Kind::Level { .. } => Err(Refused::NotEditable),
        }
    }

    /// 入力先の欄に `units` を打つ。
    ///
    /// # 契約
    /// - 拒む: 入力先が無ければ `NoFocus`、打った文字の入る所が分からなければ `Caret`
    /// - 後: 中身の後ろに足す @test(sake-mac-core appkit::views::tests::typing_goes_to_the_only_field)
    pub fn type_text(&mut self, units: &[u16]) -> Result<(), Refused> {
        let view = self.focus.and_then(|at| self.views.get_mut(&at)).ok_or(Refused::NoFocus)?;
        match &mut view.kind {
            Kind::Field { value, caret: Caret::End, .. } => {
                value.extend_from_slice(units);
                Ok(())
            }
            Kind::Field { value, caret: caret @ Caret::All, .. } => {
                (*caret, *value) = (Caret::End, units.to_vec());
                Ok(())
            }
            Kind::Field { caret: Caret::Unknown, .. } => Err(Refused::Caret),
            Kind::View | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Level { .. } => Err(Refused::NoFocus),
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

    /// 窓 `at` を閉じる。出ている最後の窓を閉じたなら `true`。
    ///
    /// # 契約
    /// - 後: 出ていない。出ている窓を閉じて、他に出ている窓が無ければ `true` @test(sake-mac-core appkit::views::tests::only_the_last_window_closing_counts)
    pub fn close(&mut self, at: u64) -> bool {
        let Some(window) = self.windows.get_mut(&at) else { return false };
        let (shown, content) = (window.visible, window.content);
        window.visible = false;
        if self.focus.is_some_and(|focus| self.holds(content, focus)) {
            self.focus = None;
        }
        shown && !self.windows.values().any(|window| window.visible)
    }
}

#[cfg(test)]
mod tests;
