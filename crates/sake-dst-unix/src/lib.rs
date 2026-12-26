//! Linux と Mac のゲストの決定的シミュレーション試験 (DST) の世界。
//!
//! 種から一つの世界 ([`Plan`]: 時計、標準出力の失敗と読み手の閉じ、ファイルの置き場所の失敗、標準入力の届き方、kome の資源の上限、
//! 順番の区切り、置く番地のずれ) を決め、OS ごとの試験がゲストをその中で動かして ([`Ran`])、次の性質を確かめる ([`check`])。
//!
//! - panic しない。
//! - 同じ世界なら、終わり方、命令の数、時刻、出力、ファイルの全てが同じ。
//! - 内部の状態の誤りや資源の漏れで止まらない。
//! - 失敗を取り除いた世界 ([`Plan::calm`]) の終わり方と出力は、初めの世界と同じ (順番の区切り、入力の切れ方、番地は、ゲストの
//!   結果を変えない)。これに依るゲストは [`Invariance::None`] にする。
//!
//! この crate は OS を知らない。ゲストを動かすのは crates/sake-linux と crates/sake-mac の tests/dst.rs。

mod host;
mod input;
mod plan;
mod store;

use std::ops::Range;

use kome::Instant;
use sake_dst::{Failure, first_difference, guarded};

pub use host::{ConsoleFault, Host, Refusal};
pub use input::{Arrivals, Feed};
pub use plan::{Plan, Shortage};
pub use store::{Arm, Faulty, StoreFault};

/// 実行が終わった形と、外から見える全て。
#[derive(Debug)]
pub struct Ran<E, F> {
    /// 終わり方。
    pub end: E,
    /// 内部の状態の誤りか資源の漏れで止まったか (どの世界でも起きてはならない)。
    pub broken: bool,
    /// 実行した命令の数。
    pub steps: u64,
    /// 終わったときの時刻。
    pub now: Instant,
    /// 標準出力。
    pub out: Vec<u8>,
    /// 標準エラー出力。
    pub err: Vec<u8>,
    /// ファイルの全て。
    pub files: F,
}

/// 失敗の無い世界どうしで、結果が変わってよいか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invariance {
    /// 順番の区切り、入力の切れ方、番地を変えても、終わり方と出力は同じ。
    Schedule,
    /// 時刻や順番を書き出すゲストなので、比べない。
    None,
}

/// 二つの実行の違う所 (無ければ空)。
fn differences<E: PartialEq + core::fmt::Debug, F: PartialEq>(first: &Ran<E, F>, second: &Ran<E, F>) -> String {
    let mut differences = String::new();
    if first.end != second.end {
        differences.push_str(&format!("\n終わり方: {:?} と {:?}", first.end, second.end));
    }
    if first.steps != second.steps {
        differences.push_str(&format!("\n命令の数: {} と {}", first.steps, second.steps));
    }
    for (name, same) in [("時刻", first.now == second.now), ("ファイル", first.files == second.files)] {
        if !same {
            differences.push_str(&format!("\n{name}が違う"));
        }
    }
    for (name, one, other) in [("標準出力", &first.out, &second.out), ("標準エラー", &first.err, &second.err)] {
        if one != other {
            differences.push_str(&format!("\n{name}が違う{}", first_difference(one, other)));
        }
    }
    differences
}

/// `run` のゲストが `plan` の世界で性質を守るか確かめる。
///
/// # Errors
///
/// 破れた性質。
pub fn check<E, F>(plan: &Plan, invariance: Invariance, run: impl Fn(&Plan) -> Result<Ran<E, F>, String>) -> Result<(), String>
where
    E: PartialEq + core::fmt::Debug,
    F: PartialEq,
{
    let straight = guarded(|| run(plan))?;
    if straight.broken {
        return Err(format!("内部の誤りで止まる: {:?}", straight.end));
    }
    let again = guarded(|| run(plan))?;
    let changes = differences(&straight, &again);
    if !changes.is_empty() {
        return Err(format!("同じ指定で違う実行になる:{changes}"));
    }
    if invariance == Invariance::Schedule {
        let calm = guarded(|| run(&plan.calm()))?;
        let base = guarded(|| run(&Plan::default()))?;
        if calm.end != base.end || calm.out != base.out || calm.err != base.err {
            return Err(format!("失敗が無いのに結果が変わる ({:?}):{}", plan.calm(), differences(&base, &calm)));
        }
    }
    Ok(())
}

/// `run` のゲストを、種 `seeds` の世界で順に確かめる。
///
/// # Errors
///
/// 初めに性質を破った世界を、小さくしたもの。
pub fn explore<E, F>(seeds: Range<u64>, invariance: Invariance, run: impl Fn(&Plan) -> Result<Ran<E, F>, String>) -> Result<(), Box<Failure<Plan>>>
where
    E: PartialEq + core::fmt::Debug,
    F: PartialEq,
{
    sake_dst::explore(seeds, |plan| check(plan, invariance, &run))
}

/// `seeds` の世界ごとに、`first` と `second` の実行が、命令の数と外から見える全てで同じか。同じ世界を二通りの実行器で
/// 動かして比べる。
///
/// # Errors
///
/// 初めに違った世界。
pub fn agree<E, F>(seeds: Range<u64>, first: impl Fn(&Plan) -> Result<Ran<E, F>, String>, second: impl Fn(&Plan) -> Result<Ran<E, F>, String>) -> Result<(), Box<Failure<Plan>>>
where
    E: PartialEq + core::fmt::Debug,
    F: PartialEq,
{
    sake_dst::explore(seeds, |plan| {
        let one = guarded(|| first(plan))?;
        let other = guarded(|| second(plan))?;
        let changes = differences(&one, &other);
        if changes.is_empty() { Ok(()) } else { Err(format!("実行器で違う:{changes}")) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 出力が `plan` の区切りに依るゲスト。
    fn sliced(plan: &Plan) -> Result<Ran<u8, ()>, String> {
        let out = plan.slice.unwrap_or(0).to_le_bytes().to_vec();
        Ok(Ran { end: 0, broken: false, steps: 0, now: Instant::ZERO, out, err: Vec::new(), files: () })
    }

    #[test]
    fn a_result_that_depends_on_the_schedule_is_found() {
        let Err(failure) = explore(0..1000, Invariance::Schedule, sliced) else { panic!("見つからない") };
        assert_eq!(failure.world, Plan { slice: failure.world.slice, ..Plan::default() });
        assert!(failure.world.slice.is_some(), "{failure}");
        assert!(explore(0..100, Invariance::None, sliced).is_ok());
    }

    #[test]
    fn a_broken_run_is_found() {
        let broken = |_: &Plan| Ok(Ran { end: 0, broken: true, steps: 0, now: Instant::ZERO, out: Vec::new(), err: Vec::new(), files: () });
        assert!(explore::<u8, ()>(0..1, Invariance::None, broken).is_err());
    }

    #[test]
    fn executors_that_differ_are_found() {
        let one = |_: &Plan| Ok(Ran { end: 0, broken: false, steps: 1, now: Instant::ZERO, out: Vec::new(), err: Vec::new(), files: () });
        let other = |_: &Plan| Ok(Ran { end: 0, broken: false, steps: 2, now: Instant::ZERO, out: Vec::new(), err: Vec::new(), files: () });
        assert!(agree::<u8, ()>(0..1, one, one).is_ok());
        assert!(agree::<u8, ()>(0..1, one, other).is_err());
    }
}
