//! DirectDraw 7 の残りの小さいスロット (guest/ddrest.c と sake::win::ddraw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/ddrest.golden) と同じ。

#[cfg(test)]
mod ddrest {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDREST, DDREST_EXIT, DDREST_GOLDEN};

    #[test]
    fn the_ddrest_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDREST, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDREST_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDREST_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
