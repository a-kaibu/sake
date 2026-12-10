//! クリッパとパレットの小さいスロット (guest/ddobj.c と sake::win::ddraw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/ddobj.golden) と同じ。

#[cfg(test)]
mod ddobj {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDOBJ, DDOBJ_EXIT, DDOBJ_GOLDEN};

    #[test]
    fn the_ddobj_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDOBJ, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDOBJ_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDOBJ_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
