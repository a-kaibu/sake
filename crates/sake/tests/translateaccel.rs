//! 縦断シナリオ: TranslateAcceleratorA (NScripter のメッセージの繰り返し) (`guest/translateaccel.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/translateaccel.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod translateaccel {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::end::{End, Unsupported};
    use sake::win::cases::{Case, User32Case};
    use sake::host::fake::{Behavior, FakeHost};
    use sake::host::{InputEvent, Scan, Vk};
    use sake::run::{Arguments, CodePage, Options, Program, Reference, run_program};
    use sake_testkit::{TRANSLATEACCEL, TRANSLATEACCEL_EXIT, TRANSLATEACCEL_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(TRANSLATEACCEL, TRANSLATEACCEL_GOLDEN, TRANSLATEACCEL_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    /// 引数 `mode` の手順で動かした終わり。`shift` なら 1 ミリ秒で Shift を押す。
    fn local(mode: &str, shift: bool) -> End {
        let program = Program::exe(TRANSLATEACCEL).with_arguments(Arguments::new(mode).unwrap());
        let mut host = FakeHost::new(Behavior::default());
        if shift {
            host.add_input(kome::Instant::from_nanos(1_000_000), InputEvent::Key { vk: Vk(0x10), scan: Scan { code: 0x2A, extended: false }, down: true });
        }
        run_program(&mut host, &mut Reference, program, Options { code_page: CodePage::Western, step_limit: 20_000_000, ..Options::default() }).end
    }

    /// 灰色の項目の扱いは測っていない: GetMenuState と、灰色の最上段の項目を持つメニューの行を並べる (描く前に必ず
    /// 並べる) ことは止まる。
    /// 押した修飾のキーとアクセラレータの行の合い方も測っていないので、Shift を押していれば止まる。
    #[test]
    fn unmeasured_cases_stop() {
        assert_eq!(local("g", false), End::Unsupported(Unsupported::Api { api: "GetMenuState", case: Case::User32(User32Case::GrayItem) }));
        assert_eq!(local("d", false), End::Unsupported(Unsupported::Api { api: "DefWindowProcA", case: Case::User32(User32Case::LayOutGrayTopItem) }));
        assert_eq!(local("s", true), End::Unsupported(Unsupported::Api { api: "TranslateAcceleratorA", case: Case::User32(User32Case::ModifierHeldByThread) }));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}
