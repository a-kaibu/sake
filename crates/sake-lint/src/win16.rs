//! 16 ビットのプログラムの関数の台帳 (docs/win16-apis.toml): win/win16/ の表の行、台帳、試験の三つが一致する。
//!
//! 16 ビットの Windows の実機の出力は無い。幅を変えて 32 ビットの関数を呼ぶ行は、その関数が実機で測った台帳 (docs/apis.toml・
//! docs/crt.toml) に在ることをオラクルにする。実装の無い 32 ビットの関数を呼ぶ行を表に置くと、止まるときに 16 ビットの名前が出ないので
//! 拒む。16 ビットにだけある動作は元の文書を持つ。どの関数も、試験 (crates/sake/tests/win16*.rs) が 16 ビットのプログラムから呼ぶ。

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::{Repo, Report, Rule};

/// 台帳。
pub(crate) const WIN16_TOML: &str = "docs/win16-apis.toml";
/// 表のある所。
const HOME: &str = "crates/sake/src/win/win16/";
/// 16 ビットのプログラムを走らせる試験 (win16.rs と win16gui.rs)。
const TESTS: &str = "crates/sake/tests/win16";
/// KERNEL の表のあるファイル (自己試験が壊す)。
const KERNEL_RS: &str = "crates/sake/src/win/win16/kernel.rs";

/// 台帳の一つの関数。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    module: String,
    pub(crate) name: String,
    contract: String,
    /// 呼ぶ 32 ビットの関数 (`<DLL>!<名前>`)。
    flat: Vec<String>,
    pub(crate) unsupported: Vec<String>,
    /// 16 ビットにだけある動作の元の文書。
    #[serde(default)]
    source: Option<String>,
}

/// 台帳の全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    api: Vec<Spanned<Entry>>,
}

/// 台帳の関数と、その見出しの行。
pub(crate) fn entries(repo: &Repo, report: &mut Report) -> Vec<(usize, Entry)> {
    let Some(ledger) = doc::load::<Ledger>(repo, WIN16_TOML, report) else { return Vec::new() };
    ledger.value.api.iter().map(|api| (ledger.line(api), api.get_ref().clone())).collect()
}

/// 表の一行。
#[derive(Debug, PartialEq, Eq)]
struct Row<'a> {
    module: String,
    name: &'a str,
    /// 幅だけを変えて呼ぶ 32 ビットの関数の名前。
    to: Option<&'a str>,
}

/// 表の行 `line` を読む。ファイル `path` の名前がモジュールの名前になる。
fn row<'a>(path: &str, line: &'a str) -> Option<Row<'a>> {
    let line = line.trim();
    let module = path.strip_prefix(HOME)?.strip_suffix(".rs")?.to_ascii_uppercase();
    let thunk = line.starts_with("thunk(\"") || line.starts_with("from(");
    if !thunk && !line.starts_with("own!(\"") && !line.starts_with("Api16 { module: \"") {
        return None;
    }
    let mut quoted = line.split('"').skip(1).step_by(2);
    let first = quoted.next()?;
    let name = if line.starts_with("Api16 {") { quoted.next()? } else { first };
    Some(Row { module, name, to: if thunk { quoted.next() } else { None } })
}

/// 表・台帳・試験を照らす。
fn agree(repo: &Repo, report: &mut Report) {
    let measured = crate::apis::ledger(repo, report);
    let measured: BTreeSet<String> = measured.iter().map(|(_, api)| api.name.clone()).chain(crate::crt::names(repo, report)).collect();
    let entries = entries(repo, report);
    let mut listed = BTreeSet::new();
    for (at, entry) in &entries {
        let shown = format!("{}!{}", entry.module, entry.name);
        if entry.contract.trim().is_empty() {
            report.add(WIN16_TOML, *at, format!("{shown} の contract が空"));
        }
        if entry.flat.is_empty() && entry.source.as_ref().is_none_or(|source| source.trim().is_empty()) {
            report.add(WIN16_TOML, *at, format!("{shown} は 32 ビットの関数を呼ばないのに source (元の文書) が無い"));
        }
        for flat in &entry.flat {
            if !flat.split_once('!').is_some_and(|(_, name)| measured.contains(name)) {
                report.add(WIN16_TOML, *at, format!("{shown} の呼ぶ {flat} が docs/apis.toml にも docs/crt.toml にも無い"));
            }
        }
        if !listed.insert((entry.module.clone(), entry.name.clone())) {
            report.add(WIN16_TOML, *at, format!("{shown} を重複して登録している"));
        }
    }
    let tests: Vec<&str> = repo.under(TESTS, ".rs").map(|(_, text)| text).collect();
    let mut table = BTreeSet::new();
    for (path, text) in repo.under(HOME, ".rs") {
        for (at, line) in text.lines().enumerate() {
            let Some(Row { module, name, to }) = row(path, line) else { continue };
            let at = at.saturating_add(1);
            if !table.insert((module.clone(), name.to_owned())) {
                report.add(path, at, format!("{module}!{name} が表に重複している"));
            }
            match entries.iter().find(|(_, entry)| entry.module == module && entry.name == name) {
                None => report.add(path, at, format!("{module}!{name} が {WIN16_TOML} に無い")),
                Some((_, entry)) => {
                    if let Some(to) = to.filter(|to| !entry.flat.iter().any(|flat| flat.split_once('!').is_some_and(|(_, name)| name == *to))) {
                        report.add(path, at, format!("{module}!{name} の呼ぶ {to} が {WIN16_TOML} の flat に無い"));
                    }
                }
            }
            if !tests.iter().any(|text| text.contains(&format!("\"{name}\""))) {
                report.add(path, at, format!("{module}!{name} を {TESTS}*.rs が呼ばない"));
            }
        }
    }
    if table.is_empty() {
        report.add(KERNEL_RS, 1, "16 ビットの関数の表を読めない");
    }
    for (at, entry) in &entries {
        if !table.contains(&(entry.module.clone(), entry.name.clone())) {
            report.add(WIN16_TOML, *at, format!("{}!{} は表に無い", entry.module, entry.name));
        }
    }
}

