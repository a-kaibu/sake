//! `run` を呼ばず自分でイベントを取り出すアプリと、`NSAutoreleasePool`。

use sake_mac::end::End;
use sake_mac::run::Progress;

use super::runs::execute;
use super::screen::{Agent, build, button};

/// 本物の macOS で同じ源を動かした終わり方と出たもの (kikizake の `mac/objc/golden/` の写し)。
fn as_recorded(source: &str, record: &str) {
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden");
    let status = std::fs::read_to_string(golden.join(format!("{record}.exit"))).unwrap();
    let said = std::fs::read(golden.join(format!("{record}.stdout"))).unwrap();
    let (end, out) = execute(&build(source, false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!((end, String::from_utf8_lossy(&out).into_owned()), (End::Exited(status.trim().parse().unwrap()), String::from_utf8_lossy(&said).into_owned()));
}

#[test]
fn an_application_taking_its_events_waits_as_on_macos() {
    as_recorded("loop", "appkit-pump");
}

#[test]
fn an_autorelease_pool_releases_as_on_macos() {
    as_recorded("pools", "appkit-pool");
}

/// 押すと左の押し下げと離しが順に返り、覗くだけの取り出しは操作を残し、離しを送ると動作が起きる。
#[test]
fn a_press_reaches_an_application_taking_its_events() {
    let mut agent = Agent::start(&build("pressed", false));
    assert_eq!(agent.wait(), Progress::Waiting);
    agent.press(&button("Press"));
    assert_eq!(agent.wait(), Progress::Waiting);
    assert_eq!(agent.host.stdout(), b"type 1 then 1\ntype 2 then 2\naction 1\n");
    agent.press(&button("Quit"));
    assert_eq!(agent.wait(), Progress::Over(End::Exited(0)));
    assert_eq!(String::from_utf8_lossy(agent.host.stdout()), "type 1 then 1\ntype 2 then 2\naction 1\ntype 1 then 1\ntype 2 then 2\nquit\n");
}
