//! 画面を操作する呼ぶ側とプログラムが、部品を押す・状態を変える・打つ。

use sake_num::{Absent, OrAbsent as _};

use super::{Caret, Click, Kind, Look, Pressed, Refused, Screen, Style, Switch, Toggle, Typed, Wiring};
use crate::appkit::range::Amount;

impl Screen {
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
            Some(Kind::Button { .. } | Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. }) | None => false,
        }
    }

    /// ボタン `at` の見た目と状態と配線。
    fn button(&self, at: u64) -> Option<(Look, Toggle, Wiring)> {
        match self.views.get(&at).map(|view| &view.kind) {
            Some(Kind::Button { look, toggle, wiring, .. }) => Some((*look, *toggle, *wiring)),
            Some(Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. }) | None => None,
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
        if let Some(pressed) = self.press_browser(serial) {
            return pressed;
        }
        if let Some(pressed) = self.press_menu(serial) {
            return pressed;
        }
        if let Some(pressed) = self.press_list(serial) {
            return pressed;
        }
        if let Some(pressed) = self.press_chooser(serial) {
            return pressed;
        }
        if let Some((tabs, index)) = self.heading(serial) {
            if self.behind_sheet(tabs) {
                return Err(Refused::BehindSheet);
            }
            return if self.select_tab(tabs, index) { Ok(Pressed::Nothing) } else { Err(Refused::NotPressable) };
        }
        let found = self.views.keys().copied().find(|at| self.views.get(at).is_some_and(|view| view.serial == serial));
        let at = found.ok_or(Refused::NotPressable)?;
        if self.behind_sheet(at) {
            return Err(Refused::BehindSheet);
        }
        if let Some((window, code)) = self.answering(at) {
            return Ok(Pressed::Answer { window, code });
        }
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
            Some(Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. }) | None => Err(Refused::NotPressable),
        }
    }

    /// 開いた一覧とメニューがあれば、ほかの操作は届かない。
    fn idle(&self) -> Result<(), Refused> {
        if self.open_list().is_some() {
            return Err(Refused::ListOpen);
        }
        if self.menus.open.is_empty() { Ok(()) } else { Err(Refused::MenuOpen) }
    }

    /// `at` の部品の配線。
    fn wiring(&self, at: u64) -> Wiring {
        match self.views.get(&at).map(|view| &view.kind) {
            Some(Kind::Button { wiring, .. } | Kind::Switch { wiring, .. } | Kind::Slider { wiring, .. } | Kind::Combo { wiring, .. }) => *wiring,
            Some(Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. }) | None => Wiring::default(),
        }
    }

    /// `sender` を操作したときの応答の連なりの、部品と窓の所: 窓の入力先 (無ければ窓) から上の部品を辿り、窓で終わる。
    /// 操作した窓はキーウィンドウになる。
    ///
    /// # 契約
    /// - 後: macOS の記録 (`guest/mac/golden/appkit-chain.stdout`) と同じ順 @test(sake-mac-core appkit::views::tests::an_action_without_a_target_starts_at_the_first_responder)
    #[must_use]
    pub fn chain(&self, sender: u64) -> Vec<u64> {
        // (メニューの項目の動作は、キーウィンドウから辿る)
        let within = if self.menus.items.contains_key(&sender) { self.front() } else { Some(sender) };
        let held = |within| self.windows.iter().find(|(_, window)| self.holds(window.content, within)).map(|(at, window)| (at, window.content));
        let Some((&window, content)) = within.and_then(held) else { return Vec::new() };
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
        self.idle()?;
        let found = self.views.keys().copied().find(|at| self.views.get(at).is_some_and(|view| view.serial == serial));
        let at = found.ok_or(Refused::NotEditable)?;
        if !self.within_modal(at) {
            return Err(Refused::BehindModal);
        }
        if self.behind_sheet(at) {
            return Err(Refused::BehindSheet);
        }
        if let Some(panel) = self.panel.filter(|panel| panel.parts.hex == at) {
            return match Typed::of(units) {
                Typed::Picked(rgb) => {
                    self.paint(rgb);
                    Ok(Pressed::Picked(rgb))
                }
                Typed::Reverted => {
                    self.paint(panel.shown);
                    Ok(Pressed::Nothing)
                }
                Typed::Unmeasured => Err(Refused::NotColor),
            };
        }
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
            Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => Err(Refused::NotEditable),
        }
    }

    /// 入力先の欄に `units` を打つ。
    ///
    /// # 契約
    /// - 拒む: 入力先が無ければ `NoFocus`、打った文字の入る所が分からなければ `Caret`
    /// - 後: 中身の後ろに足す @test(sake-mac-core appkit::views::tests::typing_goes_to_the_only_field)
    pub fn type_text(&mut self, units: &[u16]) -> Result<(), Refused> {
        self.idle()?;
        if self.focus.is_some_and(|focus| !self.within_modal(focus)) {
            return Err(Refused::BehindModal);
        }
        if self.focus.is_some_and(|focus| self.behind_sheet(focus)) {
            return Err(Refused::BehindSheet);
        }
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
            Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => Err(Refused::NoFocus),
        }
    }
}
