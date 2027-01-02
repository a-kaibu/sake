//! 古い関数の表にも、計測できない V8 にも、変更した入力を使う照合を落とさない。

use super::*;
use crate::change::{File, edit};
use crate::map::{map, test};
use crate::pick::Choice;
use crate::reach::Reach;
use crate::repo::repo;
use crate::suite::{Picked, select};

const DEFAULT: &str = "sake::guests alpha::the_default_host_matches_windows";
const NATIVE: &str = "sake-linux::native programs::cat_copies_like_linux";

/// 表には Windows の偽ホストと Linux の実機の照合だけ。残りの試験は表の後に足したものとする。
fn chosen(paths: &[&str]) -> Picked {
    picked(paths.iter().map(|path| edit(path, Some("a"), Some("b"))).collect())
}

fn picked(files: Vec<File>) -> Picked {
    let repo = repo(&[
        ("guest/guests.toml", "[[guest]]\nname = \"alpha\"\ngolden = true\n"),
        ("guest/alpha.rc", "7 BITMAP \"images/four.bmp\"\n"),
        ("crates/sake/Cargo.toml", ""),
        ("crates/sake/tests/guests.rs", ""),
        ("crates/sake/tests/pe_object.rs", "use sake_testkit::x64::SHAPE;"),
        ("crates/sake-linux/Cargo.toml", ""),
        ("crates/sake-linux/tests/native/main.rs", "use sake_testkit::linux;"),
        ("crates/sake-mac/Cargo.toml", ""),
        ("crates/sake-mac/tests/messaging.rs", "let path = root.join(\"guest/mac/golden\");"),
        ("crates/sake-mac/tests/macos.rs", "let files = sake_testkit::mac::files();"),
        ("crates/sake-mac/tests/dynamic.rs", ""),
        ("crates/sake-wasm/Cargo.toml", ""),
        ("crates/sake-wasm/tests/differential/main.rs", ""),
        ("crates/sake-mac-core/Cargo.toml", ""),
        ("crates/sake-mac-core/src/lib.rs", ""),
        ("crates/sake-cli/Cargo.toml", ""),
        ("crates/sake-cli/tests/agent.rs", "let x = sake_testkit::linux::XWINDOW;"),
        ("crates/sake-node/Cargo.toml", ""),
        ("crates/sake-node/tests/node.rs", "let data = sake_testkit::ALPHA_GOLDEN;"),
        ("crates/sake-node/tests/linux.rs", "use sake_testkit::linux::{self as i386, arm64};"),
        ("crates/sake-node/tests/mac.rs", "let files = sake_testkit::mac::files();"),
    ]);
    let table = map(&[(DEFAULT, &[]), (NATIVE, &[])]);
    let Ok(Choice::Some(picked)) = select(&Change { files }, Some(&table), &repo, Reach::Main) else { panic!("試験を選べない") };
    picked
}

fn whole(picked: &Picked) -> BTreeSet<&str> {
    picked.fresh.iter().filter(|(_, part)| *part == Part::Whole).map(|(binary, _)| binary.as_str()).collect()
}

#[test]
fn windows_record_and_resource_reach_the_fake_host_and_v8() {
    for path in ["guest/alpha.golden", "guest/images/four.bmp"] {
        let picked = chosen(&[path]);
        assert!(picked.known.contains(&test(DEFAULT)), "{path}");
        assert_eq!(whole(&picked), BTreeSet::from(["sake-node::node"]), "{path}");
    }
    assert_eq!(whole(&chosen(&["guest/x64/shape.rc"])), BTreeSet::from(["sake::pe_object"]));
}

#[test]
fn a_changed_instruction_runs_every_comparison_of_ends() {
    for package in ["sake-x64", "sake-cpu", "sake-ssa"] {
        let picked = chosen(&[&format!("crates/{package}/src/exec.rs")]);
        assert_eq!(whole(&picked), BTreeSet::from(["sake-linux::native", "sake-mac::dynamic", "sake-mac::macos", "sake-wasm::differential"]), "{package}");
    }
    assert!(whole(&chosen(&["crates/sake-x64/tests/iced.rs"])).is_empty());
}

#[test]
fn a_dedicated_comparison_can_share_a_name_with_other_guests_in_a_different_crate() {
    let repo = repo(&[
        ("guest/guests.toml", "[[guest]]\nname = \"alpha\"\ngolden = true\nown = true\ntests = \"matrix\"\n"),
        ("crates/sake/Cargo.toml", ""),
        ("crates/sake/tests/guests.rs", ""),
        ("crates/sake-draw/Cargo.toml", ""),
        ("crates/sake-draw/tests/matrix.rs", ""),
        ("crates/sake-guestbuild/Cargo.toml", ""),
        ("crates/sake-guestbuild/tests/records.rs", ""),
    ]);
    for (name, expected) in [("alpha", vec!["sake-draw::matrix", "sake-guestbuild::records"]), ("unlisted", vec!["sake-guestbuild::records"])] {
        let files = vec![edit(&format!("guest/{name}.golden"), None, Some("a"))];
        let Ok(Choice::Some(picked)) = select(&Change { files }, Some(&map(&[])), &repo, Reach::Main) else { panic!("試験を選べない") };
        assert_eq!(whole(&picked), expected.into_iter().collect());
        assert_eq!(picked.len(), whole(&picked).len());
    }
}

