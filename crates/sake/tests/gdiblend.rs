//! GDI のAlphaBlend (guest/gdiblend.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdiblend.golden`) と同じ。

#[cfg(test)]
mod gdiblend {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIBLEND, GDIBLEND_EXIT, GDIBLEND_GOLDEN};

    #[test]
    fn the_gdiblend_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIBLEND, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIBLEND_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIBLEND_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
