//! architecture.toml の決まりの試験。

use crate::tests::found;

/// 一つの component `a` の表。`rows` を足す。
fn table(rows: &str) -> String {
    let empty = |key: &str| if rows.contains(key) { String::new() } else { format!("{key} = []\n") };
    let keys = ["dependencies", "host_io", "io_paths", "real_time", "thread_locals", "process_globals"].map(empty).concat();
    format!("[component.a]\nabout = \"a\"\nunsafe = false\n{keys}{rows}")
}

/// `a` の `src/lib.rs` に `text` を書いて、規則 `id` を当てる。
fn in_lib(id: &str, rows: &str, text: &str) -> Vec<String> {
    found(id, &[("architecture.toml", &table(rows)), ("crates/a/Cargo.toml", "[package]\n"), ("crates/a/src/lib.rs", text)])
}

#[test]
fn a_standard_btree_in_a_shipped_crate_is_found() {
    let keys = |name: &str| table("").replace("component.a", &format!("component.{name}"));
    let architecture = [keys("sake-node"), keys("shipped"), keys("tool"), keys("chosen"), keys("waiting"), keys("program")].concat();
    let node = "[dependencies]\n[target.'cfg(unix)'.dependencies]\nshipped.workspace = true\nchosen = { workspace = true, optional = true }\n[dev-dependencies]\ntool.workspace = true\n";
    let used = "use std::collections::{BTreeMap, VecDeque};\nfn f() -> alloc::collections::btree_set::IntoIter<u8> { todo() }\n";
    let files = [
        ("architecture.toml", architecture.as_str()),
        ("crates/sake-node/Cargo.toml", node),
        ("crates/shipped/Cargo.toml", "[package]\n"),
        ("crates/shipped/src/lib.rs", used),
        ("crates/shipped/build.rs", used),
        ("crates/tool/Cargo.toml", "[package]\n"),
        ("crates/tool/src/lib.rs", used),
        ("crates/chosen/Cargo.toml", "[package]\n"),
        ("crates/chosen/src/lib.rs", used),
        ("crates/waiting/Cargo.toml", "[package]\n"),
        ("crates/waiting/src/lib.rs", used),
        ("crates/program/Cargo.toml", "[package]\n"),
        ("crates/program/src/lib.rs", used),
        ("crates/program/src/main.rs", used),
    ];
    // 誰も使っていない部品 waiting は見る。実行ファイルの program と、試験だけが使う tool は見ない。
    let places = ["crates/waiting/src/lib.rs:1", "crates/waiting/src/lib.rs:2", "crates/shipped/src/lib.rs:1", "crates/shipped/src/lib.rs:2"];
    assert_eq!(found("shipped-btree", &files), places);
}

#[test]
fn a_table_out_of_order_is_found() {
    let both = format!("{}{}", table("").replace("component.a", "component.z"), table(""));
    let root = "[workspace.dependencies]\nzip = \"1\"\nsake-z = { path = \"z\" }\nsake = { path = \"s\" }\n";
    let files = [("architecture.toml", &*both), ("Cargo.toml", root), ("crates/a/Cargo.toml", "[package]\n"), ("crates/z/Cargo.toml", "[package]\n")];
    assert_eq!(found("dependencies", &files), ["architecture.toml:10", "Cargo.toml:4"]);
}

#[test]
fn a_dependency_outside_the_table_is_found_in_every_kind_of_section() {
    let manifest = "[dependencies]\nb.workspace = true\nc = \"1\"\n[target.'cfg(unix)'.dependencies]\nd = \"1\"\n[target.'cfg(unix)'.dependencies.e]\nversion = \"1\"\n[dev-dependencies]\nf = \"1\"\n";
    let files = [("architecture.toml", &*table("dependencies = [\"b\"]\n")), ("crates/a/Cargo.toml", manifest), ("crates/a/src/main.rs", ""), ("crates/z/Cargo.toml", "")];
    assert_eq!(found("dependencies", &files), ["crates/a/Cargo.toml:3", "crates/a/Cargo.toml:5", "crates/a/Cargo.toml:6", "crates/z/Cargo.toml:1", "crates/a/src/main.rs:1"]);
}

#[test]
fn a_product_that_depends_on_a_test_only_crate_is_found() {
    let named = |name: &str, rows: &str| table(rows).replace("component.a", &format!("component.{name}"));
    let architecture = [
        named("product", "dependencies = [\"testing\"]\n"),
        named("testing", "test_only = true\n"),
        named("tool", "dependencies = [\"testing\"]\ntest_only = true\n"),
    ]
    .concat();
    let normal = "[dependencies]\ntesting.workspace = true\n";
    let files = [
        ("architecture.toml", architecture.as_str()),
        ("crates/product/Cargo.toml", normal),
        ("crates/testing/Cargo.toml", "[package]\n"),
        ("crates/tool/Cargo.toml", normal),
    ];
    assert_eq!(found("dependencies", &files), ["crates/product/Cargo.toml:2"]);
}

#[test]
fn host_io_is_found_through_aliases_macros_methods_and_foreign_functions() {
    let text = "use std as p;\nfn f() { p::fs::read(1); }\nfn g() { println!(); }\nfn h(x: &X) -> bool { x.exists() }\nextern \"C\" { fn i(); }\n// std::fs\n";
    assert_eq!(in_lib("host-io", "", text), ["crates/a/src/lib.rs:2", "crates/a/src/lib.rs:3", "crates/a/src/lib.rs:4", "crates/a/src/lib.rs:5"]);
    assert_eq!(in_lib("host-io", "host_io = [\"src/lib.rs\", \"src/gone.rs\"]\nio_paths = []\n", "fn f() { std::fs::read(1); }"), ["architecture.toml:1"]);
}

#[test]
fn real_time_and_mutable_globals_are_found_outside_their_files() {
    assert_eq!(in_lib("real-time", "", "use std::time::Instant;\n"), ["crates/a/src/lib.rs:1"]);
    assert_eq!(in_lib("real-time", "real_time = [\"src/lib.rs\"]\n", "use std::time::Instant;\n"), [""; 0]);
    let globals = "thread_local! { static A: u8 = 0; }\nstatic B:\n    Mutex<u8> = Mutex::new(0);\nstatic C: u8 = 0;\n";
    assert_eq!(in_lib("mutable-globals", "", globals), ["crates/a/src/lib.rs:1", "crates/a/src/lib.rs:2"]);
    assert_eq!(in_lib("mutable-globals", "thread_locals = [\"src/lib.rs\"]\n", globals), ["crates/a/src/lib.rs:2"]);
}
