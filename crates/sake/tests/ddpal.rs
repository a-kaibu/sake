//! DirectDraw の色表 (guest/ddpal.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/ddpal.golden`) と同じ。

#[cfg(test)]
mod ddpal {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDPAL, DDPAL_EXIT, DDPAL_GOLDEN};

    #[test]
    fn the_ddpal_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDPAL, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDPAL_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDPAL_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
