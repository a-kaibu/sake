//! 試験の入力を書き出すコマンドは、同じ crate のライブラリを使うだけの試験からは呼ばれない。

use std::collections::{BTreeMap, BTreeSet};

use sake_ci::change::{Change, File, Hunk};
use sake_ci::map::{Map, Test};
use sake_ci::pick::Choice;
use sake_ci::reach::Reach;
use sake_ci::repo::Repo;
use sake_ci::suite::{Picked, select};

const TOOL: &str = "crates/sake-testkit/src/bin/sake-guest.rs";
const LIB: &str = "crates/sake-testkit/src/lib.rs";

fn selected(path: &str, table: &Map) -> Result<Picked, String> {
    let text = |value: u32| Some(format!("fn write() {{\n    output({value});\n}}\n"));
    let file = File { path: path.to_owned(), old: text(1), new: text(2), hunks: vec![Hunk { old: 2..3, new: 2..3 }] };
    let mut repo = Repo::default();
    for name in [TOOL, LIB, "crates/sake-testkit/Cargo.toml", "crates/sake/Cargo.toml", "crates/sake/tests/guests.rs"] {
        repo.files.insert(name.to_owned(), Some(String::new()));
    }
    let Choice::Some(picked) = select(&Change { files: vec![file] }, Some(table), &repo, Reach::Main)? else { return Err("全てを選んだ".to_owned()) };
    Ok(picked)
}

#[test]
fn an_unmapped_command_does_not_select_every_library_user() {
    let mut reached: BTreeMap<Test, BTreeSet<String>> = (0..40).map(|n| {
        let test = Test { binary: "sake::guests".to_owned(), name: format!("guest{n}::any_working_host_matches_windows") };
        (test, [format!("{LIB}|write")].into())
    }).collect();
    let table = Map::new(&reached).unwrap();
    assert_eq!(selected(LIB, &table).unwrap().known.len(), reached.len());
    assert!(selected(TOOL, &table).unwrap().known.len() < reached.len());
    let user = Test { binary: "sake-testkit::bin/sake-guest".to_owned(), name: "writes".to_owned() };
    reached.insert(user.clone(), [format!("{TOOL}|write")].into());
    assert!(selected(TOOL, &Map::new(&reached).unwrap()).unwrap().known.contains(&user));
}
