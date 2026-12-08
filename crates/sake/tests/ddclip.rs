//! DirectDraw のクリッパの矩形のリスト (guest/ddclip.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/ddclip.golden`) と同じ。

#[cfg(test)]
mod ddclip {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDCLIP, DDCLIP_EXIT, DDCLIP_GOLDEN};

    #[test]
    fn the_ddclip_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDCLIP, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDCLIP_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDCLIP_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
