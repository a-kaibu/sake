//! どの値の成分が、いつまで要るか。

use std::collections::{BTreeMap, BTreeSet};

use crate::lower::clean::{needs, reads, tested};
use crate::lower::code::{Inst, Step, Target};

/// 値の成分。
pub(super) type Lane = (usize, u8);

/// 同時に要る成分どうしの組。
#[derive(Debug, Default)]
pub(super) struct Clashes(BTreeMap<Lane, BTreeSet<Lane>>);

/// 抜け出す先で要る成分。
#[derive(Clone, Debug, Default)]
struct Ahead {
    /// `break` の先。
    out: BTreeSet<Lane>,
    /// `continue` の先。
    again: BTreeSet<Lane>,
}

impl Clashes {
    /// 成分 `lane` と同時に要る成分。
    ///
    /// # 契約
    /// - 拒む: 同時に要る成分が無ければ `None`
    /// - 後: 成分 `lane` と同時に要る成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Lane) -> Option<&BTreeSet<Lane>>)]
    pub(super) fn of(&self, lane: Lane) -> Option<&BTreeSet<Lane>> {
        self.0.get(&lane)
    }

    /// `lane` と `other` は同時に要る。
    ///
    /// # 契約
    /// - 後: `lane` と `other` は同時に要る @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Lane, Lane) -> ())]
    fn put(&mut self, lane: Lane, other: Lane) {
        if lane != other {
            self.0.entry(lane).or_default().insert(other);
            self.0.entry(other).or_default().insert(lane);
        }
    }

    /// 並び `steps` の後ろで `live` が要る時に、前で要る成分。
    ///
    /// # 契約
    /// - 後: 並び `steps` の後ろで `live` が要る時に、前で要る成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Step], BTreeSet<Lane>, &Ahead) -> BTreeSet<Lane>)]
    fn back(&mut self, steps: &[Step], mut live: BTreeSet<Lane>, ahead: &Ahead) -> BTreeSet<Lane> {
        for step in steps.iter().rev() {
            match step {
                Step::Do(own) => self.crossed(own, &mut live),
                Step::Copy(copies) => {
                    for &(to, from) in copies {
                        for &other in &live {
                            if from.lane() != Some(other) {
                                self.put(to, other);
                            }
                        }
                        for &(other, _) in copies {
                            self.put(to, other);
                        }
                    }
                    for (to, _) in copies {
                        live.remove(to);
                    }
                    live.extend(copies.iter().flat_map(|&(_, cell)| reads(cell)));
                }
                Step::If { then, other, .. } => {
                    let taken = self.back(then, live.clone(), ahead);
                    live = self.back(other, live, ahead);
                    live.extend(taken);
                }
                Step::Loop(own) => {
                    let mut inner = Ahead { out: live.clone(), again: BTreeSet::new() };
                    loop {
                        let start = self.back(own, inner.again.clone(), &inner);
                        if start.is_subset(&inner.again) {
                            live = start;
                            break;
                        }
                        inner.again.extend(start);
                    }
                }
                Step::Switch(_, cases) => {
                    let inner = Ahead { out: live.clone(), again: ahead.again.clone() };
                    let mut all = BTreeSet::new();
                    for (_, own) in cases {
                        all.extend(self.back(own, live.clone(), &inner));
                    }
                    live = all;
                }
                Step::Break => live.clone_from(&ahead.out),
                Step::BreakIf(..) => live.extend(&ahead.out),
                Step::Continue => live.clone_from(&ahead.again),
                Step::Return => live.clear(),
                Step::Discard(..) | Step::Hole(_) => {}
            }
            live.extend(tested(step).into_iter().flat_map(reads));
        }
        live
    }

    /// 命令1つ。
    ///
    /// # 契約
    /// - 後: 命令1つ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self, live
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Inst, &mut BTreeSet<Lane>) -> ())]
    fn crossed(&mut self, own: &Inst, live: &mut BTreeSet<Lane>) {
        let made: Vec<Lane> = own
            .outs
            .iter()
            .flatten()
            .filter_map(|out| if let Target::Value(value) = out.target { Some((value, out)) } else { None })
            .flat_map(|(value, out)| out.lanes.iter().map(move |&(lane, _)| (value, lane)))
            .collect();
        for &lane in &made {
            for &other in live.iter().chain(&made) {
                self.put(lane, other);
            }
        }
        for lane in &made {
            live.remove(lane);
        }
        live.extend(needs(own));
    }
}

/// 命令 `steps` の、同時に要る成分の組。
///
/// # 契約
/// - 後: 命令 `steps` の、同時に要る成分の組 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> Clashes)]
pub(super) fn clashes(steps: &[Step]) -> Clashes {
    let mut made = Clashes::default();
    made.back(steps, BTreeSet::new(), &Ahead::default());
    made
}
