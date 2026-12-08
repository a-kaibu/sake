//! DirectDraw 7 の Flip の連鎖 (guest/ddflip.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/ddflip.golden`) と同じ。

#[cfg(test)]
mod ddflip {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDFLIP, DDFLIP_EXIT, DDFLIP_GOLDEN};

    #[test]
    fn the_ddflip_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDFLIP, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDFLIP_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDFLIP_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
