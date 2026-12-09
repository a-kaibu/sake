//! GDI のEllipse (guest/gdicurve.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdicurve.golden`) と同じ。

#[cfg(test)]
mod gdicurve {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDICURVE, GDICURVE_EXIT, GDICURVE_GOLDEN};

    #[test]
    fn the_gdicurve_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDICURVE, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDICURVE_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDICURVE_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
