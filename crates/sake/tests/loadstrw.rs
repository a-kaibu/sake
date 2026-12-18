//! LoadStringW の正の容量。同じ i686 PE の Windows 実測と固定版 kikizake の既存標本をそれぞれ比較する。

#[cfg(test)]
#[path = "common/translate.rs"]
mod translate;

#[cfg(test)]
mod loadstrw {
    use sake::end::{End, Unsupported};
    use sake::win::cases::{Case, User32Case};
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Arguments, CodePage, Options, Program, Reference, run_program};
    use sake_testkit::{LOADSTRW, LOADSTRW_EXIT, LOADSTRW_GOLDEN};
    use sake_wasm::dispatch::Limits as CacheLimits;

    const KIKIZAKE: &str = include_str!("data/loadstrw-kikizake.txt");

    #[test]
    fn buffered_results_match_pinned_kikizake_observations() {
        let wants: Vec<_> = KIKIZAKE.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(wants.len(), 10);
        for code_page in [CodePage::Japanese, CodePage::Western] {
            let options = Options { code_page, ..Options::default() };
            let (outcome, seen, translated) = super::translate::same(LOADSTRW, Behavior::default(), options, CacheLimits::DEFAULT);
            assert_eq!(outcome.end, End::Exited { code: LOADSTRW_EXIT, exception: None });
            assert_eq!(seen.stdout, LOADSTRW_GOLDEN);
            let stats = translated.stats();
            assert!(stats.compiled > 0 && stats.optimized_steps > 0, "{stats:?}");
            assert!(seen.stderr.is_empty());
            let text = std::str::from_utf8(&seen.stdout).unwrap();
            let lines: Vec<_> = text.lines().collect();
            let (null_module, observed) = lines.split_last().unwrap();
            assert_eq!(observed, wants);
            // この行は NULL のモジュールが明示した主モジュールと等しいことを確かめる。
            assert_eq!(Some(null_module), wants.first());
        }
    }

    #[test]
    fn unsupported_forms_stop_without_returning_to_the_guest() {
        for (argument, case) in [
            ("z", User32Case::ZeroLengthPointerReturn),
            ("n", User32Case::NegativeLength),
            ("m", User32Case::MultilingualStringTable),
        ] {
            let program = Program::exe(LOADSTRW).with_arguments(Arguments::new(argument).unwrap());
            let mut host = FakeHost::new(Behavior::default());
            let outcome = run_program(&mut host, &mut Reference, program, Options::default());
            assert_eq!(outcome.end, End::Unsupported(Unsupported::Api { api: "LoadStringW", case: Case::User32(case) }));
            assert!(host.stdout().is_empty());
            assert!(host.stderr().is_empty());
        }
    }
}
