//! GDI のStretchBlt (guest/gdistr.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdistr.golden`) と同じ。

#[cfg(test)]
mod gdistr {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDISTR, GDISTR_EXIT, GDISTR_GOLDEN};

    #[test]
    fn the_gdistr_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDISTR, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDISTR_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDISTR_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
