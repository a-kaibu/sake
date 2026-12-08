//! DirectDraw の面の GetDC (guest/dddc.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/dddc.golden`) と同じ。

#[cfg(test)]
mod dddc {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDDC, DDDC_EXIT, DDDC_GOLDEN};

    #[test]
    fn the_dddc_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDDC, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDDC_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDDC_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
