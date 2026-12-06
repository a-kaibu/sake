//! 一目で読む HTML のレポート (`sake-prof report`): 外のファイルを読まない一つのページ。
//!
//! | 節 | 中身 |
//! | --- | --- |
//! | 概要 | 終わり方、時間と命令、体感の指標 ([`sake_meter::experience`])、資源の山 |
//! | 止まった所 | 停止の出来事の理由と呼び出しの連なり |
//! | 実装していない import | 互換層に無い関数 (呼ばれて止めたものを先に) |
//! | 時系列 | 画面・押す入力・音の止まり・停止の印の列と、フレームの間隔と資源の量の小さな図 (指すと値) |
//! | 段・API・記録した呼び出し | 段と参照実行と kome と入口の内訳、API の時間と回数、引数と戻り値 |
//! | ゲスト | イメージごと・関数ごとの命令と時間、熱いブロック (返った理由の内訳) |
//! | 翻訳の数・フレームグラフ | `stat` の行と、[`crate::flame`] のページ (iframe に埋める) |
//!
//! 時系列の図の値は script の中の JSON に置く ([`crate::flame::quote`] で逃がす)。表は HTML の文として
//! 書く ([`crate::flame::escape`] で逃がす)。

use core::fmt::Write as _;

use sake_meter::event::{Gauge, Mark, Returned};
use sake_meter::experience::{Experience, Spread};
use sake_meter::jit::BlockExit;
use sake_meter::profile::Profile;

use crate::flame::{escape, quote};
use crate::report::{Weight, flat, percent, total};
use crate::summary::{end, modules};

/// 表の行数の上限。
const ROWS: usize = 40;

/// ナノ秒をミリ秒 (小数 2 桁) の文にする。
///
/// # 契約
/// - 前: なし
/// - 後: ミリ秒の小数 2 桁の文 @test(the_report_holds_every_section_and_no_raw_markup)
fn ms(nanos: u64) -> String {
    format!("{}.{:02} ms", nanos / 1_000_000, (nanos / 10_000) % 100)
}

/// 分布の文 (中央値 / 95% / 最大、数)。
///
/// # 契約
/// - 前: なし
/// - 後: 数が 0 なら「無し」、他は中央値・95 パーセンタイル・最大のミリ秒と数 @test(the_report_holds_every_section_and_no_raw_markup)
fn spread(value: Spread) -> String {
    if value.count == 0 {
        return "無し".to_owned();
    }
    format!("{} / {} / {} ({} 回)", ms(value.p50), ms(value.p95), ms(value.max), value.count)
}

