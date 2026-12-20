//! 記録の要約: 体感の指標と全体の数を、名前の決まった数の並び ([`measures`]) にする。`summary` は
//! それを `名前 値` の行で書き (性能のゲートや手元の比較が読む)、`diff` は二つの記録の並びを比べる。
//! ゲストのイメージごとの命令と時間 ([`modules`]) もここで数える。

use core::fmt::Write as _;
use std::collections::BTreeMap;

use sake_meter::u64_from_usize;
use sake_meter::event::{Gauge, Mark};
use sake_meter::experience::{Experience, Spread};
use sake_meter::profile::Profile;

use crate::report::{Weight, total};

/// ゲストの枠の印。
const GUEST: &str = "[ゲスト] ";

/// 記録の終わり方 (最後の停止の出来事の理由。無ければ「記録に無い」)。
///
/// # 契約
/// - 前: なし
/// - 後: 時系列の最後の停止の理由。停止が無ければ「記録に無い」 @test(the_summary_names_every_measure_once)
#[must_use]
pub fn end(profile: &Profile) -> String {
    profile
        .timeline
        .iter()
        .rev()
        .find_map(|timed| match &timed.mark {
            Mark::Stop { reason, .. } => Some(reason.clone()),
            Mark::Frame { .. } | Mark::Input(_) | Mark::SoundOpen { .. } | Mark::Sound { .. } | Mark::SoundStarved { .. } | Mark::Gauges(_) | Mark::Call { .. } => None,
        })
        .unwrap_or_else(|| "記録に無い".to_owned())
}

/// 分布を名前の頭 `name` で並びへ足す。
///
/// # 契約
/// - 前: なし
/// - 後: `name.count`・`name.p50`・`name.p95`・`name.max` を足す
/// - 変える: out
fn spread(out: &mut Vec<(String, u64)>, name: &str, value: Spread) {
    out.push((format!("{name}.count"), value.count));
    out.push((format!("{name}.p50"), value.p50));
    out.push((format!("{name}.p95"), value.p95));
    out.push((format!("{name}.max"), value.max));
}

/// 記録の数の並び (名前は記録が違っても同じ順で、翻訳の数の `stat.` の行だけは記録にあるものを足す)。
///
/// # 契約
/// - 前: なし
/// - 後: 全体の時間と命令、閉じ忘れと捨てた出来事、体感の指標 (時間はナノ秒)、資源の山と増え、実装していない import の数と呼ばれた数、記録した呼び出しの数、ブロックの数、記録の数 (`stat.` を付けて) の並び。名前は重ならない @test(the_summary_names_every_measure_once)
#[must_use]
pub fn measures(profile: &Profile) -> Vec<(String, u64)> {
    let experience = Experience::of(profile);
    let mut out = vec![
        ("time.total_ns".to_owned(), total(profile, Weight::Time)),
        ("steps.total".to_owned(), total(profile, Weight::Steps)),
        ("meta.unbalanced".to_owned(), profile.meta.unbalanced),
        ("meta.dropped".to_owned(), profile.meta.dropped),
        ("frames".to_owned(), experience.frames),
    ];
    spread(&mut out, "frame_gap", experience.frame_gap);
    spread(&mut out, "frame_gap_wall", experience.frame_gap_wall);
    spread(&mut out, "input_to_frame", experience.input_to_frame);
    spread(&mut out, "input_to_frame_wall", experience.input_to_frame_wall);
    out.push(("input.unanswered".to_owned(), experience.unanswered));
    out.push(("sound.starved".to_owned(), experience.sound_starved));
    spread(&mut out, "sound_gap", experience.sound_gap);
    for gauge in Gauge::ALL {
        out.push((format!("peak.{}", gauge.name()), experience.peak.get(gauge)));
        out.push((format!("growth.{}", gauge.name()), experience.growth.get(gauge)));
    }
    let count = |items: usize| u64_from_usize(items);
    out.push(("missing.count".to_owned(), count(profile.missing.len())));
    out.push(("missing.called".to_owned(), count(profile.missing.iter().filter(|missing| missing.called).count())));
    out.push(("calls.captured".to_owned(), count(profile.timeline.iter().filter(|timed| matches!(timed.mark, Mark::Call { .. })).count())));
    out.push(("blocks.count".to_owned(), count(profile.blocks.len())));
    for (key, value) in &profile.stats {
        out.push((format!("stat.{key}"), *value));
    }
    out
}

