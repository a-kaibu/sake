//! GDI のフォントとテキストの計測 (guest/gdifont.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdifont.golden`) と同じ。

#[cfg(test)]
mod gdifont {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIFONT, GDIFONT_EXIT, GDIFONT_GOLDEN};

    #[test]
    fn the_gdifont_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIFONT, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIFONT_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIFONT_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
