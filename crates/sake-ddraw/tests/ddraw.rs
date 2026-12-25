//! DirectDraw 7 の縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/ddraw.golden`) と同じ。

use sake::end::End;
use sake::run::Options;
use sake_host_fake::{Behavior, FakeHost};
use sake_testkit::{DDRAW, DDRAW_EXIT, DDRAW_GOLDEN};
use sake_windows::Run;

#[test]
fn the_ddraw_scenario_matches_windows() {
    let mut host = FakeHost::new(Behavior::default());
    let outcome = host.run(DDRAW, Options::default());
    let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
    assert_eq!(outcome.end, End::Exited { code: DDRAW_EXIT, exception: None }, "{stdout}");
    assert_eq!(stdout, String::from_utf8_lossy(DDRAW_GOLDEN));
    assert!(host.stderr().is_empty());
}
