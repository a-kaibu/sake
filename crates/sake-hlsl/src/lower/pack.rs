//! 同じ計算をする別々の命令を、1つの命令の成分にまとめる。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::lower::clean::needs;
use crate::lower::code::{Inst, Op, Step, Target};
use crate::lower::join::{Lane, Made, makers, rename, renamed_in};

/// 1つの命令の成分の数の上限。
const WIDTH: usize = 4;

/// まとめている途中の様子。
struct Packer {
    /// ずらす量を成分ごとに変えられるか。
    modern: bool,
    /// 値ごとの作り方。
    makers: BTreeMap<usize, Made>,
    /// 成分の新しい名前。
    names: BTreeMap<Lane, Lane>,
}

/// 命令の書く成分。
///
/// # 契約
/// - 後: 命令の書く成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Inst) -> Vec<Lane>)]
fn written(own: &Inst) -> Vec<Lane> {
    let mut all = Vec::new();
    for out in own.outs.iter().flatten() {
        if let Target::Value(value) = out.target {
            all.extend(out.lanes.iter().map(|own| (value, own.0)));
        }
    }
    all
}

/// 命令 `own` は、別の命令とまとめられる種類か。
///
/// # 契約
/// - 後: 命令 `own` は、別の命令とまとめられる種類なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Inst) -> bool)]
fn free(own: &Inst) -> bool {
    let plain = own.only().is_some() && own.fetch.is_none() && own.array.is_none();
    plain && own.op.lanewise() && !own.outs.iter().flatten().any(|out| matches!(out.target, Target::Array(..) | Target::Special(_)))
}

/// 2つの命令の読む所が、成分だけ違うか。
///
/// # 契約
/// - 後: 2つの命令の読む所が、成分だけ違うなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Inst, &Inst) -> bool)]
fn alike(own: &Inst, other: &Inst) -> bool {
    let mates = |(left, right): (&Vec<_>, &Vec<crate::lower::code::Cell>)| {
        left.first().zip(right.first()).is_some_and(|(left, right): (&crate::lower::code::Cell, _)| left.mates(*right))
    };
    own.op == other.op && own.precise == other.precise && own.saturate == other.saturate && own.sources.len() == other.sources.len() && own.sources.iter().zip(&other.sources).all(mates)
}

