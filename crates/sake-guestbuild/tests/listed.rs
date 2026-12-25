//! ゲストの一覧の欄と、記録・試験のファイルの有無が合うことを確かめる ([`sake_guestbuild::guests::read`])。

use std::fs;

use sake_harness::Scratch;

/// 自分で golden を比べるゲストの試験は、どの crate にあってもよく、どこにも無ければ拒む。
#[test]
fn an_own_guest_needs_its_test_in_any_crate() {
    let scratch = Scratch::new("listed guests").unwrap();
    let (guest, tests) = (scratch.join("guest"), scratch.join("crates/part/tests"));
    fs::create_dir(&guest).unwrap();
    fs::create_dir_all(&tests).unwrap();
    fs::write(guest.join("guests.toml"), "[[guest]]\nname = \"one\"\nabout = \"x\"\ngolden = true\nown = true\n").unwrap();
    fs::write(guest.join("one.golden"), "").unwrap();
    let names = || sake_guestbuild::guests::read(&guest).map(|list| list.into_iter().map(|guest| guest.name).collect::<Vec<_>>());
    assert!(names().is_err_and(|error| error.contains("tests/one.rs")));
    fs::write(tests.join("one.rs"), "").unwrap();
    assert_eq!(names(), Ok(vec!["one".to_owned()]));
}
