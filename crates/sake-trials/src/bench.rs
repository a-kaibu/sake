//! 実ゲームの体験版の継続ベンチ: `sake prof summary` の数を、体験版ごとの基準 (docs/trial-bench/<sha>.tsv) と照らす。
//!
//! 体験版は仮想の時計で動かすので、同じビルドからは同じ数になる。届いた命令の数・終わり方・画面の数・翻訳と参照実行の数・資源の最大は、増えても
//! 減っても落ちる。照らす相手はいつも基準の数なので、小さい差が積もっても見逃さない。

use std::collections::{BTreeMap, BTreeSet};

/// 数の名前と値 (値は空白を含みうる: 終わり方)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Numbers(BTreeMap<String, String>);

/// どのプロセスにも読み込む sake 自身の DLL に関数を足すと、体験版の動きが同じでもゲストのメモリの量がページの単位で動く。同じとみなす差 (バイト) は、
/// 一番小さい体験版の最大 (約 6.7 MB) の 1 %。
const MEMORY_SLACK: u64 = 64 * 1024;
/// 番地がずれると、翻訳したコードと通訳のどちらで動かすかが実行の切れ目で一、二命令ずつ移る。同じとみなす差 (命令の数)。
const STEP_SLACK: u64 = 16;
/// 番地で引く表の当たり外れも番地で動く。同じとみなす差 (基準に対する千分率)。
const PLACED_PER_MILLE: u64 = 5;

/// 数 `key` の、基準 `expected` と同じとみなす差。
fn slack(key: &str, expected: u64) -> u64 {
    let steps = ["growth", "peak", "stat.jit"].iter().any(|scope| key.strip_prefix(scope).is_some_and(|kind| [".compiled", ".interpreted"].contains(&kind)));
    match key {
        _ if steps => STEP_SLACK,
        "stat.jit.optimized_steps" | "stat.fallback.short" => STEP_SLACK,
        "stat.jit.calls" | "stat.jit.links" => expected.saturating_mul(PLACED_PER_MILLE) / 1000,
        _ if key.ends_with("guest_bytes") => MEMORY_SLACK,
        _ => 0,
    }
}

/// 数 `key` が基準と同じか。
fn same(key: &str, expected: &str, got: &str) -> bool {
    match (expected.parse::<u64>(), got.parse::<u64>()) {
        (Ok(expected), Ok(got)) => expected.abs_diff(got) <= slack(key, expected),
        _ => expected == got,
    }
}

/// 照らさない数か。実時間は機械で変わる。まだ無い関数の数は体験版の動きによらず API の一覧だけで決まり、照らすと、関数を一つ足す度に全ての基準が
/// 変わって、開いている全ての PR と衝突する。
fn shown_only(key: &str) -> bool {
    key.starts_with("time.") || key.contains("_wall") || key == "missing.count"
}

impl Numbers {
    /// `sake prof summary` の出力 (`名前 値` の行) を読む。
    #[must_use]
    pub fn of_summary(text: &str) -> Self {
        Self(text.lines().filter(|line| !line.trim().is_empty()).map(|line| line.split_once(' ').unwrap_or((line, ""))).map(|(key, value)| (key.to_owned(), value.to_owned())).collect())
    }

    /// 基準の表を読む。
    #[must_use]
    pub fn of_table(text: &str) -> Self {
        let rows = text.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
        Self(rows.map(|line| line.split_once('\t').unwrap_or((line, ""))).map(|(key, value)| (key.to_owned(), value.to_owned())).collect())
    }

    /// 基準の表。
    #[must_use]
    pub fn table(&self) -> String {
        let mut text = "# 数\t値 (sake-trials bench --update が書く。仮想の時計で Node (V8) で動かした sake prof summary)\n".to_owned();
        for (key, value) in &self.0 {
            text.push_str(&format!("{key}\t{value}\n"));
        }
        text
    }

    /// 数 `key` を見せる形で。
    #[must_use]
    pub fn shown(&self, key: &str) -> &str {
        self.0.get(key).map_or("?", String::as_str)
    }

    fn count(&self, key: &str) -> Option<u64> {
        self.0.get(key)?.parse().ok()
    }

    /// 動かす重さ。翻訳したコードを呼ぶ数は、動かす時間の順にほぼ従う。
    #[must_use]
    pub fn cost(&self) -> u64 {
        self.count("stat.jit.calls").unwrap_or(0)
    }

    /// 照らす数だけ。
    #[must_use]
    pub fn gated(mut self) -> Self {
        self.0.retain(|key, _| !shown_only(key));
        self
    }

