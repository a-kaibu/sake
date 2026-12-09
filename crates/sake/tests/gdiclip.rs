//! GDI のPolygon (guest/gdiclip.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdiclip.golden`) と同じ。

#[cfg(test)]
mod gdiclip {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDICLIP, GDICLIP_EXIT, GDICLIP_GOLDEN};

    #[test]
    fn the_gdiclip_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDICLIP, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDICLIP_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDICLIP_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
