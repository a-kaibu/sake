//! GDI の網かけのブラシ (guest/gdihatch.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdihatch.golden`) と同じ。

#[cfg(test)]
mod gdihatch {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIHATCH, GDIHATCH_EXIT, GDIHATCH_GOLDEN};

    #[test]
    fn the_gdihatch_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIHATCH, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIHATCH_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIHATCH_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
