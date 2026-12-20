//! `sake-prof triage`: AI が次の一手を決めるための、少ない語数の JSON。
//!
//! 一つの記録から、止まった理由と呼び出し元、次に実装する API (止めた import と、互換層に無い import の
//! モジュールごとの一覧)、参照実行器へ落ちた理由、時間の多い段と API、熱いブロック、体感の指標の悪い所、
//! 資源の増えを、決まった鍵の名前で返す。値が 0 の欄と空の一覧は書かない (語数を減らす)。時間はマイクロ秒。
//!
//! JSON は [`Json`] の木から書く (手で文字列を繋がないので、括弧と引用と逃がしは形として正しい)。

use core::fmt::Write as _;
use std::collections::BTreeMap;

use sake_meter::event::{Gauge, Mark};
use sake_meter::experience::{Experience, Spread};
use sake_meter::jit::BlockExit;
use sake_meter::profile::Profile;

use crate::report::{Weight, flat, total};
use crate::summary::modules;

/// 128 ビットの大きさを `u64` の範囲へ飽和させる。
fn saturating_u64_from_u128(value: u128) -> u64 {
    match u64::try_from(value) {
        Ok(value) => value,
        Err(_) => u64::MAX,
    }
}

/// JSON の値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Json {
    /// 数。
    Number(u64),
    /// 文。
    Text(String),
    /// 配列。
    List(Vec<Json>),
    /// 物 (鍵の順のまま書く)。
    Object(Vec<(String, Json)>),
}