/// 表を書く。`head` は見出し、`rows` は行の欄 (どれも逃がしてから置く)。
///
/// # 契約
/// - 前: なし
/// - 後: 見出しと行の欄を逃がした table の HTML。行が無ければ「無し」の段落
/// - 変える: out
fn table(out: &mut String, head: &[&str], rows: &[Vec<String>]) {
    if rows.is_empty() {
        out.push_str("<p class=\"muted\">無し</p>\n");
        return;
    }
    out.push_str("<div class=\"scroll\"><table><thead><tr>");
    for name in head {
        let _ = write!(out, "<th>{}</th>", escape(name));
    }
    out.push_str("</tr></thead><tbody>\n");
    for row in rows {
        out.push_str("<tr>");
        for cell in row {
            let _ = write!(out, "<td>{}</td>", escape(cell));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody></table></div>\n");
}

/// 概要の節。
///
/// # 契約
/// - 前: なし
/// - 後: 終わり方・全体の時間・命令・体感の指標・資源の山の表
/// - 変える: out
fn overview(out: &mut String, profile: &Profile) {
    let experience = Experience::of(profile);
    let mut rows = vec![
        vec!["終わり方".to_owned(), end(profile)],
        vec!["全体の時間".to_owned(), ms(total(profile, Weight::Time))],
        vec!["ゲストの命令".to_owned(), total(profile, Weight::Steps).to_string()],
        vec!["見せた画面".to_owned(), experience.frames.to_string()],
        vec!["フレームの間隔 (仮想の時刻) 中央 / 95% / 最大".to_owned(), spread(experience.frame_gap)],
        vec!["フレームの間隔 (実時間)".to_owned(), spread(experience.frame_gap_wall)],
        vec!["入力から表示まで (仮想の時刻)".to_owned(), spread(experience.input_to_frame)],
        vec!["入力から表示まで (実時間)".to_owned(), spread(experience.input_to_frame_wall)],
        vec!["応えなかった入力".to_owned(), experience.unanswered.to_string()],
        vec!["音の止まり".to_owned(), experience.sound_starved.to_string()],
        vec!["止まってから次に鳴るまで".to_owned(), spread(experience.sound_gap)],
    ];
    for gauge in Gauge::ALL {
        rows.push(vec![format!("{} の最大 (最初からの増え)", gauge.name()), format!("{} (+{})", experience.peak.get(gauge), experience.growth.get(gauge))]);
    }
    if profile.meta.unbalanced > 0 || profile.meta.dropped > 0 {
        rows.push(vec!["注意".to_owned(), format!("閉じ忘れた枠 {}、捨てた出来事 {}", profile.meta.unbalanced, profile.meta.dropped)]);
    }
    table(out, &["項目", "値"], &rows);
}

/// 止まった所と実装していない import の節。
///
/// # 契約
/// - 前: なし
/// - 後: 停止の出来事ごとに理由と呼び出しの連なり (外側から) の一覧、呼ばれたものを先にした実装していない import の表
/// - 変える: out
fn stops(out: &mut String, profile: &Profile) {
    out.push_str("<h2 id=\"stop\">止まった所</h2>\n");
    let mut any = false;
    for timed in &profile.timeline {
        if let Mark::Stop { eip, reason, stack } = &timed.mark {
            any = true;
            let _ = writeln!(out, "<p><b>{}</b> ({eip:#010x}、仮想の時刻 {})</p><ol class=\"stack\">", escape(reason), ms(timed.at_ns));
            for frame in stack {
                let _ = writeln!(out, "<li>{}</li>", escape(frame));
            }
            out.push_str("</ol>\n");
        }
    }
    if !any {
        out.push_str("<p class=\"muted\">無し</p>\n");
    }
    out.push_str("<h2 id=\"missing\">実装していない import</h2>\n");
    let mut missing: Vec<_> = profile.missing.iter().collect();
    missing.sort_by_key(|item| !item.called);
    let rows: Vec<Vec<String>> = missing.iter().map(|item| vec![item.module.clone(), item.symbol.clone(), if item.called { "呼ばれて止めた".to_owned() } else { String::new() }]).collect();
    table(out, &["モジュール", "関数", "呼ばれた"], &rows);
}

/// 段・API・記録した呼び出しの節。
///
/// # 契約
/// - 前: なし
/// - 後: 段・参照実行・kome・入口の枠の自分の時間と割合と回数の表、API の自分の時間と回数と一回の平均の表、記録した呼び出しの表
/// - 変える: out
fn phases(out: &mut String, profile: &Profile) {
    let whole = total(profile, Weight::Time);
    let calls: std::collections::BTreeMap<String, u64> = flat(profile, Weight::Calls).into_iter().map(|row| (row.name, row.own)).collect();
    let times = flat(profile, Weight::Time);
    let pick = |prefixes: &[&str]| -> Vec<Vec<String>> {
        times
            .iter()
            .filter(|row| prefixes.iter().any(|prefix| row.name.starts_with(prefix)))
            .take(ROWS)
            .map(|row| {
                let count = calls.get(&row.name).copied().unwrap_or(0);
                let mean = row.own.checked_div(count).unwrap_or(0);
                vec![row.name.clone(), ms(row.own), percent(row.own, whole), count.to_string(), format!("{} µs", mean / 1_000)]
            })
            .collect()
    };
    out.push_str("<h2 id=\"phases\">段の内訳</h2>\n");
    table(out, &["枠", "自分の時間", "%", "回数", "一回の平均"], &pick(&["[段]", "[参照実行]", "[kome]", "[入口]", "(枠の外)"]));
    out.push_str("<h2 id=\"apis\">API</h2>\n");
    table(out, &["API", "自分の時間", "%", "回数", "一回の平均"], &pick(&["[API]"]));
    out.push_str("<h2 id=\"calls\">記録した呼び出し</h2>\n");
    let rows: Vec<Vec<String>> = profile
        .timeline
        .iter()
        .filter_map(|timed| match &timed.mark {
            Mark::Call { api, caller, args, returned } => {
                let args: Vec<String> = args.iter().map(|arg| format!("{arg:#x}")).collect();
                let (eax, error) = match returned {
                    Returned::Value { eax, last_error } => (format!("{eax:#x}"), last_error.map_or_else(|| "?".to_owned(), |error| error.to_string())),
                    Returned::Later => ("後で戻る".to_owned(), String::new()),
                };
                Some(vec![ms(timed.at_ns), api.clone(), caller.clone(), args.join(", "), eax, error])
            }
            Mark::Frame { .. } | Mark::Input(_) | Mark::SoundOpen { .. } | Mark::Sound { .. } | Mark::SoundStarved { .. } | Mark::Gauges(_) | Mark::Stop { .. } => None,
        })
        .collect();
    table(out, &["仮想の時刻", "API", "呼び出し元", "引数", "EAX", "最後のエラー"], &rows);
}

/// ゲストの節: イメージごと、関数ごと、熱いブロック。
///
/// # 契約
/// - 前: なし
/// - 後: イメージごとの命令と時間、ゲストの関数の自分の命令の多い順、ブロックの命令の多い順 (段・回数・一回の命令・返った理由の内訳) の表
/// - 変える: out
fn guest(out: &mut String, profile: &Profile) {
    let steps = total(profile, Weight::Steps);
    out.push_str("<h2 id=\"modules\">ゲストのイメージ</h2>\n");
    let rows: Vec<Vec<String>> = modules(profile).into_iter().take(ROWS).map(|(name, count, ns)| vec![name, count.to_string(), percent(count, steps), ms(ns)]).collect();
    table(out, &["イメージ", "命令", "%", "時間"], &rows);
    out.push_str("<h2 id=\"functions\">ゲストの関数</h2>\n");
    let rows: Vec<Vec<String>> = flat(profile, Weight::Steps).into_iter().filter(|row| row.name.starts_with("[ゲスト]")).take(ROWS).map(|row| vec![row.name, row.own.to_string(), percent(row.own, steps), row.cum.to_string()]).collect();
    table(out, &["関数", "自分の命令", "%", "含む命令"], &rows);
    out.push_str("<h2 id=\"blocks\">熱いブロック</h2>\n");
    let rows: Vec<Vec<String>> = profile
        .blocks
        .iter()
        .take(ROWS)
        .map(|block| {
            let exits: Vec<String> = BlockExit::ALL.iter().filter(|exit| block.exits(**exit) > 0).map(|exit| format!("{} {}", exit.name(), block.exits(*exit))).collect();
            vec![block.place.clone(), format!("{:#010x}", block.entry), block.tier.letter().to_string(), block.calls.to_string(), block.steps.to_string(), block.steps.checked_div(block.calls).unwrap_or(0).to_string(), exits.join("、")]
        })
        .collect();
    table(out, &["入口", "アドレス", "段", "呼び出し", "命令", "一回の命令", "返った理由"], &rows);
    out.push_str("<h2 id=\"stats\">翻訳の数</h2>\n");
    let rows: Vec<Vec<String>> = profile.stats.iter().map(|(key, value)| vec![key.clone(), value.to_string()]).collect();
    table(out, &["名前", "値"], &rows);
}

/// 時系列の図の JSON: 画面 ([仮想, 実時間])、押す入力・音の止まり・停止 ([仮想, 名前])、資源の量 (名前の並びと [仮想, 値…] の行)。
///
/// # 契約
/// - 前: なし
/// - 後: 時系列の出来事を種類ごとに分けた JSON (名前は quote で逃がす) @test(the_report_holds_every_section_and_no_raw_markup)
#[must_use]
pub fn timeline_json(profile: &Profile) -> String {
    let (mut frames, mut inputs, mut starved, mut stops, mut gauges) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for timed in &profile.timeline {
        let at = timed.at_ns;
        match &timed.mark {
            Mark::Frame { .. } => frames.push(format!("[{at},{}]", timed.wall_ns)),
            Mark::Input(kind) if kind.answered() => inputs.push(format!("[{at},{}]", quote(kind.name()))),
            Mark::SoundStarved { stream } => starved.push(format!("[{at},{}]", quote(&format!("流れ {stream}")))),
            Mark::Stop { reason, .. } => stops.push(format!("[{at},{}]", quote(reason))),
            Mark::Gauges(values) => {
                let values: Vec<String> = Gauge::ALL.iter().map(|gauge| values.get(*gauge).to_string()).collect();
                gauges.push(format!("[{at},{}]", values.join(",")));
            }
            Mark::Input(_) | Mark::SoundOpen { .. } | Mark::Sound { .. } | Mark::Call { .. } => {}
        }
    }
    let names: Vec<String> = Gauge::ALL.iter().map(|gauge| quote(gauge.name())).collect();
    format!(
        "{{\"frames\":[{}],\"inputs\":[{}],\"starved\":[{}],\"stops\":[{}],\"gaugeNames\":[{}],\"gauges\":[{}]}}",
        frames.join(","),
        inputs.join(","),
        starved.join(","),
        stops.join(","),
        names.join(","),
        gauges.join(",")
    )
}

/// 記録 `profile` のレポートの HTML。`title` は題。
///
/// # 契約
/// - 前: なし
/// - 後: 外のファイルを読まない一つの HTML: 題、目次、概要・止まった所・実装していない import・時系列・段・API・記録した呼び出し・ゲスト・熱いブロック・翻訳の数・フレームグラフの節 @test(the_report_holds_every_section_and_no_raw_markup)
#[must_use]
pub fn html(profile: &Profile, title: &str) -> String {
    let mut body = String::new();
    body.push_str("<h2 id=\"overview\">概要</h2>\n");
    overview(&mut body, profile);
    stops(&mut body, profile);
    body.push_str("<h2 id=\"timeline\">時系列</h2>\n<div id=\"lanes\"></div><div id=\"charts\"></div>\n");
    phases(&mut body, profile);
    guest(&mut body, profile);
    let flame = crate::flame::html(profile, title);
    let _ = writeln!(body, "<h2 id=\"flame\">フレームグラフ</h2>\n<iframe title=\"フレームグラフ\" srcdoc=\"{}\"></iframe>", escape(&flame).replace('"', "&quot;"));
    crate::flame::fill(PAGE, &[("@TITLE@", &escape(title)), ("@BODY@", &body), ("@DATA@", &timeline_json(profile))])
}

/// ページの型紙。`@TITLE@`・`@BODY@`・`@DATA@` を置き換える。
const PAGE: &str = include_str!("page.html");
