//! 声の効果の列 (XAPO) を作り、外す時の、効果を呼ぶ順。
//!
//! [`Change::step`] が次の呼び出し ([`Call`]) を返し、呼ぶ側は呼んだ結果を [`Change::answer`] に渡す。Windows の順は次のとおり
//! (効果の呼び出しを書き出すゲストを Windows で走らせて測った):
//!
//! 1. 列の全ての効果を、順に調べる: IXAPO を問い合わせ、GetRegistrationProperties を呼び、手放す。
//! 2. 効果を順に開く: もう一度調べ、IXAPO と IXAPOParameters を問い合わせて持ち、LockForProcess を呼ぶ。
//! 3. 前の列を、順に外す: UnlockForProcess、IXAPOParameters と IXAPO を手放す。主の声を壊す時は、先に全ての効果の Reset。
//!
//! 効果が無いか IXAPO を持たなければ、そこで XAUDIO2_E_INVALID_CALL で、前の列は残る。LockForProcess が失敗すれば、開いた効果を
//! その効果も含めて逆の順に外し、前の列も外して、その返り値で失敗する (声に効果は残らない)。

use sake_num::{Absent, OrAbsent as _};
use std::collections::VecDeque;
use std::num::NonZeroU32;

use sake_save::Save;

/// XAUDIO2_E_INVALID_CALL。
pub const INVALID_CALL: u32 = 0x8896_0001;

/// ゲストの COM の面の番地 (NULL ではない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Object(pub NonZeroU32);

/// 開いた効果。持っている参照。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Opened {
    /// IXAPO。
    #[save(1)]
    pub xapo: Object,
    /// IXAPOParameters。持たない効果もある。
    #[save(2)]
    pub parameters: Option<Object>,
}

/// 問い合わせる面。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Face {
    /// IXAPO。
    #[save(1)]
    Effect,
    /// IXAPOParameters。
    #[save(2)]
    Parameters,
}

/// 効果の方法の一つの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Call {
    /// QueryInterface。
    #[save(1)]
    Query {
        /// 呼ぶ面。
        #[save(1)]
        on: Object,
        /// 問い合わせる面。
        #[save(2)]
        face: Face,
    },
    /// IXAPO::GetRegistrationProperties。
    #[save(2)]
    Properties {
        /// IXAPO。
        #[save(1)]
        on: Object,
    },
    /// Release。
    #[save(3)]
    Release {
        /// 手放す面。
        #[save(1)]
        on: Object,
    },
    /// IXAPO::LockForProcess。
    #[save(4)]
    Lock {
        /// IXAPO。
        #[save(1)]
        on: Object,
        /// 列の何番目の効果か (形式を決める)。
        #[save(2)]
        at: u32,
    },
    /// IXAPO::UnlockForProcess。
    #[save(5)]
    Unlock {
        /// IXAPO。
        #[save(1)]
        on: Object,
    },
    /// IXAPO::Reset。
    #[save(6)]
    Reset {
        /// IXAPO。
        #[save(1)]
        on: Object,
    },
}

/// 呼び出しの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// QueryInterface が成功して面を返した。
    Found(Object),
    /// QueryInterface が失敗した。
    Missing,
    /// 返り値 (GetRegistrationProperties と LockForProcess の HRESULT、他は使わない)。
    Status(u32),
}

/// Windows で順を測っていないことが起きた。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// GetRegistrationProperties が失敗した。
    Properties,
    /// 調べた時にはあった IXAPO が、開く時に無い。
    Vanished,
    /// 呼び出しに合わない結果。
    Answer,
}

/// 前の列を外すわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Leaving {
    /// 列の入れ替えか、ソース声か混ぜる声を壊す。
    #[save(1)]
    Replaced,
    /// 主の声を壊す: 外す前に、全ての効果の Reset を呼ぶ。
    #[save(2)]
    MasterDestroyed,
}

/// 終わった時の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// 声の列はこの効果になる。
    Built(Vec<Opened>),
    /// 断られた。前の列は残る。
    Refused,
    /// LockForProcess が失敗した。声に効果は残らない。
    Failed(u32),
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 呼んで、結果を [`Change::answer`] に渡す。
    Call(Call),
    /// 終わり。
    Done(Done),
}

