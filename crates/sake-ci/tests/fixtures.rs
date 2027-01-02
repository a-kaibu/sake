//! 実際のゲストの材料だけを変えたら、変更の検査がどの照合を選ぶか。

use std::fs;
use std::path::Path;

use sake_ci::change::{Change, File};
use sake_ci::guests::compared;
use sake_ci::map::Map;
use sake_ci::pick::Choice;
use sake_ci::reach::Reach;
use sake_ci::repo::Repo;
use sake_ci::suite::{Part, select};
use sake_guestbuild::tool::walk;

/// 実際の一覧、資源の宣言と各 OS の試験。関数の表は空にして、V8 と同じく計測結果無しで選ぶ。
#[test]
fn shared_bitmap_and_guest_inputs_reach_their_comparisons() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut repo = Repo::default();
    let add = |path: &Path| {
        let name = path.strip_prefix(&root).unwrap().to_str().unwrap().replace('\\', "/");
        let text = Repo::wanted(&name).then(|| fs::read_to_string(path).unwrap());
        (name, text)
    };
    for entry in fs::read_dir(root.join("guest")).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().is_some_and(|name| name == "guests.toml") || path.extension().is_some_and(|ext| ext == "rc") {
            let (name, text) = add(&path);
            repo.files.insert(name, text);
        }
    }
    for component in ["sake", "sake-guestbuild", "sake-mac", "sake-linux", "sake-node", "sake-cli"] {
        let dir = root.join("crates").join(component);
        let paths = walk(&dir.join("tests")).unwrap();
        repo.files.extend(paths.iter().filter(|path| path.is_file()).map(|path| add(path)).chain([add(&dir.join("Cargo.toml"))]));
    }
    let changed = ["guest/loadbitmap/four.bmp", "guest/headless.golden", "guest/mac/golden/objc.exit", "guest/linux/cat.c"];
    let files = changed.map(|path| File { path: path.to_owned(), old: None, new: Some(String::new()), hunks: vec![] });
    let change = Change { files: files.into() };
    let Choice::Some(native) = compared(&change, &repo).unwrap().native else { panic!("Windows の全件を選んだ") };
    // dialog400 は dialog.rc を経て同じ画像を使う。
    let Choice::Some(picked) = select(&change, Some(&Map::default()), &repo, Reach::Main).unwrap() else { panic!("全件を選んだ") };
    for name in ["dialog", "dialog400", "loadbitmap", "loadbitmapw", "oncedialog", "headless"] {
        assert!(native.contains(name), "実機の {name} が無い");
        assert_eq!(picked.fresh.contains(&("sake::guests".to_owned(), Part::Module(name.to_owned()))), name != "headless", "偽のホストの {name}");
    }
    for binary in ["sake::headless", "sake-guestbuild::records", "sake-mac::messaging", "sake-linux::native", "sake-cli::linux", "sake-node::node", "sake-node::linux"] {
        assert!(picked.fresh.contains(&(binary.to_owned(), Part::Whole)), "{binary} が無い");
    }
}