#[test]
fn a_first_japanese_record_runs_the_test_it_makes() {
    let module = ("sake::guests".to_owned(), Part::Module("alpha".to_owned()));
    assert!(picked(vec![edit("guest/alpha.ja-golden", None, Some("a"))]).fresh.contains(&module));
    assert!(!chosen(&["guest/alpha.ja-golden"]).fresh.contains(&module));
}

#[test]
fn a_guest_newly_compared_when_translated_runs_that_test_too() {
    let repo = repo(&[("guest/guests.toml", "[[guest]]\nname = \"alpha\"\ngolden = true\ntranslated = \"Western\"\n"), ("crates/sake/Cargo.toml", ""), ("crates/sake/tests/guests.rs", ""), ("crates/sake/tests/translated.rs", "")]);
    let files = vec![edit("guest/guests.toml", Some("[[guest]]\nname = \"alpha\"\ngolden = true\n"), Some(repo.text("guest/guests.toml")))];
    let Ok(Choice::Some(picked)) = select(&Change { files }, Some(&map(&[(DEFAULT, &[])])), &repo, Reach::Main) else { panic!("試験を選べない") };
    assert!(picked.fresh.contains(&("sake::translated".to_owned(), Part::Module("alpha".to_owned()))));
}

#[test]
fn linux_guest_reaches_the_native_cli_and_v8_tests() {
    let picked = chosen(&["guest/linux/cat.c"]);
    assert!(picked.known.contains(&test(NATIVE)));
    assert_eq!(whole(&picked), BTreeSet::from(["sake-cli::agent", "sake-node::linux"]));
}

#[test]
fn macos_records_reach_the_consumers_of_each_format() {
    for path in ["guest/mac/objc.m", "guest/mac/golden/objc.exit", "guest/mac/golden/objc.stdout", "guest/mac/libobjc.tbd"] {
        assert_eq!(whole(&chosen(&[path])), BTreeSet::from(["sake-mac::messaging"]), "{path}");
    }
    let strings = chosen(&["guest/mac/golden/strings.stdout"]);
    assert!(strings.fresh.iter().any(|(binary, _)| binary == "sake-mac-core"));
    let programs = chosen(&["crates/sake-macho/tests/macos/answers.txt"]);
    assert_eq!(whole(&programs), BTreeSet::from(["sake-mac::macos", "sake-node::mac"]));
}

#[test]
fn simultaneous_edits_select_the_union_without_other_systems() {
    let picked = chosen(&["guest/images/four.bmp", "guest/alpha.golden", "guest/mac/golden/objc.exit"]);
    assert_eq!(whole(&picked), BTreeSet::from(["sake-mac::messaging", "sake-node::node"]));
    assert_eq!(picked.known, BTreeSet::from([test(DEFAULT)]));
    assert!(chosen(&["guest/nothing.c"]).is_empty());
}

#[test]
fn editing_translated_fixture_policy_runs_the_entire_translated_binary() {
    let repo = repo(&[
        ("guest/guests.toml", "[[guest]]\nname = \"alpha\"\ngolden = true\ntranslated = \"Western\"\n"),
        ("crates/sake/Cargo.toml", ""),
        ("crates/sake/tests/translated.rs", ""),
        ("crates/sake-ci/Cargo.toml", ""),
        ("crates/sake-ci/src/lib.rs", ""),
    ]);
    let map = map(&[]);
    let whole = ("sake::translated".to_owned(), Part::Whole);
    for path in [
        "crates/sake-ci/src/guests.rs",
        "crates/sake-ci/src/suite/fixtures.rs",
        "crates/sake-ci/src/suite/fixtures/translated.rs",
        "crates/sake-ci/src/suite/fixtures/translated/new.rs",
        "crates/sake-ci/src/scope.rs",
    ] {
        let change = Change { files: vec![edit(path, Some("fn old() {}"), Some("fn new() {}"))] };
        let Ok(Choice::Some(picked)) = select(&change, Some(&map), &repo, Reach::Main) else { panic!("試験を選べない") };
        assert_eq!(picked.fresh.contains(&whole), !path.ends_with("scope.rs"), "{path}");
    }
}

/// フォントの一覧を変えた PR は、並ぶ族を確かめる試験を走らせる (#3442 の後、main で落ちた)。
#[test]
fn a_new_font_reaches_the_family_listing() {
    for path in ["crates/sake-ci/src/fonts.rs", "crates/sake-guestbuild/src/fonts.rs"] {
        assert!(chosen(&[path]).fresh.contains(&("sake::guests".to_owned(), Part::Module("listed".to_owned()))), "{path}");
    }
}
