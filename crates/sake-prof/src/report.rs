//! 記録の読み方: 枠の名前ごとの表 (top)、畳んだ連なり (folded)、二つの記録の比較 (diff)。
//!
//! 枠の名前ごとに、自分だけの値 (その枠が一番内側だった行の和) と、含む値 (その枠を連なりに含む
//! 行の和。一つの行で同じ名前が何度現れても一度だけ数える) を出す。

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use sake_meter::profile::{Profile, Row};

/// 数える値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// 時間 (ナノ秒)。
    Time,
    /// ゲストの命令の数。
    Steps,
    /// 確保のバイト数。
    Bytes,
    /// 確保の回数。
    Allocs,
    /// 枠に入った回数。
    Calls,
}

impl Weight {
    /// 全ての値。
    pub const ALL: [Weight; 5] = [Weight::Time, Weight::Steps, Weight::Bytes, Weight::Allocs, Weight::Calls];

    /// 選択肢の名前。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 値ごとに違う名前 @test(weights_are_read_back_by_name)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Weight::Time => "time",
            Weight::Steps => "steps",
            Weight::Bytes => "bytes",
            Weight::Allocs => "allocs",
            Weight::Calls => "calls",
        }
    }

    /// 名前から。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 知らない名前なら `None`
    /// - 後: その名前の値 @test(weights_are_read_back_by_name)
    #[must_use]
    pub fn from_name(name: &str) -> Option<Weight> {
        Weight::ALL.into_iter().find(|weight| weight.name() == name)
    }

    /// 行の値。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 行の、この種類の値 @test(top_counts_own_and_cumulative_values_once_per_row)
    #[must_use]
    pub const fn of(self, row: &Row) -> u64 {
        match self {
            Weight::Time => row.self_ns,
            Weight::Steps => row.steps,
            Weight::Bytes => row.alloc_bytes,
            Weight::Allocs => row.allocs,
            Weight::Calls => row.calls,
        }
    }

    /// 値を読める形にする (時間はミリ秒、バイトは KiB)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 時間はミリ秒 (小数 3 桁)、バイトは KiB (小数 1 桁)、他は数そのもの @test(weights_are_read_back_by_name)
    #[must_use]
    pub fn show(self, value: u64) -> String {
        match self {
            Weight::Time => format!("{}.{:03}ms", value / 1_000_000, (value / 1_000) % 1_000),
            Weight::Bytes => format!("{}.{}KiB", value / 1024, (value % 1024).saturating_mul(10) / 1024),
            Weight::Steps | Weight::Allocs | Weight::Calls => value.to_string(),
        }
    }
}

/// 根の行 (どの枠の中でもなかった分) の名前。
pub const OUTSIDE: &str = "(枠の外)";

/// 一つの枠の名前の値。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flat {
    /// 枠の名前。
    pub name: String,
    /// 自分だけの値。
    pub own: u64,
    /// 含む値。
    pub cum: u64,
}

/// 行の一番内側の枠の名前 (根なら [`OUTSIDE`])。
///
/// # 契約
/// - 前: なし
/// - 後: 行の連なりの最後の名前。空なら OUTSIDE @test(top_counts_own_and_cumulative_values_once_per_row)
#[must_use]
pub fn leaf(row: &Row) -> &str {
    row.stack.last().map_or(OUTSIDE, String::as_str)
}

