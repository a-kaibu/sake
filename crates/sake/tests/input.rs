//! 入力 (guest/input.c と sake_user32::{input, keys})。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/input.golden`) と同じ。
//! - 記録と再生: 無作為な時刻に届くホストの入力 (ポインタ・ボタン・ホイール・キー・文字・
//!   フォーカス) を受けた実行を記録し、テキストを通して再生すると、同じ要求 (同じ出力)・同じ
//!   終わり方・同じ命令の数になる。

#[cfg(test)]
mod input {
    use kome::Instant;
    use proptest::prelude::*;
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::host::{Button, InputEvent, Scan, Vk};
    use sake::run::{CodePage, Options, Reference};
    use sake::trace::text;
    use sake_testkit::{INPUT, INPUT_EXIT, INPUT_GOLDEN};
    use sake_windows::Run;

    const VK_SHIFT: Vk = Vk(0x10);
    const VK_CONTROL: Vk = Vk(0x11);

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
    }
}