/// 効果を調べる段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Look {
    /// IXAPO を問い合わせる。
    #[save(1)]
    Find,
    /// GetRegistrationProperties を呼ぶ。
    #[save(2)]
    Measure(#[save(1)] Object),
    /// 手放す。
    #[save(3)]
    Drop(#[save(1)] Object),
}

/// 効果を開く段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Take {
    /// もう一度調べる。
    #[save(1)]
    Look(#[save(1)] Look),
    /// IXAPO を問い合わせて持つ。
    #[save(2)]
    Effect,
    /// IXAPOParameters を問い合わせて持つ。
    #[save(3)]
    Parameters(#[save(1)] Object),
    /// LockForProcess を呼ぶ。
    #[save(4)]
    Lock(#[save(1)] Opened),
}

/// 進み具合。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 全ての効果を調べている。
    #[save(1)]
    Survey {
        /// 番号。
        #[save(1)]
        at: u32,
        /// 段。
        #[save(2)]
        look: Look,
    },
    /// 効果を開いている。
    #[save(2)]
    Open {
        /// 番号。
        #[save(1)]
        at: u32,
        /// 段。
        #[save(2)]
        take: Take,
    },
    /// 外す呼び出しを順に行っている。
    #[save(3)]
    Retire {
        /// 残りの呼び出し。
        #[save(1)]
        calls: VecDeque<Call>,
        /// LockForProcess の失敗の返り値。成功なら `None`。
        #[save(2)]
        failed: Option<u32>,
    },
    /// 断った。
    #[save(4)]
    Refused,
}

/// 声の効果の列を一度入れ替える (作る、差し替える、外す) 手順。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Change {
    /// 前の列を外すわけ。
    #[save(1)]
    leaving: Leaving,
    /// 新しい列の効果 (NULL は `None`)。
    #[save(2)]
    effects: Vec<Option<Object>>,
    /// 前の列。
    #[save(3)]
    old: Vec<Opened>,
    /// 開いた効果。
    #[save(4)]
    opened: Vec<Opened>,
    /// 進み具合。
    #[save(5)]
    stage: Stage,
}

/// 効果 `list` を順に外す呼び出し。
fn teardown(list: impl Iterator<Item = Opened>, calls: &mut VecDeque<Call>) {
    for Opened { xapo, parameters } in list {
        calls.push_back(Call::Unlock { on: xapo });
        if let Some(on) = parameters {
            calls.push_back(Call::Release { on });
        }
        calls.push_back(Call::Release { on: xapo });
    }
}

impl Change {
    /// 前の列 `old` を、`effects` の列に入れ替える。声を壊す時と列を外す時は `effects` が空。
    #[must_use]
    pub const fn new(leaving: Leaving, effects: Vec<Option<Object>>, old: Vec<Opened>) -> Change {
        Change { leaving, effects, old, opened: Vec::new(), stage: Stage::Survey { at: 0, look: Look::Find } }
    }

    /// エンジンを解放する時の手順: 全ての効果の Reset を呼んでから、順に外す。
    ///
    /// # 契約
    /// - 後: 呼び出しは `resets` の Reset、続いて `unlocks` を順に外すもの @test(dissolving_resets_everything_before_it_unlocks)
    #[must_use]
    pub fn dissolving(resets: &[Opened], unlocks: Vec<Opened>) -> Change {
        let mut calls: VecDeque<Call> = resets.iter().map(|opened| Call::Reset { on: opened.xapo }).collect();
        teardown(unlocks.into_iter(), &mut calls);
        Change { leaving: Leaving::Replaced, effects: Vec::new(), old: Vec::new(), opened: Vec::new(), stage: Stage::Retire { calls, failed: None } }
    }

    /// 列の `at` 番目の欄。
    fn slot(&self, at: u32) -> Option<&Option<Object>> {
        usize::try_from(at).ok().and_then(|at| self.effects.get(at))
    }

    /// 呼び出しの要らない段を進める。
    fn settle(&mut self) {
        loop {
            match &self.stage {
                Stage::Survey { at, look: Look::Find } => match self.slot(*at) {
                    Some(Some(_)) => return,
                    Some(None) => self.stage = Stage::Refused,
                    None => self.stage = Stage::Open { at: 0, take: Take::Look(Look::Find) },
                },
                Stage::Open { at, take: Take::Look(Look::Find) } if self.slot(*at).is_none() => {
                    let mut calls = VecDeque::new();
                    if self.leaving == Leaving::MasterDestroyed {
                        calls.extend(self.old.iter().map(|opened| Call::Reset { on: opened.xapo }));
                    }
                    teardown(std::mem::take(&mut self.old).into_iter(), &mut calls);
                    self.stage = Stage::Retire { calls, failed: None };
                }
                Stage::Survey { .. } | Stage::Open { .. } | Stage::Retire { .. } | Stage::Refused => return,
            }
        }
    }

    /// 次にすること。何度呼んでも、[`Change::answer`] に結果を渡すまで同じ答え。
    pub fn step(&mut self) -> Step {
        self.settle();
        let (at, look) = match &self.stage {
            Stage::Survey { at, look } | Stage::Open { at, take: Take::Look(look) } => (*at, *look),
            Stage::Open { at, take } => {
                let call = match (*take, self.slot(*at).copied().flatten()) {
                    (Take::Effect, Some(on)) => Call::Query { on, face: Face::Effect },
                    (Take::Parameters(on), _) => Call::Query { on, face: Face::Parameters },
                    (Take::Lock(opened), _) => Call::Lock { on: opened.xapo, at: *at },
                    _ => return Step::Done(Done::Refused),
                };
                return Step::Call(call);
            }
            Stage::Retire { calls, failed } => {
                return match (calls.front(), failed) {
                    (Some(call), _) => Step::Call(*call),
                    (None, Some(status)) => Step::Done(Done::Failed(*status)),
                    (None, None) => Step::Done(Done::Built(self.opened.clone())),
                };
            }
            Stage::Refused => return Step::Done(Done::Refused),
        };
        match (look, self.slot(at).copied().flatten()) {
            (Look::Find, Some(on)) => Step::Call(Call::Query { on, face: Face::Effect }),
            (Look::Measure(on), _) => Step::Call(Call::Properties { on }),
            (Look::Drop(on), _) => Step::Call(Call::Release { on }),
            (Look::Find, None) => Step::Done(Done::Refused),
        }
    }

    /// [`Change::step`] の返した呼び出しの結果を受ける。
    ///
    /// # Errors
    /// Windows で順を測っていない結果なら [`Unmeasured`]。その後の手順は続けられない。
    pub fn answer(&mut self, answer: Answer) -> Result<(), Unmeasured> {
        self.settle();
        let stage = std::mem::replace(&mut self.stage, Stage::Refused);
        self.stage = match stage {
            Stage::Survey { at, look } => Change::surveyed(at, look, answer)?,
            Stage::Open { at, take } => self.opening(at, take, answer)?,
            Stage::Retire { mut calls, failed } => match (answer, calls.pop_front()) {
                (Answer::Status(_), Some(_)) => Stage::Retire { calls, failed },
                _ => return Err(Unmeasured::Answer),
            },
            Stage::Refused => return Err(Unmeasured::Answer),
        };
        Ok(())
    }

    /// 調べている効果の呼び出しの結果の次の段。
    fn surveyed(at: u32, look: Look, answer: Answer) -> Result<Stage, Unmeasured> {
        match (look, answer) {
            (Look::Find, Answer::Missing) => Ok(Stage::Refused),
            (look, answer) => Ok(match looked(look, answer)? {
                Some(look) => Stage::Survey { at, look },
                None => Stage::Survey { at: at.saturating_add(1), look: Look::Find },
            }),
        }
    }

    /// 開いている効果の呼び出しの結果の次の段。
    fn opening(&mut self, at: u32, take: Take, answer: Answer) -> Result<Stage, Unmeasured> {
        let take = match (take, answer) {
            (Take::Look(Look::Find) | Take::Effect, Answer::Missing) => return Err(Unmeasured::Vanished),
            (Take::Look(look), answer) => looked(look, answer)?.map(Take::Look).absent(Absent::NotFound, Take::Effect),
            (Take::Effect, Answer::Found(xapo)) => Take::Parameters(xapo),
            (Take::Parameters(xapo), Answer::Found(parameters)) => Take::Lock(Opened { xapo, parameters: Some(parameters) }),
            (Take::Parameters(xapo), Answer::Missing) => Take::Lock(Opened { xapo, parameters: None }),
            (Take::Lock(opened), Answer::Status(status)) => {
                self.opened.push(opened);
                if !succeeded(status) {
                    let mut calls = VecDeque::new();
                    teardown(std::mem::take(&mut self.opened).into_iter().rev(), &mut calls);
                    teardown(std::mem::take(&mut self.old).into_iter(), &mut calls);
                    return Ok(Stage::Retire { calls, failed: Some(status) });
                }
                return Ok(Stage::Open { at: at.saturating_add(1), take: Take::Look(Look::Find) });
            }
            (Take::Effect | Take::Parameters(_) | Take::Lock(_), _) => return Err(Unmeasured::Answer),
        };
        Ok(Stage::Open { at, take })
    }
}

/// 調べる呼び出しの結果の次の段。調べ終わりなら `None`。`Look::Find` の失敗は呼ぶ側が先に扱う。
const fn looked(look: Look, answer: Answer) -> Result<Option<Look>, Unmeasured> {
    match (look, answer) {
        (Look::Find, Answer::Found(xapo)) => Ok(Some(Look::Measure(xapo))),
        (Look::Measure(xapo), Answer::Status(status)) if succeeded(status) => Ok(Some(Look::Drop(xapo))),
        (Look::Measure(_), Answer::Status(_)) => Err(Unmeasured::Properties),
        (Look::Drop(_), Answer::Status(_)) => Ok(None),
        (Look::Find, Answer::Missing | Answer::Status(_)) | (Look::Measure(_) | Look::Drop(_), Answer::Found(_) | Answer::Missing) => Err(Unmeasured::Answer),
    }
}

/// HRESULT が成功か。
const fn succeeded(status: u32) -> bool {
    status & 0x8000_0000 == 0
}

#[cfg(test)]
mod tests;
