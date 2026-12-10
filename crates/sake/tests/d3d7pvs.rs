//! Direct3D 7 の ProcessVerticesStrided (guest/d3d7pvs.c と sake::win::ddraw::d3d)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/d3d7pvs.golden) と同じ。

#[cfg(test)]
mod d3d7pvs {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{D3D7PVS, D3D7PVS_EXIT, D3D7PVS_GOLDEN};

    #[test]
    fn the_d3d7pvs_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, D3D7PVS, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: D3D7PVS_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(D3D7PVS_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
