//! GDI のビットマップのブラシ (guest/gdipat.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdipat.golden`) と同じ。

#[cfg(test)]
mod gdipat {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIPAT, GDIPAT_EXIT, GDIPAT_GOLDEN};

    #[test]
    fn the_gdipat_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIPAT, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIPAT_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIPAT_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
