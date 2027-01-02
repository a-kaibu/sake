//! 眺めるためのページ (一つの HTML。スクリプトも外の読み込みも無い)。

use crate::apps_page;
use crate::history::Sample;
use crate::page::{Count, Report, pure_share, share, slots, totals};
use crate::percent;

/// ROADMAP.md の「これからの順番」の番号付きの項目。
#[must_use]
pub fn plan(roadmap: &str) -> Vec<String> {
    roadmap
        .lines()
        .skip_while(|line| *line != "## これからの順番")
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter_map(|line| line.split_once(". ").filter(|(number, _)| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())))
        .map(|(_, item)| item.to_owned())
        .collect()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const STYLE: &str = ":root{color-scheme:light dark;--bg:#f9f9f9;--card:#fff;--ink:#191919;--sub:#666;--line:#e4e4e4;--a:#257de0;--b:#f47230;--c:#00b894;--track:#e9eef4}\
@media (prefers-color-scheme:dark){:root{--bg:#0b0b0b;--card:#191919;--ink:#efefef;--sub:#9c9c9c;--line:#333;--a:#338ced;--b:#e76624;--c:#00a888;--track:#262c33}}\
*{box-sizing:border-box}body{margin:0;padding:24px 16px;background:var(--bg);color:var(--ink);font:14px/1.6 system-ui,sans-serif}main{max-width:880px;margin:auto}\
h1{font-size:22px;margin:0}h2{font-size:17px;margin:32px 0 8px}p{color:var(--sub);margin:4px 0 12px}\
.card{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:14px 16px}\
.tiles{display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:12px;margin-top:16px}.big{font-size:30px;font-weight:700}\
.row{display:grid;grid-template-columns:150px 1fr 150px;gap:10px;align-items:center;padding:2px 0}.row span:last-child{text-align:right;color:var(--sub);font-variant-numeric:tabular-nums}\
.row span:first-child{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}\
.track{display:flex;gap:2px;height:10px;background:var(--track);border-radius:4px;overflow:hidden}.track i{background:var(--a);border-radius:0 4px 4px 0}\
table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}td,th{padding:4px 6px;border-bottom:1px solid var(--line);text-align:right}td:first-child,th:first-child{text-align:left}\
.key i{display:inline-block;width:10px;height:10px;border-radius:2px;margin:0 6px 0 14px}svg{width:100%;height:auto;display:block}polyline{fill:none;stroke:var(--a);stroke-width:2}circle{fill:var(--a)}text{fill:var(--sub);font-size:11px}\
summary{cursor:pointer;color:var(--sub)}@media(max-width:560px){.row{grid-template-columns:100px 1fr 100px;font-size:12px}}";

fn bar(label: &str, part: usize, whole: usize) -> String {
    let width = percent(part, whole).map_or_else(String::new, |percent| format!("<i style=\"width:{}%\"></i>", percent.min(100)));
    format!("<div class=\"row\"><span>{}</span><div class=\"track\">{width}</div><span>{} {part}/{whole}</span></div>", escape(label), share(part, whole))
}

fn tile(label: &str, big: &str, note: &str) -> String {
    format!("<div class=\"card\"><div>{label}</div><div class=\"big\">{big}</div><p>{note}</p></div>")
}

fn windows(out: &mut String, report: &Report) {
    out.push_str("<h2>Windows の関数 (DLL ごと)</h2><p>分母は実機の DLL が公開する名前の全て。文書の無い内部の名前も入るので、低めに出る。公開の多い順。</p><div class=\"card\">");
    let mut rows: Vec<(&str, usize, usize)> = report.functions.iter().filter(|one| one.implemented > 0).filter_map(|one| Some((one.dll.as_str(), one.implemented, one.exported?))).collect();
    rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(b.0)));
    let (first, rest) = rows.split_at_checked(15).unwrap_or((rows.as_slice(), [].as_slice()));
    out.extend(first.iter().map(|(dll, have, of)| bar(dll, *have, *of)));
    out.push_str("<details><summary>残りの DLL</summary>");
    out.extend(rest.iter().map(|(dll, have, of)| bar(dll, *have, *of)));
    out.push_str("</details></div>");
}

