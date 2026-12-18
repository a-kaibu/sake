//! モジュールの資源は `Windows::resources_of` だけが引く (crates/sake/src/win/user32/resource.rs)。資源の関数
//! (`LoadImageA`・`LoadStringA`) がそれぞれ実行ファイルと DLL の資源を引き分けると、hInstance の扱い
//! (NULL は実行ファイル、どのモジュールでもないハンドル) が関数ごとにずれる。
//!
//! crates/sake/src の resource.rs の外で、`image_resources` と `.resources` を読まない (置くときの代入と
//! 宣言を除く)。

use crate::{Repo, Report, Rule};

/// 引いてよいファイル。
const HOME: &str = "crates/sake/src/win/user32/resource.rs";

/// 置くときの代入と宣言 (読まない行)。
const ALLOWED: [&str; 4] = [
    "    pub(in crate::win) image_resources: Option<crate::pe::Resources>,",
    "                image_resources: None,",
    "        win.core.image_resources = core::mem::take(&mut image.resources);",
    "        let resources = core::mem::take(&mut image.resources);",
];

/// 資源を引くのは `resources_of` だけ。
pub fn resource_lookup(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        if path == HOME {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") || ALLOWED.contains(&line) {
                continue;
            }
            if line.contains("image_resources") || line.contains("loaded.resources") || line.contains("module.resources") {
                report.add(path, at.saturating_add(1), "モジュールの資源は Windows::resources_of で引く (hInstance の扱いを関数ごとにずらさない)");
            }
        }
    }
}

/// 自己試験: 別の所で実行ファイルの資源を直に読む。
fn read_directly(repo: &mut Repo) {
    repo.append("crates/sake/src/win/kernel32/dynamic.rs", "\nfn _peek(win: &Windows) -> bool { win.core.image_resources.is_some() }\n");
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 1] = [read_directly];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "resource-lookup",
    kind: crate::Kind::Pin,
    about: "モジュールの資源は Windows::resources_of だけが引く",
    check: resource_lookup,
    breaks: &BREAKS,
};
