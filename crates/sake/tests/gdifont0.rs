//! GDI のフォントとテキストの計測 (guest/gdifont0.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdifont0.golden`) と同じ。

#[cfg(test)]
mod gdifont0 {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIFONT0, GDIFONT0_EXIT, GDIFONT0_GOLDEN};

    #[test]
    fn the_gdifont0_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIFONT0, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIFONT0_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIFONT0_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
