//! 一つの世界と、種からの作り方と、小さくする形。

use kome::{Budget, Duration, Limits};
use sake_core::host::{StorageError, WallClock};
use sake_dst::{Rng, World, chance, changed, scaled};
use sake_files::store::{InMemory, StoreError};
use sake_num::Clamped as _;

use crate::host::{ConsoleFault, Host, Refusal};
use crate::input::{Arrivals, Feed};
use crate::store::{Arm, Faulty, StoreFault};

/// ファイルの置き場所の大きさ (どの世界でも同じ。足りなくするのは [`Plan::store`] の失敗)。
const CAPACITY: u64 = 1 << 24;

/// kome の資源の上限を下げる所 (`None` は OS の既定のまま)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shortage {
    /// メモリの内容のバイト数。
    pub backing_bytes: Option<u64>,
    /// メモリの内容の実体の数。
    pub backings: Option<u32>,
    /// 対応づけの数。
    pub mappings: Option<u32>,
    /// 待てる物の数。
    pub objects: Option<u32>,
    /// スレッドの数。
    pub threads: Option<u32>,
}

/// 一つの世界。`None` と空は、OS の試験の既定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 命令一つの時間。
    pub step_cost: Duration,
    /// 時刻 0 の壁時計。
    pub wall: WallClock,
    /// この数の命令の後で、ホストが実行を断る。
    pub halt_after: Option<u64>,
    /// 断る標準出力と標準エラーへの書き込み。
    pub console: Vec<ConsoleFault>,
    /// 失敗するファイルの置き場所の書き換え。
    pub store: Vec<StoreFault>,
    /// 標準入力の届き方と乱数。
    pub arrivals: Arrivals,
    /// 資源の不足。
    pub shortage: Shortage,
    /// kome の一度の実行の区切り。
    pub quantum: Option<u64>,
    /// 順番を替えるまでの命令の数 (Linux のプロセスの順)。
    pub slice: Option<u64>,
    /// futex の同じ列の待ち手を起こす順と、次に進めるスレッドを選ぶ順の種。無ければ待ち始めた順と番号の順。
    pub wake: Option<u64>,
    /// 置き場所を選ばない実行ファイルをずらすページの数 (Mac)。
    pub slide: Option<u64>,
}

impl Default for Plan {
    fn default() -> Plan {
        Plan {
            step_cost: Duration::from_nanos(0),
            wall: WallClock::FIXED,
            halt_after: None,
            console: Vec::new(),
            store: Vec::new(),
            arrivals: Arrivals::default(),
            shortage: Shortage::default(),
            quantum: None,
            slice: None,
            wake: None,
            slide: None,
        }
    }
}

impl Plan {
    /// この世界のホスト。
    #[must_use]
    pub fn host(&self) -> Host {
        Host::new(self.wall, self.step_cost, self.halt_after, self.console.clone())
    }

    /// この世界の標準入力で、中身が `data` のもの。
    #[must_use]
    pub fn feed(&self, data: &[u8]) -> Feed {
        Feed::new(data, self.arrivals)
    }

    /// この世界のファイルの置き場所と、始めのファイルを置いた後で台本を働かせる手元。
    #[must_use]
    pub fn files(&self) -> (Faulty<InMemory>, Arm) {
        Faulty::new(InMemory::new(CAPACITY), self.store.clone())
    }

    /// OS の既定 `base` に、この世界の区切りと不足を入れた資源の上限。
    #[must_use]
    pub const fn limits(&self, base: Limits) -> Limits {
        let Shortage { backing_bytes, backings, mappings, objects, threads } = self.shortage;
        let mut limits = base;
        if let Some(quantum) = self.quantum {
            limits = limits.with_quantum(Budget::new(quantum));
        }
        if let Some(bytes) = backing_bytes {
            limits = limits.with_backing_bytes(bytes);
        }
        if let Some(count) = backings {
            limits = limits.with_backings(count);
        }
        if let Some(count) = mappings {
            limits = limits.with_mappings(count);
        }
        if let Some(count) = objects {
            limits = limits.with_objects(count);
        }
        if let Some(count) = threads {
            limits = limits.with_threads(count);
        }
        limits
    }

    /// この世界から、失敗と不足を取り除いた世界。順番、入力の切れ方、番地、時計は残る。
    #[must_use]
    pub fn calm(&self) -> Plan {
        Plan {
            halt_after: None,
            console: Vec::new(),
            store: Vec::new(),
            arrivals: Arrivals { fails_after: None, random_fails: false, ..self.arrivals },
            shortage: Shortage::default(),
            ..self.clone()
        }
    }
}

/// 種の値を `u32` にする (桁は小さい)。
fn small(rng: &mut Rng, bits: u64) -> u32 {
    u32::clamped(scaled(rng, bits))
}

