//! 重複の検出 (DRY): 同じ処理を二か所に書いたものを見つける。
//!
//! リポジトリの全ての Rust のコード (crates/・checks/・fuzz/。試験も含む) を構文木として読み、
//! 次の単位を比べる。
//!
//! - 関数 (自由な関数、メソッド、trait の既定の実装、入れ子の関数): 名前・属性・doc・可視性を
//!   除いた字句の列が同じで、[`EXACT_TOKENS`] 個以上の字句を持つもの (`exact`)。
//! - 局所の名前 (引数と let・for・match などで束ねた名前) だけが違う関数: 束ねた名前を出てきた
//!   順の番号に置き換えた字句の列が同じで、[`RENAMED_TOKENS`] 個以上のもの (`renamed`)。
//! - 文の並び: 関数の中の続いた文で、合わせて [`FRAGMENT_TOKENS`] 個以上の字句を持ち、同じもの
//!   (`fragment`)。場所は文を含む関数で数え、同じ関数の組の並びは一つの重複として報告する。
//! - 表: const・static の配列で、[`TABLE_ELEMENTS`] 個以上の要素を持ち、要素の列が同じもの (`table`)。
//! - 形の同じ文の並び: 続いた文の [`SHAPED_TOKENS`] 個以上の字句で、局所の名前を出てきた順の番号に、
//!   字句の値 (数・文字列) を一つの印に置き換えると同じもの (`shaped`)。値の並ぶだけの表は値の列を
//!   一つにまとめてから比べるので、別の表どうしは同じ形にならない。他の種類が同じ場所を報告していれば
//!   報告しない。
//!
//! 道具が書き出すファイル ([`GENERATED`]) は読まない。並ぶ形は元のデータの形で、手で共通にするものではない。
//!
//! 意図した写し (独立に書いた参照実装など) は docs/dup-known.tsv に、種類・場所・理由を書く。
//! 表に無い重複も、もう重複していない表の行も違反にする。

use std::collections::{BTreeMap, BTreeSet};

use syn::visit::Visit;

use crate::{Repo, Report};

mod units;

#[cfg(test)]
mod tests;

use units::{Collect, Kind};

/// 意図した写しの表。
pub(crate) const KNOWN: &str = "docs/dup-known.tsv";
/// 同じとみなす関数の字句の数の下限。
pub(crate) const EXACT_TOKENS: usize = 40;
/// 局所の名前だけが違う関数の字句の数の下限。
pub(crate) const RENAMED_TOKENS: usize = 60;
/// 同じとみなす、続いた文の並びの字句の数の下限。
pub(crate) const FRAGMENT_TOKENS: usize = 50;
/// 同じとみなす表の要素の数の下限。
pub(crate) const TABLE_ELEMENTS: usize = 8;
/// 局所の名前と字句の値だけが違う、続いた文の並びの字句の数の下限。
pub(crate) const SHAPED_TOKENS: usize = 60;
/// 道具 (checks/arm64-oracle) が書き出すファイル。
const GENERATED: &str = "crates/sake-arm64/src/proofs/spec.rs";

/// 同じ形の場所と、その行。
type Sites = Vec<(String, usize)>;

/// 重複の組: 種類と、同じ形の場所 (並べた順)。
type Group = (Kind, Sites);

/// リポジトリの重複の組。
fn groups(repo: &Repo, report: &mut Report) -> Vec<Group> {
    let mut units = Vec::new();
    for (path, text) in repo.rust().filter(|(path, _)| *path != GENERATED) {
        match syn::parse_file(text) {
            Ok(file) => {
                let mut collect = Collect { path, owner: Vec::new(), units: Vec::new() };
                collect.visit_file(&file);
                units.append(&mut collect.units);
            }
            Err(error) => report.add(path, error.span().start().line, format!("Rust として読めない: {error}")),
        }
    }
    let mut same: BTreeMap<(Kind, Vec<String>), Sites> = BTreeMap::new();
    for unit in units {
        same.entry((unit.kind, unit.key)).or_default().push((unit.site, unit.line));
    }
    let mut found: Vec<Group> = Vec::new();
    for ((kind, _), sites) in same {
        if sites.len() < 2 {
            continue;
        }
        // 一つの長い同じ並びは多くの窓で見つかるので、同じ関数の組は一つにまとめる。
        if matches!(kind, Kind::Fragment | Kind::Shaped) && found.iter().any(|(known, known_sites)| *known == kind && names(known_sites) == names(&sites)) {
            continue;
        }
        found.push((kind, sites));
    }
    // 同じ場所の組が関数として見つかったなら、renamed・fragment では数えない。
    let of = |wanted: &[Kind]| -> BTreeSet<Vec<String>> { found.iter().filter(|(kind, _)| wanted.contains(kind)).map(|(_, sites)| dedup(names(sites))).collect() };
    let exact = of(&[Kind::Exact]);
    let whole = of(&[Kind::Exact, Kind::Renamed]);
    let fragment = of(&[Kind::Fragment]);
    found.retain(|(kind, sites)| match kind {
        Kind::Renamed => !exact.contains(&dedup(names(sites))),
        Kind::Fragment => !whole.contains(&dedup(names(sites))),
        Kind::Shaped => !whole.contains(&dedup(names(sites))) && !fragment.contains(&dedup(names(sites))),
        Kind::Exact | Kind::Table => true,
    });
    found.sort_by_key(|(kind, sites)| (*kind, names(sites)));
    found
}

fn dedup(mut names: Vec<String>) -> Vec<String> {
    names.dedup();
    names
}

fn names(sites: &[(String, usize)]) -> Vec<String> {
    let mut names: Vec<String> = sites.iter().map(|(site, _)| site.clone()).collect();
    names.sort();
    names
}

/// 表の行: 種類、場所 (空白で区切る)、理由。
fn known(repo: &Repo, report: &mut Report) -> Vec<(usize, String, Vec<String>)> {
    let mut rows = Vec::new();
    for (at, line) in repo.text(KNOWN).lines().enumerate() {
        let at = at.saturating_add(1);
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        match columns.as_slice() {
            [kind, sites, why] if !why.trim().is_empty() => {
                let mut sites: Vec<String> = sites.split(' ').filter(|site| !site.is_empty()).map(str::to_owned).collect();
                sites.sort();
                rows.push((at, (*kind).to_owned(), sites));
            }
            _ => report.add(KNOWN, at, "行は「種類<TAB>場所 場所 ...<TAB>理由」の形で、理由を書く"),
        }
    }
    rows
}

/// 同じ処理を二か所に書いていない (意図した写しは docs/dup-known.tsv に理由つきである)。
pub(crate) fn dup(repo: &Repo, report: &mut Report) {
    let rows = known(repo, report);
    let found = groups(repo, report);
    for (kind, sites) in &found {
        let listed = names(sites);
        if rows.iter().any(|(_, known_kind, known_sites)| known_kind == kind.name() && *known_sites == listed) {
            continue;
        }
        let Some((first, line)) = sites.first() else { continue };
        let path = first.split('#').next().unwrap_or(first);
        let at: Vec<String> = sites.iter().map(|(site, line)| format!("{site}:{line}")).collect();
        report.add(path, *line, format!("重複 ({}): {} が同じ形。共通にするか、意図した写しなら {KNOWN} に理由を書く", kind.name(), at.join(", ")));
    }
    for (at, kind, sites) in &rows {
        if !found.iter().any(|(found_kind, found_sites)| found_kind.name() == kind && names(found_sites) == *sites) {
            report.add(KNOWN, *at, format!("{kind} の {} はもう重複していない (行を消す)", sites.join(" ")));
        }
    }
}
