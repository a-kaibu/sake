//! 取り込みのあるブロックのシートと `stop:`。

use sake_mac::end::End;
use sake_mac::run::Progress;

use super::screen::{Agent, build, button};

/// 窓の「閉じる」のシート: 取り込んだ物はブロックが生きている間だけ持たれ、「はい」で `run` が戻る。
#[test]
fn a_captured_sheet_block_closes_the_window_and_stops() {
    let mut agent = Agent::start(&build("closing", false));
    assert_eq!(agent.wait(), Progress::Waiting);
    agent.press(&button("Close"));
    assert_eq!(agent.wait(), Progress::Waiting);
    agent.press(&button("No"));
    assert_eq!(agent.wait(), Progress::Waiting);
    agent.press(&button("Close"));
    assert_eq!(agent.wait(), Progress::Waiting);
    agent.press(&button("Yes"));
    assert_eq!(agent.wait(), Progress::Over(End::Exited(0)));
    let asked = "should close: visible 1 held 1\nbegun: held 2\n";
    let answered = "handler 1001 held 2\n";
    let closed = "handler 1000 held 2\nclosed: visible 0\nstop returned: running 0\nrun returned: visible 0 held 1\n";
    assert_eq!(String::from_utf8_lossy(agent.host.stdout()), format!("{asked}{answered}{asked}{closed}"));
}
