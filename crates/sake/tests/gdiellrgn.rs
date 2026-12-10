//! GDI の楕円の領域 (`guest/gdiellrgn.c`)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdiellrgn.golden`) と同じ。

#[cfg(test)]
mod gdiellrgn {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIELLRGN, GDIELLRGN_EXIT, GDIELLRGN_GOLDEN};

    #[test]
    fn the_gdiellrgn_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIELLRGN, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIELLRGN_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIELLRGN_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
