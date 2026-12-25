//! 入力 (guest/input.c と sake::win::user32::{input, keys})。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/input.golden`) と同じ。
//! - 記録と再生: 無作為な時刻に届くホストの入力 (ポインタ・ボタン・ホイール・キー・文字・
//!   フォーカス) を受けた実行を記録し、テキストを通して再生すると、同じ要求 (同じ出力)・同じ
//!   終わり方・同じ命令の数になる。
//! - キーの規則の性質試験: 同期の状態の切り替えは離した状態から押したときにだけ反転し、左右の
//!   あるキーは片方でも押していれば押している、非同期の状態の「押された」は問い合わせで消える、
//!   lParam のビットは Windows の形、米国の配列の文字は Shift と Caps Lock で大文字になる。

#[cfg(test)]
mod input {
    use kome::Instant;
    use proptest::prelude::*;
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::host::{Button, InputEvent, Scan, Vk};
    use sake::run::{CodePage, Options, Reference};
    use sake::trace::text;
    use sake::win::user32::input::keys::{Keys, VK_CONTROL, VK_SHIFT, key_lparam, repeat, sides, us_char};
    use sake_testkit::{INPUT, INPUT_EXIT, INPUT_GOLDEN};
    use sake_windows::Run;

    #[test]
    fn the_input_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(INPUT, Options { code_page: CodePage::Western, ..Options::default() });
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: INPUT_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(INPUT_GOLDEN));
        assert!(host.stderr().is_empty());
    }

    /// ホストの入力が届かない間は、偽のホストは入力の無い実行と同じ (届く時刻が無ければ待たない)。
    #[test]
    fn a_host_without_input_gives_the_golden_run() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(INPUT, Options { code_page: CodePage::Western, ..Options::default() });
        assert_eq!(host.pending_inputs(), 0);
        assert_eq!(outcome.end, End::Exited { code: INPUT_EXIT, exception: None });
    }

    fn event() -> impl Strategy<Value = InputEvent> {
        let vk = prop_oneof![(b'A'..=b'Z').prop_map(Vk), Just(VK_SHIFT), Just(VK_CONTROL), Just(Vk(0x2E)), Just(Vk(0x0D))];
        let button = prop_oneof![Just(Button::Left), Just(Button::Right), Just(Button::Middle)];
        prop_oneof![
            (0i32..1024, 0i32..768).prop_map(|(x, y)| InputEvent::Move { x, y }),
            (90i32..320, 90i32..260).prop_map(|(x, y)| InputEvent::Move { x, y }),
            (button, any::<bool>()).prop_map(|(button, down)| InputEvent::Button { button, down }),
            prop_oneof![Just(-120i16), Just(120i16)].prop_map(|delta| InputEvent::Wheel { delta }),
            (vk, 0u8..0x60, any::<bool>(), any::<bool>()).prop_map(|(vk, code, extended, down)| InputEvent::Key { vk, scan: Scan { code, extended }, down }),
            (0x20u16..0x7F, any::<bool>()).prop_map(|(unit, down)| InputEvent::Text { unit, down }),
            any::<bool>().prop_map(|focused| InputEvent::Focus { focused }),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// 記録したホストの入力を再生すると、同じ実行になる。
        #[test]
        fn recorded_input_replays_the_same(events in prop::collection::vec((0u64..2_500, event()), 0..24)) {
            let mut host = FakeHost::new(Behavior::default());
            for (millis, event) in events {
                host.add_input(Instant::from_nanos(millis.saturating_mul(1_000_000)), event);
            }
            let (outcome, recorded, _) = sake_windows::trace::record(host, &mut Reference, INPUT, Options::default());
            let parsed = text::parse(&text::write(&recorded)).unwrap();
            prop_assert_eq!(&parsed, &recorded);
            let replayed = sake_windows::trace::replay(&parsed, &mut Reference, INPUT, Options::default()).unwrap();
            prop_assert_eq!(replayed.end, outcome.end);
            prop_assert_eq!(replayed.steps, outcome.steps);
        }

        /// 同期の状態: 押しているかは最後の出来事、切り替えは離した状態から押した回数の偶奇。
        /// 左右のあるキーは、どちらかを押していれば押している。
        #[test]
        fn synchronous_key_state_follows_the_presses(presses in prop::collection::vec((0usize..3, any::<bool>()), 0..40)) {
            let keys = [Vk(0x41), Vk(0xA0), Vk(0xA1)];
            let mut state = Keys::default();
            let mut down = [false; 3];
            let mut flips = [0u32; 3];
            for (key, press) in presses {
                let (generic, side) = sides(keys[key], Scan { code: 0, extended: false });
                if press && !down[key] {
                    flips[key] = flips[key].wrapping_add(1);
                }
                down[key] = press;
                state.press_sync(generic, side, press);
            }
            prop_assert_eq!(state.down(Vk(0x41)), down[0]);
            prop_assert_eq!(state.key_state(Vk(0x41)) & 1, flips[0] & 1);
            prop_assert_eq!(state.key_state(Vk(0x41)) & 0xFFFF_FF80 != 0, down[0]);
            prop_assert_eq!(state.down(VK_SHIFT), down[1] || down[2]);
            prop_assert_eq!(state.down(Vk(0xA0)), down[1]);
            prop_assert_eq!(state.down(Vk(0xA1)), down[2]);
        }

        /// 非同期の状態: 押していれば 0x8000、前の問い合わせから押されたなら 1。問い合わせで 1 は消える。
        #[test]
        fn asynchronous_key_state_reports_presses_once(presses in prop::collection::vec(any::<bool>(), 0..20)) {
            let mut state = Keys::default();
            let pressed = presses.iter().any(|down| *down);
            let last = presses.last().copied().unwrap_or(false);
            for down in presses {
                state.press_async(Vk(0x41), None, down);
            }
            let first = state.async_state(Vk(0x41));
            prop_assert_eq!(first & 0xFFFF_8000 != 0, last);
            prop_assert_eq!(first & 1, u32::from(pressed));
            prop_assert_eq!(state.async_state(Vk(0x41)) & 1, 0);
        }

        /// lParam: 繰り返し 1、走査コード、拡張キー、前の状態、遷移。繰り返しは下位 16 ビットだけを足す。
        #[test]
        fn key_lparam_has_the_windows_layout(code in any::<u8>(), extended in any::<bool>(), was_down in any::<bool>(), down in any::<bool>()) {
            let lparam = key_lparam(Scan { code, extended }, false, was_down, down);
            prop_assert_eq!(lparam & 0xFFFF, 1);
            prop_assert_eq!((lparam >> 16) & 0xFF, u32::from(code));
            prop_assert_eq!(lparam & (1 << 24) != 0, extended);
            prop_assert_eq!(lparam & (1 << 30) != 0, was_down || !down);
            prop_assert_eq!(lparam & (1 << 31) != 0, !down);
            prop_assert_eq!(repeat(lparam) & !0xFFFF, lparam & !0xFFFF);
            prop_assert_eq!(repeat(lparam) & 0xFFFF, 2);
        }

        /// 米国の配列: 文字のキーは Shift と Caps Lock の片方だけで大文字、Ctrl で 1 から 26。
        #[test]
        fn letters_follow_shift_caps_and_ctrl(letter in b'A'..=b'Z', shift in any::<bool>(), caps in any::<bool>(), ctrl in any::<bool>()) {
            let mut state = Keys::default();
            state.press_sync(VK_SHIFT, Some(Vk(0xA0)), shift);
            state.press_sync(VK_CONTROL, Some(Vk(0xA2)), ctrl);
            state.press_sync(Vk(0x14), None, caps);
            state.press_sync(Vk(0x14), None, false);
            let got = us_char(Vk(letter), &state).unwrap();
            let expected = if ctrl { letter.wrapping_sub(b'A').wrapping_add(1) } else if shift != caps { letter } else { letter.to_ascii_lowercase() };
            prop_assert_eq!(got, expected);
        }
    }

    /// Windows 実機で確かめた文字 (guest/input.golden: 'A' → 'a'、Shift+'A' → 'A'、Delete と Shift は文字にならない)。
    #[test]
    fn measured_characters() {
        let mut state = Keys::default();
        assert_eq!(us_char(Vk(b'A'), &state), Some(b'a'));
        assert_eq!(us_char(Vk(0x2E), &state), None);
        assert_eq!(us_char(VK_SHIFT, &state), None);
        state.press_sync(VK_SHIFT, Some(Vk(0xA0)), true);
        assert_eq!(us_char(Vk(b'A'), &state), Some(b'A'));
        assert_eq!(us_char(Vk(b'1'), &state), Some(b'!'));
    }
}
