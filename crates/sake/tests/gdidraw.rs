//! GDI のフォントとテキストの計測 (guest/gdidraw.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdidraw.golden`) と同じ。

#[cfg(test)]
mod gdidraw {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIDRAW, GDIDRAW_EXIT, GDIDRAW_GOLDEN};

    #[test]
    fn the_gdidraw_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIDRAW, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIDRAW_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIDRAW_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
