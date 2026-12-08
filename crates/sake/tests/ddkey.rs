//! DirectDraw の Blt の色のキー (guest/ddkey.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/ddkey.golden`) と同じ。

#[cfg(test)]
mod ddkey {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDKEY, DDKEY_EXIT, DDKEY_GOLDEN};

    #[test]
    fn the_ddkey_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDKEY, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDKEY_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDKEY_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
