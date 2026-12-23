//! 規則 `ship-wasm`: 配る sake_node.wasm (Cargo.toml の `[profile.ship]`、scripts/ci/ship.sh) は、全体を一つに最適化し、
//! 関数の名前を外し、短い番号で書く。プロファイルに使う release には名前を残す。測った表を十六進の文字のまま埋め込まない。
//!
//! 大きさの上限と、release と同じに動くことは、毎朝の scripts/ci/ship.sh が確かめる。

use crate::{Repo, Report, Rule};

/// 作り方の置き場。
const MANIFEST: &str = "Cargo.toml";
/// 配る wasm を作って確かめる台本。
const SCRIPT: &str = "scripts/ci/ship.sh";
/// `[profile.ship]` に要る行。
const PROFILE: [&str; 4] = ["inherits = \"release\"", "lto = \"fat\"", "codegen-units = 1", "strip = \"symbols\""];
/// 台本に要る断片。
const STEPS: [(&str, &str); 4] = [
    ("--profile ship", "配る wasm を [profile.ship] で作っていない"),
    ("link-arg=--compress-relocations", "番号と番地を短く書いていない (約 0.4 MB 大きくなる)"),
    ("bytes.length > Number(limit)", "大きさを上限と比べていない"),
    ("guest/headless.golden", "配る wasm を動かして golden と比べていない"),
];

/// `manifest` の表 `[name]` の行 (次の表の前まで)。
fn table<'a>(manifest: &'a str, name: &str) -> impl Iterator<Item = &'a str> {
    let head = format!("[{name}]");
    manifest.lines().skip_while(move |line| line.trim() != head).skip(1).take_while(|line| !line.starts_with('['))
}

/// 配る wasm の作り方と、埋め込む表の形を確かめる。
fn ship_wasm(repo: &Repo, report: &mut Report) {
    let manifest = repo.text(MANIFEST);
    for line in PROFILE {
        if !table(manifest, "profile.ship").any(|found| found.trim() == line) {
            report.add(MANIFEST, 1, format!("[profile.ship] に `{line}` が無い: 配る wasm が大きくなる"));
        }
    }
    if table(manifest, "profile.release").any(|line| line.trim().starts_with("strip")) {
        report.add(MANIFEST, 1, "[profile.release] が名前を外している: node/prof.mjs と --cpu-prof が関数の名前を引けない (外すのは [profile.ship] だけ)");
    }
    let script = repo.text(SCRIPT);
    for (step, why) in STEPS {
        if !script.contains(step) {
            report.add(SCRIPT, 1, why);
        }
    }
    for (path, text) in repo.under("crates/", ".rs") {
        // 規則の自己試験の文字列と、wasm に入らない試験のコード。
        if path.starts_with("crates/sake-lint/") || path.ends_with("/tests.rs") || path.contains("/tests/") {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if line.contains("include_str!(") && line.contains(".hex\"") {
                report.add(path, at.saturating_add(1), "十六進の文字の表をそのまま埋め込んでいる (wasm の中で倍の大きさになる): build.rs でバイト列にして include_bytes! で埋め込む");
            }
        }
    }
}

/// 標準の対応表と集合を使う行の番号と、その名前。`use …::collections::{…}` は複数行にまたがってもよい。
fn standard_tables(text: &str) -> Vec<(usize, &'static str)> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices("collections::") {
        let Some(rest) = text.get(at.saturating_add("collections::".len())..) else { continue };
        let names = match rest.strip_prefix('{') {
            Some(list) => list.split('}').next().unwrap_or(list),
            None => rest.split(|next: char| !next.is_ascii_alphanumeric() && next != '_').next().unwrap_or(rest),
        };
        for name in ["BTreeMap", "BTreeSet", "btree_map", "btree_set"] {
            if names.split(|next: char| !next.is_ascii_alphanumeric() && next != '_').any(|word| word == name) {
                found.push((text.get(..at).map_or(1, |before| before.matches('\n').count().saturating_add(1)), name));
            }
        }
    }
    found
}