fn com(out: &mut String, report: &Report) {
    out.push_str("<h2>COM の方法 (DirectX など)</h2><p>残りは「表に場所はあるが中身が無く、呼ぶと止まる」方法。表に載せていないインターフェイスは数えていない。</p><div class=\"card\">");
    let mut names: Vec<&str> = report.methods.iter().map(|one| one.dll.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    let mut rows: Vec<(&str, usize, usize)> = names.into_iter().map(|dll| (dll, slots(report.methods.iter().filter(move |one| one.dll == dll)))).map(|(dll, (have, of))| (dll, have, of)).collect();
    rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(b.0)));
    out.extend(rows.iter().map(|(dll, have, of)| bar(dll, *have, *of)));
    out.push_str("</div>");
}

fn counts(out: &mut String, title: &str, rows: &[Count]) {
    out.push_str(&format!("<h2>{title}</h2><div class=\"card\"><table>"));
    for one in rows {
        let value = one.of.map_or_else(|| one.have.to_string(), |of| format!("{} / {of} ({})", one.have, share(one.have, of)));
        out.push_str(&format!("<tr><td>{}</td><td>{value}</td></tr>", escape(&one.what)));
    }
    out.push_str("</table></div>");
}

/// 一つの系列の折れ線。横は版の順で、始めと今の値を書く。
fn line(title: &str, values: &[usize]) -> String {
    let (Some(first), Some(last), Some(top)) = (values.first(), values.last(), values.iter().copied().max()) else { return String::new() };
    let steps = values.len().saturating_sub(1);
    let points: Vec<(usize, usize)> = values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let x = index.saturating_mul(280).checked_div(steps).map_or(10, |x| x.saturating_add(10));
            let y = value.saturating_mul(60).checked_div(top).map_or(78, |height| 78_usize.saturating_sub(height));
            (x, y)
        })
        .collect();
    let path: Vec<String> = points.iter().map(|(x, y)| format!("{x},{y}")).collect();
    let ends: String = points.last().map_or_else(String::new, |(x, y)| format!("<circle cx=\"{x}\" cy=\"{y}\" r=\"4\"/>"));
    format!(
        "<div class=\"card\"><div>{title}</div><div class=\"big\">{last}</div><svg viewBox=\"0 0 300 96\" role=\"img\" aria-label=\"{title}: {first} から {last}\"><polyline points=\"{}\"/>{ends}<text x=\"10\" y=\"93\">始め {first}</text><text x=\"290\" y=\"93\" text-anchor=\"end\">今 {last}</text></svg></div>",
        path.join(" ")
    )
}