impl World for Plan {
    fn from_seed(seed: u64) -> Plan {
        let rng = &mut Rng::new(seed);
        let mut plan = Plan::default();
        if chance(rng, 50) {
            plan.step_cost = Duration::from_nanos(scaled(rng, 12));
        }
        if chance(rng, 20) {
            plan.wall.utc = scaled(rng, 60);
        }
        // 順番と入力の切れ方は、失敗の無い世界でも変える。
        if chance(rng, 70) {
            plan.slice = Some(scaled(rng, 17));
        }
        if chance(rng, 50) {
            plan.wake = Some(rng.next());
        }
        if chance(rng, 50) {
            plan.quantum = Some(scaled(rng, 17));
        }
        if chance(rng, 60) {
            plan.arrivals.chunk = Some(small(rng, 13));
        }
        if chance(rng, 30) {
            plan.arrivals.gaps = small(rng, 2);
        }
        if chance(rng, 50) {
            plan.slide = Some(scaled(rng, 14));
        }
        // 失敗の無い世界も残す。
        if chance(rng, 60) {
            for _ in 0..rng.below(3).saturating_add(1) {
                let nth = small(rng, 7).saturating_sub(1);
                match rng.below(6) {
                    0 => {
                        let refusal = if chance(rng, 50) { Refusal::Unread } else { Refusal::Fails(StorageError::Failed) };
                        plan.console.push(ConsoleFault { nth, refusal });
                    }
                    1 => {
                        let error = if chance(rng, 50) { StoreError::Full } else { StoreError::Failed };
                        plan.store.push(StoreFault { nth, error });
                    }
                    2 => plan.arrivals.fails_after = Some(nth),
                    3 => plan.arrivals.random_fails = chance(rng, 30),
                    4 => plan.halt_after = Some(scaled(rng, 20)),
                    _ => match rng.below(5) {
                        0 => plan.shortage.backing_bytes = Some(scaled(rng, 12).saturating_mul(1 << 14)),
                        1 => plan.shortage.backings = Some(small(rng, 10)),
                        2 => plan.shortage.mappings = Some(small(rng, 8)),
                        3 => plan.shortage.objects = Some(small(rng, 8)),
                        _ => plan.shortage.threads = Some(small(rng, 4)),
                    },
                }
            }
        }
        plan
    }

    fn simpler(&self) -> Vec<Plan> {
        let mut plans = changed(
            self,
            &[
                &|plan| *plan = plan.calm(),
                &|plan| plan.console.clear(),
                &|plan| plan.store.clear(),
                &|plan| plan.arrivals = Arrivals::default(),
                &|plan| plan.arrivals.chunk = None,
                &|plan| plan.arrivals.gaps = 0,
                &|plan| plan.arrivals.fails_after = None,
                &|plan| plan.arrivals.random_fails = false,
                &|plan| plan.shortage = Shortage::default(),
                &|plan| plan.halt_after = None,
                &|plan| plan.step_cost = Duration::from_nanos(0),
                &|plan| plan.wall = WallClock::FIXED,
                &|plan| plan.quantum = None,
                &|plan| plan.slice = None,
                &|plan| plan.wake = None,
                &|plan| plan.slide = None,
            ],
        );
        for at in 0..self.console.len() {
            let mut plan = self.clone();
            plan.console.remove(at);
            plans.push(plan);
        }
        for at in 0..self.store.len() {
            let mut plan = self.clone();
            plan.store.remove(at);
            plans.push(plan);
        }
        plans
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_names_one_world_and_every_kind_of_fault_is_made() {
        for seed in 0..200 {
            assert_eq!(Plan::from_seed(seed), Plan::from_seed(seed));
        }
        let plans: Vec<Plan> = (0..3000).map(Plan::from_seed).collect();
        assert!(plans.iter().any(|plan| *plan == plan.calm()));
        let made: [fn(&Plan) -> bool; 7] = [
            |plan| plan.console.iter().any(|fault| fault.refusal == Refusal::Unread),
            |plan| plan.store.iter().any(|fault| fault.error == StoreError::Full),
            |plan| plan.arrivals.fails_after.is_some(),
            |plan| plan.arrivals.random_fails,
            |plan| plan.halt_after.is_some(),
            |plan| plan.shortage != Shortage::default(),
            |plan| plan.slide.is_some(),
        ];
        for (at, one) in made.iter().enumerate() {
            assert!(plans.iter().any(one), "{at}");
        }
    }

    #[test]
    fn simpler_worlds_differ_from_the_world() {
        for plan in (0..100).map(Plan::from_seed) {
            assert!(plan.simpler().iter().all(|simpler| *simpler != plan));
        }
        assert!(Plan::default().simpler().is_empty());
    }
}