/// 枠の名前ごとの自分だけの値と含む値。自分だけの値の大きい順 (同じなら名前の順)。
///
/// # 契約
/// - 前: なし
/// - 後: 現れた全ての名前 (根は OUTSIDE) の、自分だけの値 (一番内側だった行の和) と含む値 (連なりに含む行の和、一つの行では一度) を、自分だけの値の大きい順に @test(top_counts_own_and_cumulative_values_once_per_row) @test(any_profile_keeps_its_total_in_the_table)
#[must_use]
pub fn flat(profile: &Profile, weight: Weight) -> Vec<Flat> {
    let mut table: BTreeMap<&str, Flat> = BTreeMap::new();
    for row in &profile.rows {
        let value = weight.of(row);
        let leaf = leaf(row);
        let entry = table.entry(leaf).or_insert_with(|| Flat { name: leaf.to_owned(), own: 0, cum: 0 });
        entry.own = entry.own.saturating_add(value);
        let mut names: BTreeSet<&str> = row.stack.iter().map(String::as_str).collect();
        names.insert(leaf);
        for name in names {
            let entry = table.entry(name).or_insert_with(|| Flat { name: name.to_owned(), own: 0, cum: 0 });
            entry.cum = entry.cum.saturating_add(value);
        }
    }
    let mut rows: Vec<Flat> = table.into_values().collect();
    rows.sort_by(|a, b| b.own.cmp(&a.own).then_with(|| a.name.cmp(&b.name)));
    rows
}

/// 記録の全体の値。
///
/// # 契約
/// - 前: なし
/// - 後: 全ての行の値の和 (上は飽和) @test(any_profile_keeps_its_total_in_the_table)
#[must_use]
pub fn total(profile: &Profile, weight: Weight) -> u64 {
    profile.rows.iter().fold(0u64, |sum, row| sum.saturating_add(weight.of(row)))
}

/// 全体に対する百分率 (小数 1 桁)。
///
/// # 契約
/// - 前: なし
/// - 後: `part` の `whole` に対する百分率を小数 1 桁で。`whole` が 0 なら 0.0% @test(top_counts_own_and_cumulative_values_once_per_row)
#[must_use]
pub fn percent(part: u64, whole: u64) -> String {
    let tenths = u128::from(part).saturating_mul(1000).checked_div(u128::from(whole)).unwrap_or(0);
    format!("{}.{}%", tenths / 10, tenths % 10)
}

/// 記録の全体についての注意 (閉じ忘れ、計測そのものの費用、標本の間隔)。
///
/// # 契約
/// - 前: なし
/// - 後: 標本の間隔、時計を読んだ回数とその費用の見積もり (全体の時間に対する割合)、閉じ忘れがあればその警告の行 @test(top_counts_own_and_cumulative_values_once_per_row)
#[must_use]
pub fn notes(profile: &Profile) -> String {
    let meta = profile.meta;
    let mut text = String::new();
    let whole = total(profile, Weight::Time);
    let overhead = meta.clock_reads.saturating_mul(meta.read_cost_ns);
    let sampling = meta.sampling.map_or_else(|| "取らない".to_owned(), |every| format!("{every} 命令ごと"));
    let _ = writeln!(text, "全体 {}、ゲストの命令 {}、標本 {sampling}", Weight::Time.show(whole), total(profile, Weight::Steps));
    let _ = writeln!(text, "時計を読んだ回数 {} (一回 {} ns の見積もりで計 {}、全体の {})", meta.clock_reads, meta.read_cost_ns, Weight::Time.show(overhead), percent(overhead, whole));
    if meta.unbalanced > 0 {
        let _ = writeln!(text, "警告: 閉じ忘れた枠が {} 個ある (計測点の誤り。時間の割り振りが崩れている)", meta.unbalanced);
    }
    text
}

/// 枠の名前ごとの表。`kind` があればその種類の印 (`[段]`・`[API]`・`[kome]`・`[ゲスト]`・`[入口]`) の
/// 名前だけ、`limit` 行まで。
///
/// # 契約
/// - 前: なし
/// - 後: 全体についての注意と、自分だけの値の大きい順の (種類で絞った) `limit` 行の表 (自分だけ・その割合・含む・その割合・名前) @test(top_counts_own_and_cumulative_values_once_per_row)
#[must_use]
pub fn top(profile: &Profile, weight: Weight, kind: Option<&str>, limit: usize) -> String {
    let whole = total(profile, weight);
    let mut text = notes(profile);
    let _ = writeln!(text, "{:>14} {:>6} {:>14} {:>6}  枠", format!("自分 ({})", weight.name()), "%", "含む", "%");
    let rows = flat(profile, weight).into_iter().filter(|row| kind.is_none_or(|kind| row.name.starts_with(&format!("[{kind}]"))));
    for row in rows.take(limit) {
        let _ = writeln!(text, "{:>14} {:>6} {:>14} {:>6}  {}", weight.show(row.own), percent(row.own, whole), weight.show(row.cum), percent(row.cum, whole), row.name);
    }
    text
}

