//! 純粋な crate に書いた処理の関数 ([`sake_winapi::step`]) を動かす、ただ一つの殻。
//!
//! 表の行は二つの形で書く。`ビュー` は、文脈 ([`Ctx`]) から関数の要る状態だけを借りる関数。
//!
//! - `api!(Dll, "名前", pure(ビュー) 関数)`: 一度で済む `fn(状態, 引数) -> Result<Answer, Halt>`。
//! - `api!(Dll, "名前", step(ビュー) 型)`: 途中で止まる [`Operation`]。
//!
//! 頼み ([`Ask`]) の運び方は [`Carry`] に一度だけ書く。止まった関数の続きは、表の行と一緒に [`Then::Step`] に積む。

pub use sake_kept::Kept;
use sake_save::{Input, LoadError, Save, Writer};
pub use sake_winapi::guest::Guest;
use sake_winapi::guest::Memory;
pub use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::api::{Api, At, Call};
use super::callback::Then;
use super::ctx::{Ctx, DllState, SetsLastError, alone};
use super::env::abi::{self, GuestError};
use super::leaf::Loans;
use super::portable::{Class, PortableArgs, read};
use super::{Env, Reply, Windows, access_violation, state};
use crate::end::{Broken, End, Unsupported};
use crate::guest::Va;

impl Memory for Env<'_> {
    fn load(&mut self, process: kome::ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        abi::read_into(process, self, at, into).map_err(touched)
    }

    fn store(&mut self, process: kome::ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        abi::write_bytes(process, self, at, bytes).map_err(touched)
    }

    fn writable(&mut self, process: kome::ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        abi::probe(process, self, at, len, sake_cpu::exec::Access::Write).map_err(touched)
    }
}

/// メモリに触れて起きた失敗の止まり方。
fn touched(error: GuestError) -> Halt {
    match error {
        GuestError::Fault(fault) => Halt::Fault(fault),
        GuestError::End(End::Limit(resource)) => Halt::Exhausted(resource),
        GuestError::End(End::Broken(broken)) => Halt::Broken(broken),
        GuestError::End(End::Exited { .. } | End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Host(_)) => {
            Halt::Broken(Broken::State("メモリの読み書きが、障害でも上限でもない訳で終わった"))
        }
    }
}

/// 止まった関数 `api` の結果。
const fn halted(api: &'static str, at: At, halt: Halt) -> Result<Reply, End> {
    match halt {
        Halt::Fault(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
        Halt::Refused(case) => Err(End::Unsupported(Unsupported::Api { api, case })),
        Halt::Exhausted(resource) => Err(End::Limit(resource)),
        Halt::Broken(broken) => Err(End::Broken(broken)),
    }
}

/// 最後のエラーを書いて答える。
fn answered<D: SetsLastError>(ctx: &mut Ctx<'_, '_, D>, Answer { value, error }: Answer) -> Result<Reply, End> {
    if let Some(error) = error {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(value))
}

/// 手続きの戻り: 結果と、渡した中身を読み戻したもの。
pub type Returned<'a> = (u32, &'a [Vec<u8>]);

/// DLL `D` の関数の頼みの運び方。
pub trait Carry<D: DllState>: Ask + Sized {
    /// 頼みを始める。手続きの呼び出しなら、戻ったときの続きは `then`。
    ///
    /// # Errors
    ///
    /// 頼みを始められない。
    fn carry(self, ctx: &mut Ctx<'_, '_, D>, then: Then) -> Result<Reply, End>;

    /// 手続きの戻りを、頼みの答えにする。
    ///
    /// # Errors
    ///
    /// 戻りの形が頼みと違う。
    fn received(returned: Returned<'_>) -> Result<Self::Reply, End>;
}

/// 表の行の続きの進め方。
type Resuming = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, Resume, Returned<'_>) -> Result<Reply, End>;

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
    /// 頼みが `returned` で済んだ後へ進む。
    pub(in crate::win) fn run(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, returned: Returned<'_>) -> Result<Reply, End> {
        let (resuming, _) = self.api.resume.0.ok_or(state("続きを持たない関数"))?;
        resuming(loans, process, at, self, returned)
    }
}

