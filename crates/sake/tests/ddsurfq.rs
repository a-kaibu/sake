//! IDirectDrawSurface7 の照会と小さいスロット (guest/ddsurfq.c と sake::win::ddraw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/ddsurfq.golden) と同じ。

#[cfg(test)]
mod ddsurfq {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDSURFQ, DDSURFQ_EXIT, DDSURFQ_GOLDEN};

    #[test]
    fn the_ddsurfq_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDSURFQ, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDSURFQ_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDSURFQ_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
