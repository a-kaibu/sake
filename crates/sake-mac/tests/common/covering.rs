//! 画面を覆う窓を作るアプリの呼び出し (`guest/mac/screen.m`)。

use std::path::Path;

use sake_mac::end::End;

use crate::runs;
use crate::screen::build;

/// 書く行は、記録の `appkit-screen.stdout` (kikizake の `mac/objc/appkit-screen.m`) の行の一部で、同じ順に並ぶ。
#[test]
fn the_screen_answers_as_on_macos() {
    let (end, out) = runs::execute(&build("screen", false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!(end, End::Exited(0));
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden/appkit-screen.stdout");
    let recorded = String::from_utf8(std::fs::read(golden).unwrap()).unwrap();
    let mut rest = recorded.lines();
    let written = String::from_utf8(out).unwrap();
    for line in written.lines() {
        assert!(rest.any(|known| known == line), "記録に無いか順の違う行: {line:?}\n{written}");
    }
    assert_eq!(written.lines().count(), 9, "{written}");
}

/// 画面を覆う窓を作って中身を入れ、一番前に出す (kikizake の `mac/objc/appkit-screen-cover.m` と同じ源)。
#[test]
fn a_covering_window_answers_as_on_macos() {
    let (end, out) = runs::execute(&build("appkit-screen-cover", false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!(end, End::Exited(0), "{}", String::from_utf8_lossy(&out));
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden/appkit-screen-cover.stdout");
    assert_eq!(String::from_utf8(out).unwrap(), std::fs::read_to_string(golden).unwrap_or_default());
}

/// 可変の配列と辞書 (kikizake の `mac/objc/appkit-collections.m` と同じ源)。
#[test]
fn the_collections_answer_as_on_macos() {
    let (end, out) = runs::execute(&build("appkit-collections", false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!(end, End::Exited(0), "{}", String::from_utf8_lossy(&out));
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden/appkit-collections.stdout");
    assert_eq!(String::from_utf8(out).unwrap(), std::fs::read_to_string(golden).unwrap_or_default());
}
