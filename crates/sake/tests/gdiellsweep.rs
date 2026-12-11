//! GDI の Ellipse の走査 (guest/gdiellsweep.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdiellsweep.golden`) と同じ。

#[cfg(test)]
mod gdiellsweep {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIELLSWEEP, GDIELLSWEEP_EXIT, GDIELLSWEEP_GOLDEN};

    #[test]
    fn the_gdiellsweep_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIELLSWEEP, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIELLSWEEP_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIELLSWEEP_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
