//! スレッドの seccomp の縛り。重ねた濾過は古い順に持ち、子は同じ濾過を分け合う。

use std::rc::Rc;

use super::data::Data;
use super::program::Program;
use super::verdict::Verdict;

/// 一つの道に重ねた命令の数の上限 (MAX_INSNS_PER_PATH)。
const MOST_PER_PATH: usize = 32768;
/// 濾過一つごとに足して数える数。
const PENALTY: usize = 4;

/// 重ねた濾過一つ。
#[derive(Debug, PartialEq, Eq)]
struct Layer {
    program: Program,
    /// この濾過と一緒に作った通知の記述子の番号 (`SECCOMP_FILTER_FLAG_NEW_LISTENER`)。
    listener: Option<u64>,
}

/// 重ねた濾過。空にならない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filters {
    first: Rc<Layer>,
    /// 後から重ねた順。
    later: Vec<Rc<Layer>>,
}

/// 縛りを替えられない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 他の形で縛っている (EINVAL)。
    Mode,
    /// 濾過の命令が多すぎる (ENOMEM)。
    TooLong,
}

/// スレッドの縛り。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Confinement {
    /// 縛っていない。
    #[default]
    Open,
    /// read・write・exit・sigreturn だけ (SECCOMP_MODE_STRICT)。
    Strict,
    /// 濾過で決める (SECCOMP_MODE_FILTER)。
    Filtered(Filters),
}

impl Filters {
    /// 新しい順の濾過。
    fn newest_first(&self) -> impl Iterator<Item = &Rc<Layer>> {
        self.later.iter().rev().chain(std::iter::once(&self.first))
    }

    /// 濾過の数。
    #[must_use]
    pub const fn count(&self) -> usize {
        self.later.len().saturating_add(1)
    }

    /// `data` のシステムコールへの、重ねた全ての濾過の答えと、その答えを返した濾過の通知の記述子の番号。
    ///
    /// # 契約
    /// - 後: [`Verdict::strictest`]。番号は、その答えを返した一番新しい濾過のもの @test(sake-linux-core seccomp::tests::the_strictest_answer_wins) @test(seccomp_behaves_like_linux)
    #[must_use]
    pub fn answer(&self, data: &Data) -> (Verdict, Option<u64>) {
        let verdict = Verdict::strictest(self.newest_first().map(|layer| layer.program.answer(data)));
        let listener = self.newest_first().find(|layer| layer.program.answer(data) == verdict).and_then(|layer| layer.listener);
        (verdict, listener)
    }

    /// 通知の記述子を持つ濾過があるか (重ねて持つと EBUSY)。
    ///
    /// # 契約
    /// - 後: 一つでもあれば真 @test(sake-linux-core seccomp::tests::listeners_are_found_in_the_layers)
    #[must_use]
    pub fn listens(&self) -> bool {
        self.newest_first().any(|layer| layer.listener.is_some())
    }

    /// 番号 `listener` の通知の記述子の濾過を持つか。
    ///
    /// # 契約
    /// - 後: その番号の濾過があれば真 @test(sake-linux-core seccomp::tests::listeners_are_found_in_the_layers)
    #[must_use]
    pub fn holds(&self, listener: u64) -> bool {
        self.newest_first().any(|layer| layer.listener == Some(listener))
    }

    /// `other` の濾過が、この濾過の下の段 (同じか祖先) か。
    fn extends(&self, other: &Filters) -> bool {
        Rc::ptr_eq(&self.first, &other.first) && other.later.len() <= self.later.len() && other.later.iter().zip(&self.later).all(|(a, b)| Rc::ptr_eq(a, b))
    }
}

impl Confinement {
    /// `prctl` と /proc の番号 (0・1・2)。
    #[must_use]
    pub const fn mode(&self) -> u32 {
        match self {
            Confinement::Open => 0,
            Confinement::Strict => 1,
            Confinement::Filtered(_) => 2,
        }
    }

    /// 重ねた濾過の数。
    #[must_use]
    pub const fn filters(&self) -> usize {
        match self {
            Confinement::Open | Confinement::Strict => 0,
            Confinement::Filtered(filters) => filters.count(),
        }
    }

    /// SECCOMP_SET_MODE_STRICT。
    ///
    /// # 契約
    /// - 拒む: 濾過で縛っていれば [`Refused::Mode`]
    /// - 後: 厳しい縛り @test(sake-linux-core seccomp::tests::modes_do_not_change_once_set)
    pub fn restrict(&mut self) -> Result<(), Refused> {
        match self {
            Confinement::Filtered(_) => Err(Refused::Mode),
            Confinement::Open | Confinement::Strict => {
                *self = Confinement::Strict;
                Ok(())
            }
        }
    }

    /// `program` を重ねる。
    ///
    /// # 契約
    /// - 拒む: 厳しい縛りなら [`Refused::Mode`]、重ねた命令と段ごとの 4 の和が上限を超えれば [`Refused::TooLong`]
    /// - 後: 今の濾過の上に `program` を重ねた縛り @test(sake-linux-core seccomp::tests::modes_do_not_change_once_set) @test(sake-linux-core seccomp::tests::stacked_programs_are_bounded)
    pub fn attach(&mut self, program: Program, listener: Option<u64>) -> Result<(), Refused> {
        let held = match self {
            Confinement::Open => 0,
            Confinement::Strict => return Err(Refused::Mode),
            Confinement::Filtered(filters) => filters.newest_first().fold(0usize, |sum, held| sum.saturating_add(held.program.length()).saturating_add(PENALTY)),
        };
        if held.saturating_add(program.length()) > MOST_PER_PATH {
            return Err(Refused::TooLong);
        }
        let layer = Rc::new(Layer { program, listener });
        match self {
            Confinement::Filtered(filters) => filters.later.push(layer),
            Confinement::Open | Confinement::Strict => *self = Confinement::Filtered(Filters { first: layer, later: Vec::new() }),
        }
        Ok(())
    }

    /// 同じプロセスの `other` のスレッドを、この縛りにそろえられるか (TSYNC)。`self` は呼ぶスレッドの、重ねる前の縛り。
    ///
    /// # 契約
    /// - 後: 縛っていないか、呼ぶスレッドの濾過の下の段だけで縛っていれば真 @test(sake-linux-core seccomp::tests::only_ancestors_synchronize)
    #[must_use]
    pub fn covers(&self, other: &Confinement) -> bool {
        match (self, other) {
            (_, Confinement::Open) => true,
            (Confinement::Filtered(own), Confinement::Filtered(their)) => own.extends(their),
            (Confinement::Open | Confinement::Strict, Confinement::Strict | Confinement::Filtered(_)) | (Confinement::Filtered(_), Confinement::Strict) => false,
        }
    }
}
