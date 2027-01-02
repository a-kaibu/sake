//! 報告 (GitHub が表示する Markdown) を組み立てる。

use serde::Serialize;

use crate::api::{Functions, Methods};
use crate::apps::{Groups, Used};
use crate::apps_page;
use crate::history::Sample;
use crate::percent;

/// Linux・Mac・体験版の、分母のある数か数だけの一行。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Count {
    /// 何を数えたか。
    pub what: String,
    /// ある数。
    pub have: usize,
    /// 分母。決められないものは `None`。
    pub of: Option<usize>,
}

/// 扱わない使い方の、crate ごとの数。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Refusal {
    /// crate の名前。
    pub name: String,
    /// 理由の種類。
    pub kinds: usize,
    /// 断る所。
    pub places: usize,
}

/// 一回分の全ての数。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    /// 実際のアプリが使う関数。
    pub used: Used,
    /// 直してきたアプリと、手を入れていないアプリに分けた数。
    pub groups: Groups,
    /// DLL ごとの関数。
    pub functions: Vec<Functions>,
    /// インターフェイスごとの方法。
    pub methods: Vec<Methods>,
    /// Linux。
    pub linux: Vec<Count>,
    /// Mac。
    pub mac: Vec<Count>,
    /// 体験版。
    pub trials: Vec<Count>,
    /// crate ごとの扱わない使い方。
    pub refusals: Vec<Refusal>,
    /// 静的な数の推移。最後の行が今。
    pub history: Vec<Sample>,
}

/// 20 目盛りの棒。分母が 0 なら空。
fn bar(part: usize, whole: usize) -> String {
    let Some(filled) = percent(part, whole).and_then(|percent| percent.min(100).checked_div(5)) else { return String::new() };
    format!("{}{}", "█".repeat(filled), "░".repeat(20_usize.saturating_sub(filled)))
}

pub(crate) fn share(part: usize, whole: usize) -> String {
    match percent(part, whole) {
        Some(percent) => format!("{percent}%"),
        None => "-".to_owned(),
    }
}

/// 分母のある DLL の (ある数, 分母, x64 の数) の合計。
pub(crate) fn totals(functions: &[Functions]) -> (usize, usize, usize) {
    functions.iter().filter_map(|one| Some((one.implemented, one.exported?, one.wide))).fold((0, 0, 0), |(have, of, wide), one| {
        (have.saturating_add(one.0), of.saturating_add(one.1), wide.saturating_add(one.2))
    })
}

/// インターフェイスの (中身のある数, 表にある数) の合計。
pub(crate) fn slots<'a>(methods: impl Iterator<Item = &'a Methods>) -> (usize, usize) {
    methods.fold((0, 0), |(have, of), one| (have.saturating_add(one.implemented), of.saturating_add(one.implemented).saturating_add(one.missing.len())))
}

fn functions(out: &mut String, report: &Report) {
    out.push_str("\n## Windows の関数\n\n分母は、実機の Windows の DLL が公開する名前の全て (guest/exports*.golden)。文書の無い内部の名前も入るので、割合は低めに出る。\n\n");
    out.push_str("| DLL | 実装 | 公開 | 割合 | | x64 からも呼べる |\n|---|---:|---:|---:|---|---:|\n");
    let mut rows: Vec<(&Functions, usize)> = report.functions.iter().filter(|one| one.implemented > 0).filter_map(|one| Some((one, one.exported?))).collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.dll.cmp(&b.0.dll)));
    for (one, of) in rows {
        out.push_str(&format!("| {} | {} | {of} | {} | `{}` | {} |\n", one.dll, one.implemented, share(one.implemented, of), bar(one.implemented, of), one.wide));
    }
    let unmeasured: Vec<String> =
        report.functions.iter().filter(|one| one.exported.is_none() && one.implemented > 0).map(|one| format!("{} {}", one.dll, one.implemented)).collect();
    out.push_str(&format!("\n公開する名前をまだ測っていない DLL (実装の数だけ): {}\n", unmeasured.join("、")));
}

