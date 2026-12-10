//! DirectDraw 7 の残りの照会 (guest/ddquery.c と sake::win::ddraw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/ddquery.golden) と同じ。

#[cfg(test)]
mod ddquery {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDQUERY, DDQUERY_EXIT, DDQUERY_GOLDEN};

    #[test]
    fn the_ddquery_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDQUERY, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDQUERY_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDQUERY_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
