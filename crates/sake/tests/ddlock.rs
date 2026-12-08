//! DirectDraw の面の GetDC (guest/ddlock.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/ddlock.golden`) と同じ。

#[cfg(test)]
mod ddlock {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDLOCK, DDLOCK_EXIT, DDLOCK_GOLDEN};

    #[test]
    fn the_ddlock_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDLOCK, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDLOCK_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDLOCK_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