fn debts(out: &mut String, report: &Report) {
    let (Some(first), Some(now)) = (report.history.first(), report.history.last()) else { return };
    let series = |value: fn(&Sample) -> usize| report.history.iter().map(value).collect::<Vec<_>>();
    out.push_str(&format!("<h2>負債の推移</h2><p>{} (UTC) から今まで。上限を決めた数は、増える変更が検査で落ちる。</p><div class=\"tiles\">", escape(&first.at)));
    out.push_str(&line("状態に触る側に残る計算", &series(|one| one.ceilings.calculations)));
    out.push_str(&line("失敗を隠しうる所", &series(|one| one.ceilings.unexplained)));
    out.push_str(&line("試験も証明も無い pub fn", &series(|one| one.ceilings.unproven)));
    out.push_str(&line("取り違えやすい引数", &series(|one| one.ceilings.swappable)));
    out.push_str(&line("純粋な側の割合 (%)", &report.history.iter().filter_map(pure_share).collect::<Vec<_>>()));
    out.push_str(&line("300 行を超えるファイル", &series(|one| one.long_files)));
    out.push_str(&line("断る所", &series(|one| one.refusing_places)));
    let all = now.pure.saturating_add(now.shell).saturating_add(now.host);
    out.push_str(&format!("</div><h2>製品のコード {all} 行の置き場</h2><div class=\"card\"><div class=\"track\">"));
    for (lines, color) in [(now.pure, "--a"), (now.shell, "--b"), (now.host, "--c")] {
        out.push_str(&format!("<i style=\"flex:{lines} 0 2px;background:var({color})\"></i>"));
    }
    out.push_str(&format!(
        "</div><p class=\"key\"><i style=\"background:var(--a);margin-left:0\"></i>純粋 (状態を引数で受ける) {} ({})<i style=\"background:var(--b)\"></i>ゲストの状態に触る {} ({})<i style=\"background:var(--c)\"></i>ホストに触る {} ({})</p></div>",
        now.pure,
        share(now.pure, all),
        now.shell,
        share(now.shell, all),
        now.host,
        share(now.host, all)
    ));
    let mut refusals: Vec<_> = report.refusals.iter().filter(|one| one.places > 0).collect();
    refusals.sort_by(|a, b| b.places.cmp(&a.places).then_with(|| a.name.cmp(&b.name)));
    let most = refusals.first().map_or(0, |one| one.places);
    out.push_str("<h2>断る所が多い crate</h2><p>測っていない使い方を、間違った答えを返さずに止める所。アプリはそこで止まる。</p><div class=\"card\">");
    for one in refusals.into_iter().take(10) {
        let width = percent(one.places, most).map_or_else(String::new, |percent| format!("<i style=\"width:{percent}%\"></i>"));
        out.push_str(&format!("<div class=\"row\"><span>{}</span><div class=\"track\">{width}</div><span>{}</span></div>", escape(&one.name), one.places));
    }
    out.push_str("</div>");
}

/// ページの全体。
#[must_use]
pub fn html(report: &Report, plan: &[String]) -> String {
    let version = report.history.last().map_or_else(String::new, |one| format!("{} (UTC) の {}", escape(&one.at), escape(&one.commit)));
    let (have, of, wide) = totals(&report.functions);
    let (methods_have, methods_of) = slots(report.methods.iter());
    let mut out = format!(
        "<!DOCTYPE html><html lang=\"ja\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>sake の進み具合</title><style>{STYLE}</style></head><body><main><h1>sake の進み具合</h1><p>版: {version}。ソースから数えた。</p><div class=\"tiles\">"
    );
    let used = &report.used;
    let (fixed, unseen) = (report.groups.fixed, report.groups.unseen);
    out.push_str(&tile("初めて見るアプリが使う関数", &share(unseen.have, unseen.of), &format!("{} 本。使うアプリの数で重み付け", unseen.apps)));
    out.push_str(&tile("直してきたアプリが使う関数", &share(fixed.have, fixed.of), &format!("{} 本。全部合わせると {}", fixed.apps, share(used.weighted_have, used.weighted_of))));
    out.push_str(&tile("公開の説明がある関数", &share(used.documented_have, used.documented_of), &format!("{} / {}", used.documented_have, used.documented_of)));
    out.push_str(&tile("COM の方法", &share(methods_have, methods_of), &format!("{methods_have} / {methods_of} (表にあるインターフェイス)")));
    out.push_str(&tile("参考: DLL の公開名の全て", &share(have, of), &format!("{have} / {of} (内部用も含む)")));
    out.push_str(&tile("x64 から呼べる関数", &wide.to_string(), &format!("32 ビットで {have}")));
    if let Some(now) = report.history.last() {
        let pure = pure_share(now).map_or_else(|| "-".to_owned(), |percent| format!("{percent}%"));
        out.push_str(&tile("純粋な側のコード", &pure, "状態を引数で受ける部分"));
    }
    out.push_str("</div><h2>これからの順番</h2><div class=\"card\"><ol>");
    out.extend(plan.iter().map(|step| format!("<li>{}</li>", escape(step))));
    out.push_str("</ol></div>");
    out.push_str(&apps_page::html(used, escape));
    com(&mut out, report);
    windows(&mut out, report);
    counts(&mut out, "Linux", &report.linux);
    counts(&mut out, "Mac", &report.mac);
    counts(&mut out, "体験版", &report.trials);
    debts(&mut out, report);
    out.push_str("</main></body></html>\n");
    out
}
