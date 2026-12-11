//! DirectSound (guest/dsound.c と sake::win::dsound)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/dsound.golden) と同じ。

#[cfg(test)]
mod dsound {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DSOUND, DSOUND_EXIT, DSOUND_GOLDEN};

    #[test]
    fn the_dsound_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DSOUND, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DSOUND_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DSOUND_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
