//! クリッパとパレットの小さいスロット (guest/ddver.c と sake::win::ddraw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/ddver.golden) と同じ。

#[cfg(test)]
mod ddver {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDVER, DDVER_EXIT, DDVER_GOLDEN};

    #[test]
    fn the_ddver_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDVER, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDVER_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDVER_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