/// 畳んだ連なり (`枠;枠;枠 値` の行。フレームグラフの道具が読む形)。値が 0 の行は書かない。
///
/// # 契約
/// - 前: なし
/// - 後: 値が 0 でない行ごとに、連なり (根は OUTSIDE) と値の行 @test(folded_stacks_keep_every_nonzero_row)
#[must_use]
pub fn folded(profile: &Profile, weight: Weight) -> String {
    let mut text = String::new();
    for row in &profile.rows {
        let value = weight.of(row);
        if value == 0 {
            continue;
        }
        let stack = if row.stack.is_empty() { OUTSIDE.to_owned() } else { row.stack.join(";") };
        let _ = writeln!(text, "{stack} {value}");
    }
    text
}

/// 二つの記録 (`base` と `new`) の、枠の名前ごとの違い。違いの絶対値の大きい順に `limit` 行。
///
/// # 契約
/// - 前: なし
/// - 後: 両方の全体の値と違い、両方に現れた全ての名前の自分だけの値と含む値の違い (新 - 旧) を、自分だけの値の違いの絶対値の大きい順に `limit` 行 @test(diff_shows_what_moved_between_two_profiles)
#[must_use]
pub fn diff(base: &Profile, new: &Profile, weight: Weight, limit: usize) -> String {
    let before: BTreeMap<String, Flat> = flat(base, weight).into_iter().map(|row| (row.name.clone(), row)).collect();
    let after: BTreeMap<String, Flat> = flat(new, weight).into_iter().map(|row| (row.name.clone(), row)).collect();
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let mut rows: Vec<(i128, i128, u64, u64, &String)> = names
        .into_iter()
        .map(|name| {
            let old = before.get(name).cloned().unwrap_or_default();
            let now = after.get(name).cloned().unwrap_or_default();
            (i128::from(now.own).saturating_sub(i128::from(old.own)), i128::from(now.cum).saturating_sub(i128::from(old.cum)), old.own, now.own, name)
        })
        .collect();
    rows.sort_by(|a, b| b.0.unsigned_abs().cmp(&a.0.unsigned_abs()).then_with(|| a.4.cmp(b.4)));
    let (old_total, new_total) = (total(base, weight), total(new, weight));
    let mut text = String::new();
    let _ = writeln!(text, "全体 ({}): 旧 {} → 新 {} ({})", weight.name(), weight.show(old_total), weight.show(new_total), signed(weight, i128::from(new_total).saturating_sub(i128::from(old_total))));
    let _ = writeln!(text, "{:>14} {:>14} {:>14} {:>14}  枠", "自分の違い", "含むの違い", "旧の自分", "新の自分");
    for (own, cum, old, now, name) in rows.into_iter().take(limit) {
        let _ = writeln!(text, "{:>14} {:>14} {:>14} {:>14}  {name}", signed(weight, own), signed(weight, cum), weight.show(old), weight.show(now));
    }
    text
}

/// 符号つきの値を読める形にする。
///
/// # 契約
/// - 前: なし
/// - 後: 正なら `+`、負なら `-` を付けた、絶対値の読める形 @test(diff_shows_what_moved_between_two_profiles)
#[must_use]
pub fn signed(weight: Weight, value: i128) -> String {
    let magnitude = match u64::try_from(value.unsigned_abs()) {
        Ok(magnitude) => magnitude,
        Err(_) => u64::MAX,
    };
    let sign = if value < 0 { "-" } else { "+" };
    format!("{sign}{}", weight.show(magnitude))
}
