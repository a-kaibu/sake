//! `run` を呼ばず自分でイベントを取り出すアプリと、`NSAutoreleasePool`。

use sake_mac::end::End;
use sake_mac::run::Progress;
use sake_mac_core::appkit::views::Refused;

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

/// 描く先の無いところの `set` と `NSRectFill` は何もせず戻る。
#[test]
fn drawing_outside_a_view_returns_as_on_macos() {
    let (end, out) = execute(&build("drawing", false), b"/private/tmp/a", &[b"a"], &[]);
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden/appkit-draw.stdout");
    let recorded = String::from_utf8(std::fs::read(golden).unwrap()).unwrap();
    // (記録の初めの三行は色の説明で、sake は色の `description` を持たない)
    let after = recorded.split_inclusive('\n').skip(3).collect::<String>();
    assert_eq!((end, String::from_utf8_lossy(&out).into_owned()), (End::Exited(0), after));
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

/// 色のパネルは白の欄で出て、16 進の欄に入れた色が `changeColor:` で主な窓に届く。
#[test]
fn a_colour_typed_into_the_panel_reaches_the_window() {
    let mut agent = Agent::start(&build("color", false));
    assert_eq!(agent.wait(), Progress::Waiting);
    agent.press(&button("Color..."));
    assert_eq!(agent.wait(), Progress::Waiting);
    let hex = "edit \"Hex Color #\"".parse().unwrap();
    let field = agent.process.scene().find(&hex).map(|element| element.id).unwrap();
    for typed in ["0080ff", "zz"] {
        agent.process.set_value(field.0, &typed.encode_utf16().collect::<Vec<_>>()).unwrap();
        assert_eq!(agent.wait(), Progress::Waiting);
    }
    assert_eq!(agent.process.set_value(field.0, &"12".encode_utf16().collect::<Vec<_>>()), Err(Refused::NotColor));
    assert_eq!(String::from_utf8_lossy(agent.host.stdout()), "exists 1 kept 1\nchangeColor 1 0 0.501961 1\n");
}

/// フォントのパネルで選ぶと `changeFont:` が届き、その中の `selectedFont` は前のフォント、`convertFont:` は選んだフォント。
#[test]
fn a_typeface_picked_in_the_panel_reaches_the_window() {
    let mut agent = Agent::start(&build("font", false));
    assert_eq!(agent.wait(), Progress::Waiting);
    agent.press(&button("Font..."));
    assert_eq!(agent.wait(), Progress::Waiting);
    for item in ["Arial", "Bold", "Helvetica"] {
        agent.press(&format!("listitem \"{item}\"").parse().unwrap());
        assert_eq!(agent.wait(), Progress::Waiting);
    }
    let said = "changeFont 1 selected .AppleSystemUIFont picked ArialMT\nchangeFont 1 selected ArialMT picked Arial-BoldMT\nchangeFont 1 selected Arial-BoldMT picked Helvetica-Bold\n";
    assert_eq!(String::from_utf8_lossy(agent.host.stdout()), said);
}

/// 開くパネルは、種類の合うファイルを選んで決められる。走っている間は元の窓を押せない。
#[test]
fn an_open_panel_answers_the_picked_files() {
    let mut agent = Agent::start(&build("filepanel", false));
    assert_eq!(agent.wait(), Progress::Waiting);
    agent.press(&button("Open..."));
    assert_eq!(agent.wait(), Progress::Waiting);
    let item = |name: &str| format!("listitem \"{name}\"").parse().unwrap();
    let id = agent.process.scene().find(&button("Save...")).map(|element| element.id).unwrap();
    assert_eq!(agent.process.press(id.0), Err(Refused::BehindModal));
    let picture = agent.process.scene().find(&item("c.png")).map(|element| element.id).unwrap();
    assert_eq!(agent.process.press(picture.0), Err(Refused::Disabled));
    for pressed in [item("a.txt"), item("b.md"), button("Open")] {
        agent.press(&pressed);
        assert_eq!(agent.wait(), Progress::Waiting);
    }
    agent.press(&button("Folder..."));
    assert_eq!(agent.wait(), Progress::Waiting);
    for pressed in [item("sub/"), item("sub/"), button("Enclosing Folder"), button("Open")] {
        agent.press(&pressed);
        assert_eq!(agent.wait(), Progress::Waiting);
    }
    agent.press(&button("Folder..."));
    assert_eq!(agent.wait(), Progress::Waiting);
    agent.press(&button("Cancel"));
    assert_eq!(agent.wait(), Progress::Waiting);
    let said = "response 1 urls 2 /Users/sake/Desktop/a.txt /Users/sake/Desktop/b.md\nresponse 1 urls 1 /Users/sake/Desktop\nresponse 0 urls 0\n";
    assert_eq!(String::from_utf8_lossy(agent.host.stdout()), said);
}

/// 保存のパネルは、名前に初めの拡張子を足し、有るファイルは置き換えるか聞く。
#[test]
fn a_save_panel_answers_the_typed_name() {
    let mut agent = Agent::start(&build("filepanel", false));
    assert_eq!(agent.wait(), Progress::Waiting);
    for pressed in [button("Save..."), button("Save")] {
        agent.press(&pressed);
        assert_eq!(agent.wait(), Progress::Waiting);
    }
    agent.press(&button("Save..."));
    assert_eq!(agent.wait(), Progress::Waiting);
    agent.press(&"listitem \"a.txt\"".parse().unwrap());
    assert_eq!(agent.wait(), Progress::Waiting);
    for pressed in [button("Save"), button("Replace")] {
        agent.press(&pressed);
        assert_eq!(agent.wait(), Progress::Waiting);
    }
    let said = "response 1 name MyFile path /Users/sake/Desktop/MyFile.txt\nresponse 1 name a.txt path /Users/sake/Desktop/a.txt\n";
    assert_eq!(String::from_utf8_lossy(agent.host.stdout()), said);
}
