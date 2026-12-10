//! DirectDraw 7 の表示モード (guest/ddmode.c と sake::win::ddraw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/ddmode.golden) と同じ。

#[cfg(test)]
mod ddmode {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDMODE, DDMODE_EXIT, DDMODE_GOLDEN};

    #[test]
    fn the_ddmode_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDMODE, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDMODE_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDMODE_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