/// `summary` の文章: 一行目に終わり方、続いて数の並びを `名前 値` の行で。
///
/// # 契約
/// - 前: なし
/// - 後: `end <終わり方>` の行と、measures の各行 @test(the_summary_names_every_measure_once)
#[must_use]
pub fn summary(profile: &Profile) -> String {
    let mut text = format!("end {}\n", end(profile));
    for (name, value) in measures(profile) {
        let _ = writeln!(text, "{name} {value}");
    }
    text
}

/// 二つの記録の数の並びの違い (違うものだけ、名前の順)。
///
/// # 契約
/// - 前: なし
/// - 後: 終わり方が違えば両方を、片方だけの名前は無い方を 0 として、値が違う名前ごとに旧・新・違い (新 - 旧) の行 @test(diff_shows_what_moved_between_two_profiles)
#[must_use]
pub fn diff_measures(base: &Profile, new: &Profile) -> String {
    let mut text = String::new();
    let (old_end, new_end) = (end(base), end(new));
    if old_end != new_end {
        let _ = writeln!(text, "終わり方: 旧 {old_end} → 新 {new_end}");
    }
    let before: BTreeMap<String, u64> = measures(base).into_iter().collect();
    let after: BTreeMap<String, u64> = measures(new).into_iter().collect();
    let names: std::collections::BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    for name in names {
        let (old, now) = (before.get(name).copied().unwrap_or(0), after.get(name).copied().unwrap_or(0));
        if old != now {
            let _ = writeln!(text, "{name}: {old} → {now} ({:+})", i128::from(now).saturating_sub(i128::from(old)));
        }
    }
    text
}

/// ゲストの枠の名前のイメージ (`[ゲスト] game.exe+0x10` も `[ゲスト] 頁 game.exe+0x1000` も
/// `[ゲスト] msvcrt.dll!memcpy` も `[ゲスト] ?(game.exe+0x20 から間接)` も、そのイメージ)。
///
/// # 契約
/// - 前: なし
/// - 拒む: ゲストの枠でなければ `None`
/// - 後: 枠の名前からイメージの名前 (どのイメージにも無いアドレスは「(イメージの外)」) @test(guest_time_is_summed_per_module)
#[must_use]
pub fn module_of(name: &str) -> Option<String> {
    let rest = name.strip_prefix(GUEST)?;
    let rest = rest.strip_prefix("頁 ").unwrap_or(rest);
    let rest = rest.strip_prefix("?(").unwrap_or(rest);
    if rest.starts_with("0x") {
        return Some("(イメージの外)".to_owned());
    }
    let end = rest.find(['+', '!']).unwrap_or(rest.len());
    Some(rest.get(..end).unwrap_or(rest).to_owned())
}

/// ゲストのイメージごとの命令と時間 (命令の多い順)。行は、その連なりの一番内側のゲストの枠の
/// イメージに数える。ただし、その内側に互換層の枠 (API・入口・kome の操作) がある行は、ゲストの外の
/// 費用なので数えない (翻訳と参照実行器の枠はそのイメージのコードの費用として数える)。
///
/// # 契約
/// - 前: なし
/// - 後: イメージの名前ごとに、一番内側のゲストの枠がそのイメージで、その内側に `[API]`・`[入口]`・`[kome]` の枠が無い行の命令と時間の和を、命令の多い順 (同じなら名前の順) に @test(guest_time_is_summed_per_module)
#[must_use]
pub fn modules(profile: &Profile) -> Vec<(String, u64, u64)> {
    let mut table: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for row in &profile.rows {
        let Some(at) = row.stack.iter().rposition(|name| name.starts_with(GUEST)) else { continue };
        let inner = row.stack.iter().skip(at.saturating_add(1));
        if inner.clone().any(|name| name.starts_with("[API]") || name.starts_with("[入口]") || name.starts_with("[kome]")) {
            continue;
        }
        let Some(module) = row.stack.get(at).and_then(|name| module_of(name)) else { continue };
        let entry = table.entry(module).or_default();
        entry.0 = entry.0.saturating_add(row.steps);
        entry.1 = entry.1.saturating_add(row.self_ns);
    }
    let mut rows: Vec<(String, u64, u64)> = table.into_iter().map(|(name, (steps, ns))| (name, steps, ns)).collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows
}
