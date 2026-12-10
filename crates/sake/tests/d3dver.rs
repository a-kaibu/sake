//! Direct3D の版の行列 (guest/d3dver.c と sake::win::ddraw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/d3dver.golden) と同じ。

#[cfg(test)]
mod d3dver {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{D3DVER, D3DVER_EXIT, D3DVER_GOLDEN};

    #[test]
    fn the_d3dver_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, D3DVER, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: D3DVER_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(D3DVER_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
