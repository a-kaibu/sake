//! GDI のMaskBlt (guest/gdimask.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdimask.golden`) と同じ。

#[cfg(test)]
mod gdimask {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIMASK, GDIMASK_EXIT, GDIMASK_GOLDEN};

    #[test]
    fn the_gdimask_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIMASK, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIMASK_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIMASK_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
