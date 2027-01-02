//! 画面を覆う窓を作るアプリの呼び出し (`guest/mac/screen.m`)。

use std::path::Path;

use sake_mac::end::{End, Messaging, Name, Unsupported};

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

/// `guest/mac/<name>.m` を走らせた出力が、記録の `golden/<name>.stdout` そのまま。
fn answers_as_recorded(name: &str) {
    let (end, out) = runs::execute(&build(name, false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!(end, End::Exited(0), "{}", String::from_utf8_lossy(&out));
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden").join(format!("{name}.stdout"));
    assert_eq!(String::from_utf8(out).unwrap(), std::fs::read_to_string(golden).unwrap_or_default());
}

/// 画面を覆う窓を作って中身を入れ、一番前に出す (kikizake の `mac/objc/appkit-screen-cover.m` と同じ源)。
#[test]
fn a_covering_window_answers_as_on_macos() {
    answers_as_recorded("appkit-screen-cover");
}

/// 可変の配列と辞書 (kikizake の `mac/objc/appkit-collections.m` と同じ源)。
#[test]
fn the_collections_answer_as_on_macos() {
    answers_as_recorded("appkit-collections");
}

/// 数の作り方と読み方 (kikizake の `mac/objc/appkit-number.m` と同じ源)。
#[test]
fn numbers_answer_as_recorded() {
    answers_as_recorded("appkit-number");
}

/// 集合の物の比べ方と手放し方 (kikizake の `mac/objc/appkit-set.m` と同じ源)。
#[test]
fn the_sets_answer_as_on_macos() {
    answers_as_recorded("appkit-set");
}

/// 標準の設定の値と、型ごとの読み方 (kikizake の `mac/objc/appkit-defaults.m` と同じ源)。
#[test]
fn user_defaults_answer_as_recorded() {
    answers_as_recorded("appkit-defaults");
}

/// 書き換えられる文字列と、文字列の範囲の操作 (kikizake の `mac/objc/appkit-string.m` と同じ源)。
#[test]
fn mutable_strings_answer_as_recorded() {
    answers_as_recorded("appkit-string");
}

/// 定数の文字列と矩形の関数 (kikizake の `mac/objc/appkit-constants.m` と同じ源)。
#[test]
fn constants_and_rects_answer_as_recorded() {
    answers_as_recorded("appkit-constants");
}

/// ランタイムの関数・弱い参照・property の読み書き (kikizake の `mac/objc/appkit-runtime.m` と同じ源)。
#[test]
fn the_runtime_answers_as_on_macos() {
    answers_as_recorded("appkit-runtime");
}

/// 実機にはあるシステムのクラスは「無い」と答えず、名前を付けて止まる。
#[test]
fn runtime_questions_outside_the_records_stop() {
    stops_naming("runtime-system", b"NSTask");
}

/// データ・誤り・番号の集合・ロック (kikizake の `mac/objc/appkit-data.m` と同じ源)。
#[test]
fn data_locks_and_indexes_answer_as_recorded() {
    answers_as_recorded("appkit-data");
}

/// CoreFoundation の定数とゾーンと時計の関数 (kikizake の `mac/objc/appkit-cfconstants.m` と同じ源)。
#[test]
fn core_foundation_functions_answer_as_recorded() {
    answers_as_recorded("appkit-cfconstants");
}

/// 作っていないゾーンは返せない。
#[test]
fn recycling_an_unmade_zone_stops() {
    let (end, out) = runs::execute(&build("zone-unmade", false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!((end, out), (End::Unsupported(Unsupported::Messaging(Messaging::Argument)), Vec::new()));
}

/// 一つのスレッドが持っているロックを待つと終わらないので、名前を付けて止まる。
#[test]
fn waiting_for_a_held_lock_stops() {
    let (end, out) = runs::execute(&build("lock-waiting", false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!((end, out), (End::Unsupported(Unsupported::Messaging(Messaging::Argument)), Vec::new()));
}

/// メソッドの無いクラスも取り込めて、知らないメッセージは名前を付けて止まる。
#[test]
fn a_class_without_methods_stops_by_the_message() {
    stops_naming("bare-class", b"defaultManager");
}

/// `program` は、`name` を知らないと名前を付けて止まる。
fn stops_naming(program: &str, name: &[u8]) {
    let (end, out) = runs::execute(&build(program, false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!((end, out), (End::Unsupported(Unsupported::Messaging(Messaging::Framework(Name::new(name)))), Vec::new()));
}
