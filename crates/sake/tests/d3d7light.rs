//! Direct3D 7 のライティング (guest/d3d7light.c と sake::win::ddraw::d3d)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/d3d7light.golden) と同じ。

#[cfg(test)]
mod d3d7light {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{D3D7LIGHT, D3D7LIGHT_EXIT, D3D7LIGHT_GOLDEN};

    #[test]
    fn the_d3d7light_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, D3D7LIGHT, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: D3D7LIGHT_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(D3D7LIGHT_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
