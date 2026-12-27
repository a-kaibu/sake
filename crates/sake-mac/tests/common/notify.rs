//! `NSNotificationCenter` の配り方。

use sake_mac::end::End;

use super::runs::execute;
use super::screen::build;

/// 登録した順に配り、二度の登録は二度届き、相手の指定は同じ相手だけを通し、外すと届かない。
#[test]
fn notifications_reach_observers_as_recorded() {
    let heard = |who: &str, name: &str, object: u8| format!("{who} heard {name}: window {} other {object} info 0\n", 1 - object);
    let moved = "NSWindowDidMoveNotification";
    let all = [heard("second", moved, 0), heard("first", moved, 0), heard("second", moved, 0)].concat();
    let with = [heard("second", moved, 1), heard("first", moved, 1), heard("second", moved, 1)].concat();
    let resized = heard("first", "NSWindowDidResizeNotification", 1);
    let first = heard("first", moved, 0);
    let expected = format!("same center 1\nname: NSWindowDidDeminiaturizeNotification\nobserver held 1 then 1\npost to all\n{all}post with an object\n{with}post filtered, wrong object\npost filtered, right object\n{resized}post after removing second\n{first}post after removing both\n");
    let (end, out) = execute(&build("notify", false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!((end, String::from_utf8_lossy(&out).into_owned()), (End::Exited(0), expected));
}
