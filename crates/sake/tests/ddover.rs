//! DirectDraw の重なり合う転送 (guest/ddover.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/ddover.golden`) と同じ。

#[cfg(test)]
mod ddover {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDOVER, DDOVER_EXIT, DDOVER_GOLDEN};

    #[test]
    fn the_ddover_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDOVER, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDOVER_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDOVER_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
