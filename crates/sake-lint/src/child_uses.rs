//! 同じファイルで宣言した子の module からの `use` は `self::` から書く (`use self::queue::Queue;`)。
//!
//! 契約の検査器 (kome-contract) は `use` の根の名前が crate の名前でも `crate`・`self`・`super` でもなければ
//! 範囲の外の crate から取り込んだ名前とみなし、その型の欄を読まない。子の失敗が見えなくなる:
//! user32 の `Queue` を `queue.rs` へ移して `pub use queue::Queue;` と書いたとき、`queue.posted` の
//! `VecDeque` が読めなくなり、`User::take_posted` の「拒む」が誤って違反と出た (逆の向きなら黙って通る)。

use crate::{Repo, Report, Rule};

/// 字下げの無い `mod name;`・`mod name {` の行が宣言する module の名前 (`pub`・`pub(crate)` などの可視性も読む)。
pub(crate) fn declared_module(line: &str) -> Option<&str> {
    let name = after_visibility(line)?.strip_prefix("mod ")?.trim_start();
    let end = name.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
    let after = name.get(end..)?.trim_start();
    (end > 0 && (after.starts_with(';') || after.starts_with('{'))).then(|| name.get(..end)).flatten()
}

/// 行の頭の可視性 (`pub`・`pub(crate)` など) の後。字下げした行 (関数の中の `mod` と `use`。そこでは
/// `self::` が関数の外の module を指す) は読まない。
fn after_visibility(line: &str) -> Option<&str> {
    if line.starts_with(char::is_whitespace) {
        return None;
    }
    let Some(after) = line.strip_prefix("pub") else {
        return Some(line);
    };
    let after = after.trim_start();
    match after.strip_prefix('(') {
        Some(inner) => Some(inner.split_once(')')?.1.trim_start()),
        None => Some(after),
    }
}

/// `use name::…`・`pub use name::…` の行の根の名前。
fn use_root(line: &str) -> Option<&str> {
    let path = after_visibility(line)?.strip_prefix("use ")?.trim_start();
    path.split_once("::").map(|(root, _)| root.trim())
}

/// 子の module からの `use` を `self::` から書く。
pub fn child_uses(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", ".rs") {
        let modules: Vec<&str> = text.lines().filter_map(declared_module).collect();
        if modules.is_empty() {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if let Some(root) = use_root(line)
                && modules.contains(&root) {
                    report.add(path, at.saturating_add(1), format!("子の module `{root}` からの `use` は `self::{root}::…` と書く (根が crate の名前に見えると契約の検査器が型の欄を読まない)"));
                }
        }
    }
}

/// 自己試験: 子の module から `self::` 無しで取り込む。
pub(crate) fn bare_child_use(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/mod.rs", |text| text.replacen("pub use self::queue::{Queue, Queues};", "pub use queue::{Queue, Queues};", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "child-uses",
    kind: crate::Kind::Structure,
    about: "同じファイルで宣言した子の module からの use は self:: から書く (契約の検査器が範囲の外の crate とみなさないように)",
    check: child_uses,
    breaks: &[bare_child_use],
};

#[cfg(test)]
mod tests {
    use super::{declared_module, use_root};

    #[test]
    fn modules_and_roots_are_read() {
        assert_eq!(declared_module("pub(crate) mod sent;"), Some("sent"));
        assert_eq!(declared_module("mod queue {"), Some("queue"));
        assert_eq!(declared_module("// mod queue;"), None);
        assert_eq!(declared_module("    mod slices {"), None);
        assert_eq!(use_root("pub use queue::Queue;"), Some("queue"));
        assert_eq!(use_root("pub(in crate::win) use self::queue::Queue;"), Some("self"));
        assert_eq!(use_root("use std::fmt;"), Some("std"));
    }
}
