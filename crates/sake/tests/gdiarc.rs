//! GDI の Arc / Chord / Pie (guest/gdiarc.c と sake::win::gdi32::draw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/gdiarc.golden) と同じ。

#[cfg(test)]
mod gdiarc {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIARC, GDIARC_EXIT, GDIARC_GOLDEN};

    #[test]
    fn the_gdiarc_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIARC, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIARC_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIARC_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