/// 一手を運ぶ。
fn carried<D: SetsLastError, O: Operation<Ask: Carry<D>>>(ctx: &mut Ctx<'_, '_, D>, api: &'static Api, step: Result<Step<O::Ask, O::Next>, Halt>) -> Result<Reply, End> {
    match step {
        Ok(Step::Done(answer)) => answered(ctx, answer),
        Ok(Step::Ask(ask, next)) => ask.carry(ctx, Then::Step(Resume { api, next: Kept::new(next) })),
        Err(halt) => halted(api.name, ctx.at(), halt),
    }
}

/// 切り出した crate の処理の関数の結果 `outcome` を、関数 `api` の答えにする。
///
/// # Errors
///
/// 関数が答えずに止まったか、最後のエラーを書けない。
pub fn concluded<D: SetsLastError>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, outcome: Result<Answer, Halt>) -> Result<Reply, End> {
    match outcome {
        Ok(answer) => answered(ctx, answer),
        Err(halt) => halted(api, ctx.at(), halt),
    }
}

/// 一度で済む関数 `handler` を、ビュー `view` の状態で呼ぶ。
///
/// # Errors
///
/// 引数の数が表と違うか、DLL の状態を借りられないか、関数が答えずに止まった。
pub fn plain<D: SetsLastError, A: PortableArgs>(
    handler: impl FnOnce(&mut Ctx<'_, '_, D>, A) -> Result<Answer, Halt>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    call: &Call<'_>,
) -> Result<Reply, End> {
    alone(
        |ctx: &mut Ctx<'_, '_, D>, args| {
            let outcome = handler(ctx, args);
            concluded(ctx, call.api.name, outcome)
        },
        (loans, process),
        call,
        read::<A>(call),
        A::any_drawing_dc,
    )
}

/// 途中で止まる関数 `O` を始める。
///
/// # Errors
///
/// [`plain`] のものと、頼みを始められない。
pub fn begin<D: SetsLastError, O: Operation<Ask: Carry<D>>>(
    view: impl for<'a> FnOnce(&'a mut Ctx<'_, '_, D>) -> O::State<'a>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    call: &Call<'_>,
) -> Result<Reply, End> {
    alone(
        |ctx: &mut Ctx<'_, '_, D>, args| {
            let step = O::start(view(ctx), args);
            carried::<D, O>(ctx, call.api, step)
        },
        (loans, process),
        call,
        read::<O::Args>(call),
        O::Args::any_drawing_dc,
    )
}

/// 途中で止まる関数 `O` を、済んだ頼みの答えで続ける。
///
/// # Errors
///
/// 別の関数の続きか、DLL の状態を借りられないか、関数が答えずに止まった。
pub fn proceed<D: SetsLastError, O: Operation<Ask: Carry<D>>>(
    view: impl for<'a> FnOnce(&'a mut Ctx<'_, '_, D>) -> O::State<'a>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    at: At,
    Resume { api, next }: Resume,
    returned: Returned<'_>,
) -> Result<Reply, End> {
    let next = next.take::<O::Next>().ok_or(state("別の関数の続き"))?;
    let reply = <O::Ask as Carry<D>>::received(returned)?;
    let mut ctx = super::leaf::enter::<D>(loans, process, at)?;
    let step = O::resume(view(&mut ctx), next, reply);
    carried::<D, O>(&mut ctx, api, step)
}

/// 一度で済む関数の引数の数。
#[must_use]
pub const fn args_of<V, A: PortableArgs>(_: fn(V, A) -> Result<Answer, Halt>) -> u8 {
    A::ARGS
}

/// 一度で済む関数の、引数の読み方。
#[must_use]
pub const fn classes_of<V, A: PortableArgs>(_: fn(V, A) -> Result<Answer, Halt>) -> fn() -> Vec<Class> {
    A::classes
}
