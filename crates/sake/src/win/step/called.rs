//! 関数の途中で呼んだ手続きの戻り。

use sake_save::Save;

use super::wait::alerted;
use super::{Arrived, At, Env, Loans, Reply, Resume, Windows};
use crate::end::End;

/// 関数の途中で呼んだ、ゲストの手続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Called {
    /// 関数の頼んだ手続き。戻りが頼みの答えになる。
    Asked(Resume),
    /// 警告可能な待ちに積まれた手続き。全て呼ぶと待ちが解ける。
    Alerts(Resume),
}

impl Called {
    /// 手続きが戻った後へ進む。
    pub(in crate::win) fn returned(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, (result, contents): (u32, &[Vec<u8>])) -> Result<Reply, End> {
        match self {
            Self::Asked(resume) => resume.run(loans, process, at, Arrived::Returned(result, contents)),
            Self::Alerts(resume) => alerted(loans, process, at, resume),
        }
    }
}

/// 葉の DLL が待っていた読み込みの続きを、値 0 と中身 `blocks` で進める。
///
/// # Errors
///
/// 続きを持たない関数か、続きの処理が止まる。
pub fn arrived(resume: Resume, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, blocks: &[Vec<u8>]) -> Result<Reply, End> {
    resume.run(loans, process, at, Arrived::Returned(0, blocks))
}

impl Resume {
    /// この続きの関数の名前。扱わない場合の知らせに使う。
    #[must_use]
    pub const fn api(&self) -> &'static str {
        self.api.name
    }
}

impl<N: Save + Clone + Debug + 'static> Keep<N> {
    /// 積む形にする。
    #[must_use]
    pub fn resume(self) -> Resume {
        Resume { api: self.api, next: Kept::new(self.next) }
    }

    /// 手続きが戻った後の続きにする。
    #[must_use]
    pub fn then(self) -> Then {
        Then::Step(Called::Asked(self.resume()))
    }
}

/// DLL `D` の関数の頼みの運び方。
pub trait Carry<D: DllState>: Ask + Sized {
    /// 頼みを始める。
    ///
    /// # Errors
    ///
    /// 頼みを始められない。
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Self::Reply, N>, End>;

    /// 届いたものを、頼みの答えにする。
    ///
    /// # Errors
    ///
    /// 届いたものが頼みと違う。
    fn received(arrived: Arrived<'_>) -> Result<Self::Reply, End>;
}

/// 表の行の続きの進め方。
type Resuming = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, Resume, Arrived<'_>) -> Result<Reply, End>;

/// 書いた続きの読み方。
type Reading = fn(&[u8]) -> Result<Kept, LoadError>;

/// 途中で止まる関数の続きの、進め方と読み方。一度で済む関数の行は [`Resumer::NONE`]。
#[derive(Clone, Copy, Debug)]
pub struct Resumer(Option<(Resuming, Reading)>);

impl Resumer {
    /// 一度で済む関数。
    pub const NONE: Resumer = Resumer(None);

    /// 続きを `reading` で読み、`resuming` で進める。
    #[must_use]
    pub const fn new(resuming: Resuming, reading: Reading) -> Self {
        Self(Some((resuming, reading)))
    }
}

/// 止まった関数の行と、続き。
#[derive(Clone, Debug)]
pub struct Resume {
    api: &'static Api,
    next: Kept,
}

impl PartialEq for Resume {
    fn eq(&self, other: &Self) -> bool {
        self.api == other.api && self.next == other.next
    }
}

impl Eq for Resume {}

/// 関数の行と、その関数の続きの型で書く。
impl Save for Resume {
    fn save(&self, out: &mut Writer) {
        (self.api, self.next.written()).save(out);
    }

    fn load(input: Input<'_>) -> Result<Self, LoadError> {
        let (api, bytes) = <(&'static Api, Vec<u8>)>::load(input)?;
        let (_, reading) = api.resume.0.ok_or(LoadError::Malformed)?;
        Ok(Self { api, next: reading(&bytes)? })
    }
}

impl Resume {
    /// この続きの関数の名前。扱わない場合の知らせに使う。
    #[must_use]
    pub const fn api(&self) -> &'static str {
        self.api.name
    }
}
