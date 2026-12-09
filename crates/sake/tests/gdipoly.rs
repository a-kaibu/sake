//! GDI のPolygon (guest/gdipoly.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdipoly.golden`) と同じ。

#[cfg(test)]
mod gdipoly {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIPOLY, GDIPOLY_EXIT, GDIPOLY_GOLDEN};

    #[test]
    fn the_gdipoly_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIPOLY, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIPOLY_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIPOLY_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
