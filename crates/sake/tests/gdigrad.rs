//! GDI のGradientFill (guest/gdigrad.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdigrad.golden`) と同じ。

#[cfg(test)]
mod gdigrad {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIGRAD, GDIGRAD_EXIT, GDIGRAD_GOLDEN};

    #[test]
    fn the_gdigrad_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIGRAD, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIGRAD_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIGRAD_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
