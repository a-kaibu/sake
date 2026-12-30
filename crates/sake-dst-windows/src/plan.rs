//! 種から決まる、ホストの振る舞いの計画。

use super::*;

/// 一つの要素 (空なら `None`)。
pub(super) fn pick<T: Copy>(rng: &mut Rng, items: &[T]) -> Option<T> {
    items.get(host_len(u32::clamped(rng.below(len64(items.len()))))).copied()
}

/// 一つの世界。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// ホストの振る舞い (全ての呼び出しに同じもの)。
    pub behavior: Behavior,
    /// 呼び出しごとの失敗と遅れ。
    pub script: Script,
    /// kome の資源の上限。実行の区切り (`quantum`) はスレッドの順を、他はメモリと資源の不足を決める。
    pub limits: Limits,
    /// 保存して開き直すまでに実行する命令の数 (順に使い、尽きたら終わりまで)。
    pub saves: Vec<u64>,
    /// 利用者の操作 (届く時刻と出来事)。
    pub inputs: Vec<(Instant, InputEvent)>,
}

impl Default for Plan {
    fn default() -> Plan {
        Plan { behavior: Behavior::default(), script: Script::default(), limits: Limits::DEFAULT, saves: Vec::new(), inputs: Vec::new() }
    }
}

impl World for Plan {
    fn from_seed(seed: u64) -> Plan {
        let rng = &mut Rng::new(seed);
        let mut plan = Plan { behavior: behavior(rng), ..Plan::default() };
        // 失敗の無い世界も残し、実行が終わりまで進む道を確かめる。
        let faults = if chance(rng, 40) { 0 } else { rng.below(4).saturating_add(1) };
        for _ in 0..faults {
            plan.script.faults.push(fault(rng));
        }
        if chance(rng, 50) {
            for _ in 0..rng.below(8).saturating_add(1) {
                plan.script.delays.push(Duration::from_nanos(scaled(rng, 28)));
            }
        }
        if chance(rng, 70) {
            plan.limits = plan.limits.with_quantum(Budget::new(scaled(rng, 17)));
        }
        if chance(rng, 10) {
            plan.limits = plan.limits.with_backing_bytes(scaled(rng, 12).saturating_mul(1 << 16));
        }
        if chance(rng, 5) {
            plan.limits = plan.limits.with_backings(u32::clamped(scaled(rng, 8)));
        }
        if chance(rng, 5) {
            plan.limits = plan.limits.with_objects(u32::clamped(scaled(rng, 8)));
        }
        if chance(rng, 5) {
            plan.limits = plan.limits.with_threads(u32::clamped(scaled(rng, 4)));
        }
        if chance(rng, 5) {
            plan.limits = plan.limits.with_ios(u32::clamped(scaled(rng, 4)));
        }
        for _ in 0..rng.below(6) {
            plan.saves.push(scaled(rng, 18));
        }
        if chance(rng, 60) {
            plan.inputs = input::session(rng);
        }
        plan
    }

    fn simpler(&self) -> Vec<Plan> {
        let mut plans = Vec::new();
        let default = Plan::default();
        let mut change = |edit: &dyn Fn(&mut Plan)| {
            let mut plan = self.clone();
            edit(&mut plan);
            if plan != *self {
                plans.push(plan);
            }
        };
        change(&|plan| plan.saves.clear());
        change(&|plan| plan.inputs.clear());
        change(&|plan| plan.script = Script::default());
        change(&|plan| plan.behavior = default.behavior);
        change(&|plan| plan.limits = default.limits);
        for at in 0..self.saves.len() {
            change(&|plan| {
                plan.saves.remove(at);
            });
        }
        // 操作は多いので、半分ずつ落としてから一つずつ落とす。
        let half = self.inputs.len() / 2;
        change(&|plan| plan.inputs.truncate(half));
        change(&|plan| {
            plan.inputs.drain(..half);
        });
        for at in 0..self.inputs.len() {
            change(&|plan| {
                plan.inputs.remove(at);
            });
        }
        for at in 0..self.script.faults.len() {
            change(&|plan| {
                plan.script.faults.remove(at);
            });
        }
        change(&|plan| plan.script.delays.clear());
        change(&|plan| plan.behavior.latency = default.behavior.latency);
        change(&|plan| plan.behavior.timing = default.behavior.timing);
        change(&|plan| plan.behavior.chunk = default.behavior.chunk);
        change(&|plan| plan.behavior.cancel = default.behavior.cancel);
        change(&|plan| plan.behavior.duplicate = default.behavior.duplicate);
        change(&|plan| plan.behavior.step_cost = default.behavior.step_cost);
        change(&|plan| plan.behavior.halt_after = default.behavior.halt_after);
        change(&|plan| plan.behavior.wall = default.behavior.wall);
        change(&|plan| plan.limits = plan.limits.with_quantum(default.limits.quantum()));
        change(&|plan| plan.limits = plan.limits.with_backing_bytes(default.limits.backing_bytes()));
        change(&|plan| plan.limits = plan.limits.with_backings(default.limits.backings()));
        change(&|plan| plan.limits = plan.limits.with_objects(default.limits.objects()));
        change(&|plan| plan.limits = plan.limits.with_threads(default.limits.threads()));
        change(&|plan| plan.limits = plan.limits.with_ios(default.limits.ios()));
        plans
    }
}

/// 全ての呼び出しに効く振る舞い。
pub(super) fn behavior(rng: &mut Rng) -> Behavior {
    let mut behavior = Behavior::default();
    if chance(rng, 50) {
        behavior.latency = Duration::from_nanos(scaled(rng, 28));
    }
    if chance(rng, 30) {
        behavior.timing = Timing::Unannounced;
    }
    if chance(rng, 40) {
        behavior.chunk = Some(u32::clamped(scaled(rng, 13)));
    }
    if chance(rng, 30) {
        behavior.cancel = CancelPolicy::Ignore;
    }
    behavior.duplicate = chance(rng, 20);
    if chance(rng, 50) {
        behavior.step_cost = Duration::from_nanos(scaled(rng, 12));
    }
    if chance(rng, 5) {
        behavior.halt_after = Some(scaled(rng, 20));
    }
    if chance(rng, 20) {
        behavior.wall = WallClock { utc: scaled(rng, 60), bias: behavior.wall.bias };
    }
    behavior
}

/// 一回の失敗。早い回ほどよく失敗させる (ゲストが呼ばない回を指しても何も起きない)。
pub(super) fn fault(rng: &mut Rng) -> Fault {
    let call = pick(rng, &Call::ALL).unwrap_or(Call::Transfer);
    let error = pick(rng, &StorageError::ALL).unwrap_or(StorageError::Failed);
    let nth = u32::clamped(scaled(rng, 7).saturating_sub(1));
    Fault { call, nth, error }
}