    /// 基準 `self` と測った数 `got` の違いの説明 (同じなら空)。
    #[must_use]
    pub fn compare(&self, got: &Self) -> Vec<String> {
        let keys: BTreeSet<&String> = self.0.keys().chain(got.0.keys()).collect();
        keys.into_iter()
            .filter_map(|key| match (self.0.get(key), got.0.get(key)) {
                (Some(expected), Some(got)) if same(key, expected, got) => None,
                (expected, got) => {
                    let text = |value: Option<&String>| value.map_or_else(|| "無い".to_owned(), String::clone);
                    Some(format!("{key}: 基準 {} → {}", text(expected), text(got)))
                }
            })
            .collect()
    }

    /// 測った数 `got` で書き直した基準。同じとみなす数は、小さい差が積もらないように前の基準のまま残す。
    ///
    /// # Errors
    ///
    /// 前より少ない命令で、前と違う扱わない使い方に当たって止まる。前に通っていた使い方を断っているので、書き直さずに直す。
    pub fn updated(&self, got: Self) -> Result<Self, String> {
        let (before, end) = (self.0.get("end"), got.0.get("end"));
        if let (Some(from), Some(to), Some(end)) = (self.count("steps.total"), got.count("steps.total"), end)
            && to < from
            && end.starts_with("Unsupported(")
            && before != Some(end)
        {
            return Err(format!("前より手前で止まる ({from} → {to} 命令、{end})。前に通っていた使い方を断っているので直す (前の数が誤りなら、基準を消してから書き直す)"));
        }
        let settle = |(key, value): (String, String)| match self.0.get(&key) {
            Some(before) if same(&key, before, &value) => (key, before.clone()),
            _ => (key, value),
        };
        Ok(Self(got.0.into_iter().map(settle).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::Numbers;

    fn numbers(pairs: &[(&str, &str)]) -> Numbers {
        Numbers::of_summary(&pairs.iter().map(|(key, value)| [*key, " ", *value, "\n"].concat()).collect::<String>())
    }

    #[test]
    fn the_numbers_survive_their_table() {
        let got = numbers(&[("end", "Unsupported(Api { name: \"x\" })"), ("frames", "3")]);
        assert_eq!(Numbers::of_table(&got.table()), got);
        assert_eq!((got.shown("frames"), got.shown("gone")), ("3", "?"));
    }

    #[test]
    fn any_change_is_told_and_the_shown_only_numbers_are_not() {
        let base = numbers(&[("frames", "3"), ("end", "StepLimit"), ("old", "1")]);
        assert_eq!(base.compare(&base), [""; 0]);
        let got = numbers(&[("frames", "4"), ("end", "Halted"), ("new", "1")]);
        assert_eq!(base.compare(&got), ["end: 基準 StepLimit → Halted", "frames: 基準 3 → 4", "new: 基準 無い → 1", "old: 基準 1 → 無い"]);
        assert_eq!(numbers(&[("time.total", "1"), ("a_wall.p50", "1"), ("missing.count", "9"), ("frames", "3")]).gated(), numbers(&[("frames", "3")]));
    }

    #[test]
    fn a_number_moved_by_addresses_alone_is_the_same() {
        for (key, from, within, beyond) in [
            ("peak.guest_bytes", 11_000_000_u64, 65_536, 65_537),
            ("stat.jit.compiled", 1000, 16, 17),
            ("growth.interpreted", 1000, 16, 17),
            ("stat.jit.optimized_steps", 1000, 16, 17),
            ("stat.jit.calls", 100_000, 500, 501),
            ("stat.jit.links", 100_000, 500, 501),
            ("other.compiled", 1000, 0, 1),
            ("steps.total", 1000, 0, 1),
        ] {
            let base = numbers(&[(key, &from.to_string())]);
            for (by, fine) in [(within, true), (beyond, false)] {
                for to in [from + by, from - by] {
                    let got = numbers(&[(key, &to.to_string())]);
                    assert_eq!(base.compare(&got).is_empty(), fine, "{key} {to}");
                    assert_eq!(base.updated(got.clone()).unwrap(), if fine { base.clone() } else { got }, "{key} {to}");
                }
            }
        }
    }

    #[test]
    fn a_run_refused_earlier_than_before_is_not_a_new_baseline() {
        let base = numbers(&[("end", "StepLimit"), ("steps.total", "30")]);
        for (end, steps, fine) in [("Unsupported(A)", "29", false), ("Unsupported(A)", "31", true), ("Halted", "20", true)] {
            assert_eq!(base.updated(numbers(&[("end", end), ("steps.total", steps)])).is_ok(), fine, "{end} {steps}");
        }
        let base = numbers(&[("end", "Unsupported(A)"), ("steps.total", "30")]);
        assert!(base.updated(numbers(&[("end", "Unsupported(A)"), ("steps.total", "20")])).is_ok());
        assert!(Numbers::default().updated(base).is_ok());
    }
}