impl Json {
    /// 鍵と値の対から物を作る。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 鍵の順の物 @test(the_triage_names_the_stop_and_what_to_do_next)
    #[must_use]
    pub fn object(fields: Vec<(&str, Json)>) -> Json {
        Json::Object(fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
    }

    /// 空の配列・空の物・0 か。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 0 の数、空の配列、空の物なら真。文はいつも偽 @test(the_triage_names_the_stop_and_what_to_do_next)
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Json::Number(value) => *value == 0,
            Json::Text(_) => false,
            Json::List(items) => items.is_empty(),
            Json::Object(fields) => fields.is_empty(),
        }
    }

    /// 空白を入れずに `out` へ書く。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: JSON の文 (文は quote で逃がす) を `out` の後に書く @test(the_triage_names_the_stop_and_what_to_do_next)
    /// - 変える: out
    pub fn write(&self, out: &mut String) {
        match self {
            Json::Number(value) => {
                let _ = write!(out, "{value}");
            }
            Json::Text(text) => text_into(text, out),
            Json::List(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Json::Object(fields) => {
                out.push('{');
                for (index, (key, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    text_into(key, out);
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

/// JSON の文を `out` へ書く (引用符・逆斜線・制御文字だけを逃がす。HTML には置かないので `<` はそのまま)。
///
/// # 契約
/// - 前: なし
/// - 後: 引用符と逆斜線を `\` で、制御文字を `\u` で逃がした、引用符で囲んだ文を `out` の後に書く @test(the_triage_names_the_stop_and_what_to_do_next)
/// - 変える: out
fn text_into(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// 空の値を落とした物。
///
/// # 契約
/// - 前: なし
/// - 後: 空でない値の欄だけを順のまま持つ物 @test(the_triage_names_the_stop_and_what_to_do_next)
fn dense(fields: Vec<(&str, Json)>) -> Json {
    let mut kept = Vec::new();
    for (key, value) in fields {
        if !value.is_empty() {
            kept.push((key, value));
        }
    }
    Json::object(kept)
}

/// ナノ秒をマイクロ秒に。
///
/// # 契約
/// - 前: なし
/// - 後: 切り捨てたマイクロ秒の数
const fn micros(nanos: u64) -> Json {
    Json::Number(nanos / 1_000)
}

/// 分布 (マイクロ秒の p50・p95・max と数)。
///
/// # 契約
/// - 前: なし
/// - 後: 数が 0 なら空の物、他は n・p50_us・p95_us・max_us (0 の欄は書かない)
fn spread(value: Spread) -> Json {
    if value.count == 0 {
        return Json::Object(Vec::new());
    }
    dense(vec![("n", Json::Number(value.count)), ("p50_us", micros(value.p50)), ("p95_us", micros(value.p95)), ("max_us", micros(value.max))])
}

/// 止まった所: 最後の停止の EIP と呼び出しの連なり (外側から)。理由は鍵 end に書く。
///
/// # 契約
/// - 前: なし
/// - 後: 停止が無ければ空の物、あれば eip・stack
fn stop(profile: &Profile) -> Json {
    for timed in profile.timeline.iter().rev() {
        if let Mark::Stop { eip, stack, .. } = &timed.mark {
            return Json::object(vec![("eip", Json::Text(format!("{eip:#x}"))), ("stack", Json::List(stack.iter().cloned().map(Json::Text).collect()))]);
        }
    }
    Json::Object(Vec::new())
}

/// 互換層に無い import: 止めたもの (`called`) と、モジュールごとの名前の一覧 (`by_module`)。
///
/// # 契約
/// - 前: なし
/// - 後: called は呼ばれた import の `モジュール!名前`、by_module はモジュールの名前の順に名前の一覧 (空なら書かない)
fn missing(profile: &Profile) -> Json {
    let mut called = Vec::new();
    let mut by_module: BTreeMap<String, Vec<Json>> = BTreeMap::new();
    for item in &profile.missing {
        if item.called {
            called.push(Json::Text(format!("{}!{}", item.module, item.symbol)));
        }
        by_module.entry(item.module.clone()).or_default().push(Json::Text(item.symbol.clone()));
    }
    let modules = Json::Object(by_module.into_iter().map(|(module, names)| (module, Json::List(names))).collect());
    dense(vec![("count", Json::Number(sake::guest::len64(profile.missing.len()))), ("called", Json::List(called)), ("by_module", modules)])
}

/// 枠の名前の頭 `prefix` の枠を、含む時間の多い順に `rows` 個 (名前・含む時間・自分の時間・千分率・回数)。
///
/// # 契約
/// - 前: なし
/// - 後: 頭を除いた名前、含む時間と自分の時間 (マイクロ秒)、含む時間の全体に対する千分率、入った回数の物の配列 (含む時間の多い順)。含む時間が 0 の枠は除く
fn frames(profile: &Profile, prefix: &str, rows: usize) -> Json {
    let whole = total(profile, Weight::Time).max(1);
    let calls: BTreeMap<String, u64> = flat(profile, Weight::Calls).into_iter().map(|row| (row.name, row.own)).collect();
    let mut picked = Vec::new();
    for row in flat(profile, Weight::Time) {
        if row.cum > 0 && row.name.starts_with(prefix) {
            picked.push(row);
        }
    }
    picked.sort_by(|a, b| b.cum.cmp(&a.cum).then_with(|| a.name.cmp(&b.name)));
    let mut out = Vec::new();
    for row in picked.into_iter().take(rows) {
        let permille = saturating_u64_from_u128(u128::from(row.cum).saturating_mul(1000).checked_div(u128::from(whole)).unwrap_or(0));
        let name = row.name.get(prefix.len()..).unwrap_or(&row.name).to_owned();
        out.push(dense(vec![("name", Json::Text(name)), ("us", micros(row.cum)), ("self_us", micros(row.own)), ("permille", Json::Number(permille)), ("calls", Json::Number(calls.get(&row.name).copied().unwrap_or(0)))]));
    }
    Json::List(out)
}

/// 熱いブロック `rows` 個 (位置・段・回数・命令・返った理由)。
///
/// # 契約
/// - 前: なし
/// - 後: 命令の多い順のブロックの物 (返った理由は 0 でないものだけ) の配列
fn blocks(profile: &Profile, rows: usize) -> Json {
    let mut out = Vec::new();
    for block in profile.blocks.iter().take(rows) {
        let mut exits = Vec::new();
        for exit in BlockExit::ALL {
            exits.push((exit_key(exit), Json::Number(block.exits(exit))));
        }
        out.push(dense(vec![
            ("at", Json::Text(block.place.clone())),
            ("tier", Json::Text(block.tier.letter().to_string())),
            ("calls", Json::Number(block.calls)),
            ("steps", Json::Number(block.steps)),
            ("exits", dense(exits)),
        ]));
    }
    Json::List(out)
}

/// 返った理由の鍵。
///
/// # 契約
/// - 前: なし
/// - 後: 理由ごとに違う英字の鍵 @test(the_triage_names_the_stop_and_what_to_do_next)
const fn exit_key(exit: BlockExit) -> &'static str {
    match exit {
        BlockExit::Budget => "budget",
        BlockExit::Next => "next",
        BlockExit::Fault => "fault",
        BlockExit::Trap => "trap",
        BlockExit::Interpret => "interpret",
        BlockExit::Short => "short",
    }
}

/// 体感の指標と資源の増え。
///
/// # 契約
/// - 前: なし
/// - 後: 画面の数、フレームの間隔・入力から表示まで・音が止まってから鳴るまでの分布 (仮想の時刻)、応えなかった入力、音の止まり、資源の最大と増え (0 でないもの)
fn experience(profile: &Profile) -> Json {
    let experience = Experience::of(profile);
    let mut peak = Vec::new();
    let mut growth = Vec::new();
    for gauge in Gauge::ALL {
        peak.push((gauge.name(), Json::Number(experience.peak.get(gauge))));
        growth.push((gauge.name(), Json::Number(experience.growth.get(gauge))));
    }
    dense(vec![
        ("frames", Json::Number(experience.frames)),
        ("frame_gap", spread(experience.frame_gap)),
        ("input_to_frame", spread(experience.input_to_frame)),
        ("unanswered_inputs", Json::Number(experience.unanswered)),
        ("sound_starved", Json::Number(experience.sound_starved)),
        ("sound_gap", spread(experience.sound_gap)),
        ("peak", dense(peak)),
        ("growth", dense(growth)),
    ])
}

/// 記録 `profile` の triage の JSON (`rows` は一覧ごとの上限)。
///
/// # 契約
/// - 前: なし
/// - 後: end・stop・steps・us・missing・fallbacks・phases・apis・modules・blocks・experience・stats・notes の鍵の物 (空の欄は書かない) を一行で、最後に改行 @test(the_triage_names_the_stop_and_what_to_do_next)
#[must_use]
pub fn triage(profile: &Profile, rows: usize) -> String {
    let mut module_rows = Vec::new();
    for (name, steps, ns) in modules(profile).into_iter().take(rows) {
        module_rows.push(dense(vec![("name", Json::Text(name)), ("steps", Json::Number(steps)), ("us", micros(ns))]));
    }
    let mut stats = Vec::new();
    for (key, value) in &profile.stats {
        stats.push((key.as_str(), Json::Number(*value)));
    }
    let root = dense(vec![
        ("end", Json::Text(crate::summary::end(profile))),
        ("stop", stop(profile)),
        ("steps", Json::Number(total(profile, Weight::Steps))),
        ("us", micros(total(profile, Weight::Time))),
        ("missing", missing(profile)),
        ("fallbacks", frames(profile, "[参照実行] ", rows)),
        ("phases", frames(profile, "[段] ", rows)),
        ("apis", frames(profile, "[API] ", rows)),
        ("modules", Json::List(module_rows)),
        ("blocks", blocks(profile, rows)),
        ("experience", experience(profile)),
        ("stats", dense(stats)),
        ("notes", dense(vec![("unbalanced_frames", Json::Number(profile.meta.unbalanced)), ("dropped_events", Json::Number(profile.meta.dropped))])),
    ]);
    let mut out = String::new();
    root.write(&mut out);
    out.push('\n');
    out
}