impl Packer {
    /// 命令 `later` の書き先を、命令 `first` の書き先と同じ値にする。できなければ偽。
    ///
    /// # 契約
    /// - 後: 命令 `later` の書き先を、命令 `first` の書き先と同じ値にする。できなければ偽 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self, later
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Inst, &mut Inst) -> bool)]
    fn joined(&mut self, first: &Inst, later: &mut Inst) -> bool {
        let (Some(own), Some(other)) = (first.only(), later.only()) else { return false };
        if own.lanes.len().saturating_add(other.lanes.len()) > WIDTH {
            return false;
        }
        let (Target::Value(value), Target::Value(moved)) = (&own.target, &other.target) else { return own.target == other.target };
        let (value, moved) = (*value, *moved);
        if value == moved {
            return true;
        }
        let (Some(left), Some(right)) = (self.makers.get(&value), self.makers.get(&moved)) else { return false };
        if left.alone || left.fixed || right.alone || right.fixed || left.lanes.len().saturating_add(right.lanes.len()) > WIDTH {
            return false;
        }
        let spare: Vec<u8> = (0..4).filter(|lane| !left.lanes.contains(lane)).collect();
        let pairs: Vec<(u8, u8)> = right.lanes.iter().copied().zip(spare).collect();
        for &(from, to) in &pairs {
            self.names.insert((moved, from), (value, to));
        }
        self.makers.remove(&moved);
        if let Some(own) = self.makers.get_mut(&value) {
            own.lanes.extend(pairs.iter().map(|own| own.1));
        }
        renamed_in(&self.names, later);
        true
    }

    /// 命令 `own` が命令 `first` と同じ計算なら、答えを `first` の答えと同じ名前にする。
    ///
    /// # 契約
    /// - 後: 命令 `own` が命令 `first` と同じ計算なら、答えを `first` の答えと同じ名前にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Inst, &Inst) -> bool)]
    fn again(&mut self, first: &Inst, own: &Inst) -> bool {
        let (Some(made), Some(out)) = (first.only(), own.only()) else { return false };
        let (Target::Value(value), Target::Value(gone)) = (&made.target, &out.target) else { return false };
        let same = first.op == own.op && first.precise == own.precise && first.saturate == own.saturate && first.sources == own.sources && first.lanes_from() == own.lanes_from();
        if !same || !free(own) || value == gone || self.makers.get(gone).is_none_or(|own| own.alone || own.lanes.len() != out.lanes.len()) {
            return false;
        }
        for (&(to, _), &(from, _)) in made.lanes.iter().zip(&out.lanes) {
            self.names.insert((*gone, from), (*value, to));
        }
        true
    }

    /// 分かれ道の無い並びをまとめる。
    ///
    /// # 契約
    /// - 後: 分かれ道の無い並びをまとめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Vec<Inst>) -> Vec<Inst>)]
    fn straight(&mut self, all: Vec<Inst>) -> Vec<Inst> {
        let mut slots: Vec<Option<Inst>> = Vec::new();
        let mut seen: BTreeMap<(Op, bool, bool), Vec<usize>> = BTreeMap::new();
        let mut made: BTreeMap<Lane, usize> = BTreeMap::new();
        for mut own in all {
            renamed_in(&self.names, &mut own);
            if slots.iter().flatten().any(|first| self.again(first, &own)) {
                continue;
            }
            let last = slots.len();
            let ready = needs(&own).iter().filter_map(|lane| made.get(lane)).map(|at| at.saturating_add(1)).max().absent(Absent::Empty, 0);
            let key = (own.op, own.saturate, own.precise);
            let mut place = last;
            let open = free(&own);
            for &at in seen.get(&key).into_iter().flatten().filter(|_| open) {
                let Some(Some(first)) = slots.get(at) else { continue };
                let mine = written(first);
                let between = slots.iter().skip(at.saturating_add(1)).flatten();
                let sinks = || !needs(&own).into_iter().chain(between.flat_map(needs)).any(|lane| mine.contains(&lane));
                let uneven = !self.modern && own.op.shifts() && first.sources.get(1).and_then(|all| all.first()) != own.sources.get(1).and_then(|all| all.first());
                if !alike(first, &own) || uneven || !(ready <= at || sinks()) {
                    continue;
                }
                let first = first.clone();
                if !self.joined(&first, &mut own) {
                    continue;
                }
                place = if ready <= at { at } else { last };
                own = merged(first, own);
                if place == last && let Some(slot) = slots.get_mut(at) {
                    *slot = None;
                }
                break;
            }
            for lane in written(&own) {
                made.insert(lane, place);
            }
            if place < last {
                if let Some(slot) = slots.get_mut(place) {
                    *slot = Some(own);
                }
            } else {
                if free(&own) {
                    seen.entry(key).or_default().push(last);
                }
                slots.push(Some(own));
            }
        }
        slots.into_iter().flatten().collect()
    }

    /// 入れ子の並びをまとめる。
    ///
    /// # 契約
    /// - 後: 入れ子の並びをまとめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self, steps
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &mut Vec<Step>) -> ())]
    fn list(&mut self, steps: &mut Vec<Step>) {
        let mut made = Vec::new();
        let mut waiting: Vec<Inst> = Vec::new();
        for step in steps.drain(..) {
            let mut step = match step {
                Step::Do(own) => {
                    waiting.push(own);
                    continue;
                }
                step @ (Step::Copy(_) | Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return) => step,
            };
            made.extend(self.straight(core::mem::take(&mut waiting)).into_iter().map(Step::Do));
            match &mut step {
                Step::If { then, other, .. } => {
                    self.list(then);
                    self.list(other);
                }
                Step::Loop(own) => self.list(own),
                Step::Switch(_, cases) => cases.iter_mut().for_each(|own| self.list(&mut own.1)),
                Step::Do(_) | Step::Copy(_) | Step::Hole(_) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
            }
            made.push(step);
        }
        made.extend(self.straight(waiting).into_iter().map(Step::Do));
        *steps = made;
    }
}

/// 命令 `first` の成分の後ろに、命令 `later` の成分を足す。
///
/// # 契約
/// - 後: 命令 `first` の成分の後ろに、命令 `later` の成分を足す @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Inst, Inst) -> Inst)]
fn merged(mut first: Inst, later: Inst) -> Inst {
    let other = later.only().cloned();
    let shift = first.sources.first().map(Vec::len).absent(Absent::Empty, 0);
    for (own, other) in first.sources.iter_mut().zip(later.sources) {
        own.extend(other);
    }
    if let (Some(own), Some(other)) = (first.only_mut(), other) {
        own.lanes.extend(other.lanes.into_iter().filter_map(|(to, from)| Some((to, u8::try_from(usize::from(from).checked_add(shift)?).ok()?))));
        own.lanes.sort_unstable();
    }
    first
}

/// 命令 `steps` をまとめる。`modern` は 5 以上の対象。
///
/// # 契約
/// - 後: 命令 `steps` をまとめる。`modern` は 5 以上の対象 @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>, bool) -> ())]
pub(super) fn pack(steps: &mut Vec<Step>, modern: bool) {
    let mut own = Packer { modern, makers: makers(steps), names: BTreeMap::new() };
    own.list(steps);
    rename(steps, &own.names);
}