fn methods(out: &mut String, report: &Report) {
    out.push_str("\n## COM のインターフェイス\n\n「中身が無い」は、表に場所はあるが呼ぶと止まる方法。分母は sake の表にあるインターフェイスだけで、表に載せていないインターフェイスは数えていない。\n\n");
    out.push_str("| DLL | インターフェイス | 中身あり | 中身が無い | 割合 | |\n|---|---:|---:|---:|---:|---|\n");
    let mut names: Vec<&str> = report.methods.iter().map(|one| one.dll.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    for dll in names {
        let of_dll = || report.methods.iter().filter(move |one| one.dll == dll);
        let (have, of) = slots(of_dll());
        out.push_str(&format!("| {dll} | {} | {have} | {} | {} | `{}` |\n", of_dll().count(), of.saturating_sub(have), share(have, of), bar(have, of)));
    }
    out.push_str("\n<details><summary>中身の無い方法があるインターフェイス</summary>\n\n| インターフェイス | 中身あり | 中身が無い |\n|---|---:|---|\n");
    for one in report.methods.iter().filter(|one| !one.missing.is_empty()) {
        let names: Vec<&str> = one.missing.iter().map(|name| name.split_once("::").map_or(name.as_str(), |(_, method)| method)).collect();
        out.push_str(&format!("| {} ({}) | {} | {} |\n", one.interface, one.dll, one.implemented, names.join(", ")));
    }
    out.push_str("\n</details>\n");
}

fn counts(out: &mut String, title: &str, note: &str, rows: &[Count]) {
    out.push_str(&format!("\n## {title}\n\n{note}\n\n| 項目 | 数 | 分母 | 割合 |\n|---|---:|---:|---:|\n"));
    for one in rows {
        let (of, part) = match one.of {
            Some(of) => (of.to_string(), share(one.have, of)),
            None => ("-".to_owned(), "-".to_owned()),
        };
        out.push_str(&format!("| {} | {} | {of} | {part} |\n", one.what, one.have));
    }
}

fn chart(out: &mut String, title: &str, samples: &[Sample], value: impl Fn(&Sample) -> Option<usize>) {
    let points: Vec<(&str, usize)> = samples.iter().filter_map(|one| Some((one.at.get(5..13)?, value(one)?))).collect();
    if points.len() < 2 {
        return;
    }
    let labels: Vec<String> = points.iter().map(|(at, _)| format!("\"{}\"", at.replace('T', " "))).collect();
    let values: Vec<String> = points.iter().map(|(_, value)| value.to_string()).collect();
    out.push_str(&format!("\n```mermaid\nxychart-beta\n  title \"{title}\"\n  x-axis [{}]\n  y-axis \"数\"\n  line [{}]\n```\n", labels.join(", "), values.join(", ")));
}

pub(crate) const fn pure_share(one: &Sample) -> Option<usize> {
    percent(one.pure, one.pure.saturating_add(one.shell).saturating_add(one.host))
}

fn debts(out: &mut String, report: &Report) {
    let (Some(first), Some(last)) = (report.history.first(), report.history.last()) else { return };
    out.push_str(&format!("\n## 負債\n\n{} (UTC) と今の比べ。上の五つは architecture.toml の上限の合計で、増える変更は検査で落ちる。\n\n| 負債 | 始め | 今 |\n|---|---:|---:|\n", first.at));
    let rows: [(&str, Option<usize>, Option<usize>); 9] = [
        ("状態に触る側に残る計算", Some(first.ceilings.calculations), Some(last.ceilings.calculations)),
        ("失敗を隠しうる所", Some(first.ceilings.unexplained), Some(last.ceilings.unexplained)),
        ("試験も証明も無い pub fn", Some(first.ceilings.unproven), Some(last.ceilings.unproven)),
        ("取り違えやすい引数の pub fn", Some(first.ceilings.swappable), Some(last.ceilings.swappable)),
        ("Flux の検査を外した所", Some(first.ceilings.trusted), Some(last.ceilings.trusted)),
        ("300 行を超えるファイル", Some(first.long_files), Some(last.long_files)),
        ("扱わない使い方の種類", Some(first.refusals), Some(last.refusals)),
        ("断る所", Some(first.refusing_places), Some(last.refusing_places)),
        ("純粋な側の割合 (%)", pure_share(first), pure_share(last)),
    ];
    for (what, then, now) in rows {
        out.push_str(&format!("| {what} | {} | {} |\n", then.map_or_else(|| "-".to_owned(), |count| count.to_string()), now.map_or_else(|| "-".to_owned(), |count| count.to_string())));
    }
    let all = last.pure.saturating_add(last.shell).saturating_add(last.host);
    out.push_str(&format!(
        "\n製品のコードは {all} 行 (空行・コメント・試験・証明・開発の道具を除く)。\n\n```mermaid\npie showData\n  title 製品のコードの置き場 (行)\n  \"純粋 (状態を引数で受ける)\" : {}\n  \"ゲストの状態に触る\" : {}\n  \"ホストに触る\" : {}\n```\n",
        last.pure, last.shell, last.host
    ));
    chart(out, "純粋な側の割合 (%)", &report.history, pure_share);
    chart(out, "状態に触る側に残る計算", &report.history, |one| Some(one.ceilings.calculations));
    chart(out, "失敗を隠しうる所", &report.history, |one| Some(one.ceilings.unexplained));
    chart(out, "300 行を超えるファイル", &report.history, |one| Some(one.long_files));
    out.push_str("\n<details><summary>crate ごとの扱わない使い方</summary>\n\n| crate | 理由の種類 | 断る所 |\n|---|---:|---:|\n");
    let mut refusals: Vec<_> = report.refusals.iter().collect();
    refusals.sort_by(|a, b| b.places.cmp(&a.places).then_with(|| a.name.cmp(&b.name)));
    for one in refusals {
        out.push_str(&format!("| {} | {} | {} |\n", one.name, one.kinds, one.places));
    }
    out.push_str("\n</details>\n");
}

/// 報告の全体。
#[must_use]
pub fn markdown(report: &Report) -> String {
    let now = report.history.last().map(|one| format!("{} (UTC) の {}", one.at, one.commit));
    let (have, of, wide) = totals(&report.functions);
    let (methods_have, methods_of) = slots(report.methods.iter());
    let mut out = format!("# sake の進み具合\n\nソースから `sake-progress` が数えた。手で直さない。版: {}。\n\n", now.unwrap_or_default());
    out.push_str(&apps_page::markdown(&report.used, &report.groups));
    out.push_str("\n## 参考: 実機の DLL が公開する名前の全て\n\n| 全体 | 数 | 分母 | 割合 | |\n|---|---:|---:|---:|---|\n");
    for (what, have, of) in [("Windows の関数 (32 ビット)", have, of), ("同じく x64 から呼べる", wide, of), ("COM の方法", methods_have, methods_of)] {
        out.push_str(&format!("| {what} | {have} | {of} | {} | `{}` |\n", share(have, of), bar(have, of)));
    }
    functions(&mut out, report);
    methods(&mut out, report);
    counts(&mut out, "Linux", "システムコールの分母は Linux の i386 の表の番号の数。", &report.linux);
    counts(&mut out, "Mac", "libSystem と AppKit などは本物の名前の一覧をまだ持たないので、数だけ。", &report.mac);
    counts(&mut out, "体験版", "届いた段の記録 (docs/trial-stages.tsv)。合否を見るのはタイトル画面まで。", &report.trials);
    debts(&mut out, report);
    out
}
