//! 古い IDirectDraw (v1) (guest/ddlegacy.c と sake::win::ddraw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/ddlegacy.golden) と同じ。

#[cfg(test)]
mod ddlegacy {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDLEGACY, DDLEGACY_EXIT, DDLEGACY_GOLDEN};

    #[test]
    fn the_ddlegacy_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDLEGACY, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDLEGACY_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDLEGACY_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