/// 規則 win16-ledger と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "win16-ledger",
    kind: crate::Kind::Ledger,
    about: "16 ビットの関数の表 (win/win16/) と docs/win16-apis.toml が一致し、呼ぶ 32 ビットの関数は実機で測った台帳に在り、tests/win16*.rs が全てを呼ぶ",
    check: agree,
    breaks: &[
        // 台帳に無い行。
        |repo| repo.edit(KERNEL_RS, |text| text.replacen("    own!(\"LSTRLEN\"", "    own!(\"LSTRCAT\", &[Long, Long], lstrcpy),\n    own!(\"LSTRLEN\"", 1)),
        // 重複した行。
        |repo| repo.edit(KERNEL_RS, |text| text.replacen("    own!(\"LSTRLEN\"", "    own!(\"LSTRLEN\", &[Long], lstrlen),\n    own!(\"LSTRLEN\"", 1)),
        // 台帳と違う 32 ビットの関数を呼ぶ行。
        |repo| repo.edit("crates/sake/src/win/win16/user.rs", |text| text.replacen("\"SetFocus\"", "\"SetActiveWindow\"", 1)),
        // 表に無い項目。
        |repo| repo.edit(WIN16_TOML, |text| text.replacen("name = \"LSTRLEN\"", "name = \"LSTRCAT\"", 1)),
        // 実装の無い 32 ビットの関数を呼ぶ項目。
        |repo| repo.edit(WIN16_TOML, |text| text.replacen("\"user32!SetFocus\"", "\"user32!SetFocus\", \"user32!SetFocusFar\"", 1)),
        // 元の文書の無い項目。
        |repo| repo.edit(WIN16_TOML, |text| text.replacen("source = \"", "source = \" \" # ", 1)),
        |repo| repo.edit(WIN16_TOML, |text| text.replacen("contract = \"", "contract = \" \" # ", 1)),
        // 試験が呼ばない関数。
        |repo| repo.edit("crates/sake/tests/win16gui.rs", |text| text.replace("\"GETSTOCKOBJECT\"", "\"GETOBJECT\"")),
        // GDI の表の、別の形の行も読む。
        |repo| repo.edit(WIN16_TOML, |text| text.replacen("name = \"GETTEXTMETRICS\"", "name = \"GETTEXTFACE\"", 1)),
    ],
};

#[cfg(test)]
mod tests {
    use super::{Row, row};

    #[test]
    fn rows_of_every_form_are_read() {
        let user = "crates/sake/src/win/win16/user.rs";
        let read = |line| row(user, line).map(|Row { module, name, to }| (module, name, to));
        let named = |name, to| Some(("USER".to_owned(), name, to));
        assert_eq!(read("    thunk(\"SETFOCUS\", &[Handle], \"SetFocus\", Outcome::Handle),"), named("SETFOCUS", Some("SetFocus")));
        assert_eq!(read("    from(Kernel32, \"GETTICKCOUNT\", &[], \"GetTickCount\", Outcome::Plain),"), named("GETTICKCOUNT", Some("GetTickCount")));
        assert_eq!(read("    own!(\"GETMESSAGE\", &[Long], |win| take(win, \"GetMessageA\")),"), named("GETMESSAGE", None));
        assert_eq!(read("    Api16 { module: \"USER\", name: \"GETOBJECT\", params: &[] },"), named("GETOBJECT", None));
        assert_eq!(read("        Api16 { module: \"USER\", name: $name, params: $params }"), None);
        assert_eq!(read("const fn thunk(name: &'static str) -> Api16 {"), None);
    }
}
