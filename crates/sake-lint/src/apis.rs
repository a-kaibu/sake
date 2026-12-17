//! 互換層の関数の台帳: 実装の表 (`api!`) と docs/apis.toml の関数・引数の数・扱わない使い方が一致する。

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::{Repo, Report, Rule};

/// 台帳。
pub(crate) const APIS_TOML: &str = "docs/apis.toml";
/// 関数の表のある所。
const WIN_DIR: &str = "crates/sake/src/win/";
/// 表が読めないときに指す所。
pub(crate) const API_RS: &str = "crates/sake/src/win/api.rs";

/// 台帳の一つの関数。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Api {
    pub(crate) module: String,
    pub(crate) name: String,
    pub(crate) args: u8,
    pub(crate) contract: String,
    pub(crate) unsupported: Vec<String>,
    /// 確かめる Windows 実機の出力。欄の無いことは lint verified-lines が名指しで拒む。
    #[serde(default)]
    pub(crate) verified: Option<Vec<String>>,
}

/// 台帳の全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    api: Vec<Spanned<Api>>,
}

/// 台帳の関数と、その見出しの行。読めなければ報告して空。
pub(crate) fn ledger(repo: &Repo, report: &mut Report) -> Vec<(usize, Api)> {
    let Some(ledger) = doc::load::<Ledger>(repo, APIS_TOML, report) else { return Vec::new() };
    ledger.value.api.iter().map(|api| (ledger.line(api), api.get_ref().clone())).collect()
}

/// `"..."` の中身を順に返す。
fn literals(text: &str) -> Vec<&str> {
    text.split('"').skip(1).step_by(2).collect()
}

/// 互換層の関数の表と台帳 (docs/apis.toml) が一致し、扱わない使い方が両方にある。
pub(crate) fn api_ledger(repo: &Repo, report: &mut Report) {
    let mut table = BTreeSet::new();
    let sources: Vec<(&str, &str)> = repo.under(WIN_DIR, ".rs").collect();
    // 関数の表の行 (`api!(...)`) と、COM の仮想関数の表の実装した方法の行 (`Slot::Api(api!(...))`)。
    let rows = sources.iter().flat_map(|(_, text)| text.lines()).filter(|line| line.trim_start().trim_start_matches("Slot::Api(").starts_with("api!(\""));
    for line in rows {
        let quoted = literals(line);
        let inner = line.trim().trim_end_matches(',').trim_end_matches(')');
        let args = inner.rsplit(',').next().unwrap_or("").trim().to_owned();
        if let [module, name, ..] = quoted.as_slice() {
            // 継承した COM のメソッドは複数の仮想関数表に載る。通常の import は一意。
            if !table.insert(((*module).to_owned(), (*name).to_owned(), args)) && !line.trim_start().starts_with("Slot::Api(") {
                report.add(API_RS, 1, format!("{module}!{name} が実装の表に重複している"));
            }
        }
    }
    if table.is_empty() {
        report.add(API_RS, 1, "関数の表を読めない");
    }
    let entries = ledger(repo, report);
    for (at, api) in entries.iter().filter(|(_, api)| api.contract.trim().is_empty()) {
        report.add(APIS_TOML, *at, format!("{}!{} の contract が空", api.module, api.name));
    }
    let ledger: BTreeSet<(String, String, String)> =
        entries.iter().map(|(_, api)| (api.module.clone(), api.name.clone(), api.args.to_string())).collect();
    if ledger.len() != entries.len() {
        report.add(APIS_TOML, 1, "同じ API を重複して登録している");
    }
    let listed: BTreeSet<&str> = entries.iter().flat_map(|(_, api)| api.unsupported.iter().map(String::as_str)).collect();
    for missing in table.difference(&ledger) {
        report.add(APIS_TOML, 1, format!("{}!{} (引数 {}) が台帳に無い", missing.0, missing.1, missing.2));
    }
    for extra in ledger.difference(&table) {
        report.add(APIS_TOML, 1, format!("{}!{} (引数 {}) は実装の表に無い", extra.0, extra.1, extra.2));
    }
    // 扱わない使い方は、ゲストの誤りでも黙った近似でもなく、台帳に載せた範囲の外である。
    let mut cases = BTreeSet::new();
    for (path, text) in sources {
        for (at, line) in text.lines().enumerate() {
            let marked = line.contains("unsupported(") || line.contains("case: \"") || line.contains("Unsupported(\"");
            if !marked {
                continue;
            }
            for case in literals(line).into_iter().filter(|case| table.iter().all(|(_, name, _)| name != case)) {
                if !listed.contains(case) {
                    report.add(path, at.saturating_add(1), format!("扱わない使い方「{case}」が {APIS_TOML} に無い"));
                }
                cases.insert(case.to_owned());
            }
        }
    }
    // 台帳の扱わない使い方は、実装が実際に止める場合である (古い項目を残さない)。
    for (at, api) in &entries {
        for case in api.unsupported.iter().filter(|case| !cases.contains(case.as_str())) {
            report.add(APIS_TOML, *at, format!("{}: 台帳の扱わない使い方「{case}」を実装が止めない", api.name));
        }
    }
}

/// 規則 api-ledger と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "api-ledger",
    kind: crate::Kind::Ledger,
    about: "実装している関数の表と docs/apis.toml が一致し、扱わない使い方は全て台帳にある",
    check: api_ledger,
    breaks: &[
        |repo| repo.append(API_RS, "\napi!(\"user32\", \"PtInRect\", pt_in_rect, 3),\n"),
        |repo| repo.edit(APIS_TOML, |text| {
            let last = text.rsplit_once("[[api]]").map_or("", |(_, entry)| entry);
            format!("{text}\n[[api]]{last}")
        }),
        |repo| repo.edit(APIS_TOML, |text| text.replacen("name = \"SetEvent\"", "name = \"ResetEvent\"", 1)),
        |repo| repo.edit(APIS_TOML, |text| text.replacen("args = 2", "args = 3", 1)),
        |repo| repo.edit(API_RS, |text| text.replacen("\"OVERLAPPED の指定\"", "\"未知の OVERLAPPED\"", 1)),
        |repo| repo.edit(crate::rules::VM_RS, |text| text.replacen("\"PAGE_EXECUTE\"", "\"PAGE_EXECUTE (実行だけ)\"", 1)),
        |repo| repo.edit(crate::rules::USER_MSG_RS, |text| text.replacen("\"別のスレッドのウィンドウへの送信\"", "\"別のスレッドへの送信\"", 1)),
        |repo| repo.edit(APIS_TOML, |text| text.replacen("unsupported = [", "unsupported = [\"もう止めない使い方\", ", 1)),
        |repo| repo.edit(crate::rules::DDRAW_VTABLES_RS, |text| text.replacen("\"IDirectDrawSurface7::Lock\", lock, 5", "\"IDirectDrawSurface7::Lock\", lock, 4", 1)),
        |repo| repo.edit(APIS_TOML, |text| text.replacen("contract = \"", "contract = \" \"\n# ", 1)),
    ],
};