/// 配る wasm に入る crate (sake-node から依存をたどって届くもの) が、標準の対応表を使わない。
fn ship_tables(repo: &Repo, report: &mut Report) {
    let components = crate::arch::components(repo, report);
    for name in crate::arch::reachable(&components, "sake-node") {
        // 実行ファイルになるのは build.rs などが使う開発の道具で、wasm に入らない。
        let Some(component) = components.iter().find(|component| component.name == name && !component.executable) else { continue };
        for (path, text) in repo.under(&format!("{}src/", component.root()), ".rs") {
            // 試験は wasm に入らず、標準の表を手本にも使う。
            if path.ends_with("/tests.rs") || path.contains("/tests/") {
                continue;
            }
            let product = text.split("#[cfg(test)]\nmod tests {").next().unwrap_or(text);
            for (line, name) in standard_tables(product) {
                report.add(path, line, format!("配る wasm に入る crate が標準の {name} を使っている: 型の組ごとに B 木のコードが作り直されて大きくなる。sake_ordered の同じ名前の型を使う"));
            }
        }
    }
}

/// 自己試験: 標準の対応表を一行で持ち込む。
fn standard_map_used(repo: &mut Repo) {
    repo.append("crates/sake/src/win/user32/msgstate.rs", "use std::collections::BTreeMap;\n");
}

/// 自己試験: 他の型に並べて、行をまたいで持ち込む。
fn standard_set_listed(repo: &mut Repo) {
    repo.append("crates/sake-files/src/pipe.rs", "use std::collections::{\n    VecDeque,\n    BTreeSet,\n};\n");
}

/// 自己試験: `std` の無い crate が `alloc` から、`use` を書かずに使う。
fn alloc_map_named(repo: &mut Repo) {
    repo.append("crates/sake-ssa/src/exact.rs", "type Known = alloc::collections::BTreeMap<u32, u32>;\n");
}

/// 規則: 対応表。
pub(crate) const TABLES: Rule = Rule {
    id: "ship-tables",
    kind: crate::Kind::Structure,
    about: "配る wasm に入る crate (architecture.toml で sake-node から届くもの) の対応表と集合は sake_ordered の BTreeMap・BTreeSet (標準の B 木は型の組ごとにコードが作り直されて大きい)",
    check: ship_tables,
    breaks: &[standard_map_used, standard_set_listed, alloc_map_named],
};

/// 自己試験: 配る版の名前を外さない。
fn ship_keeps_names(repo: &mut Repo) {
    repo.edit(MANIFEST, |text| text.replacen("strip = \"symbols\"\n", "", 1));
}

/// 自己試験: 配る版を crate ごとに最適化する。
fn ship_splits_units(repo: &mut Repo) {
    repo.edit(MANIFEST, |text| text.replacen("lto = \"fat\"\ncodegen-units = 1\n", "", 1));
}

/// 自己試験: release の名前も外す。
fn release_loses_names(repo: &mut Repo) {
    repo.append(MANIFEST, "[profile.release]\nstrip = \"symbols\"\n");
}

/// 自己試験: 番号を短く書かない。
fn ship_pads_indices(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(" -- -C link-arg=--compress-relocations", "", 1));
}

/// 自己試験: 大きさを確かめない。
fn ship_size_unchecked(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen("bytes.length > Number(limit)", "false", 1));
}

/// 自己試験: 十六進の文字の表を埋め込む。
fn hex_text_embedded(repo: &mut Repo) {
    repo.append("crates/sake/src/win/gdi32/regions/elliptic.rs", "const TEXT: &str = include_str!(\"elliptic40.hex\");\n");
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "ship-wasm",
    kind: crate::Kind::Structure,
    about: "配る sake_node.wasm は [profile.ship] と scripts/ci/ship.sh で名前を外して作り、大きさと動きを確かめる。release には名前を残し、十六進の文字の表を埋め込まない",
    check: ship_wasm,
    breaks: &[ship_keeps_names, ship_splits_units, release_loses_names, ship_pads_indices, ship_size_unchecked, hex_text_embedded],
};
