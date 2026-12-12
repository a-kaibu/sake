//! GDI のパス (guest/gdipath.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdipath.golden`) と同じ。

#[cfg(test)]
mod gdipath {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIPATH, GDIPATH_EXIT, GDIPATH_GOLDEN};

    #[test]
    fn the_gdipath_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIPATH, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIPATH_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIPATH_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
