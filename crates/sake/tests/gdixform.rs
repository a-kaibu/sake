//! GDI の座標変換 (guest/gdixform.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdixform.golden`) と同じ。

#[cfg(test)]
mod gdixform {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIXFORM, GDIXFORM_EXIT, GDIXFORM_GOLDEN};

    #[test]
    fn the_gdixform_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIXFORM, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIXFORM_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIXFORM_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
