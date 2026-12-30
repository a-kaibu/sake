//! 純粋な crate に書いた処理の関数 ([`sake_winapi::step`]) を動かす、ただ一つの殻。
//!
//! 表の行は二つの形で書く。`ビュー` は、文脈 ([`Ctx`]) から関数の要る状態だけを借りる関数。
//!
//! - `api!(Dll, "名前", pure(ビュー) 関数)`: 一度で済む `fn(状態, 引数) -> Result<Answer, Halt>`。
//! - `api!(Dll, "名前", step(ビュー) 型)`: 途中で止まる [`Operation`]。
//!
//! 頼み ([`Ask`]) の運び方は [`Carry`] に一度だけ書く。止まった関数の続きは、表の行と一緒に [`Resume`] にして、手続きの戻り ([`Then::Step`]) か
//! スレッドの待ち ([`wait`]) に積む。その場で済んだ頼みは、続きを積まずに次の一手へ進む。

mod never;
mod alloc;
mod called;
mod columns;
mod invoke;
mod deed;
pub use self::invoke::told;
mod keep;
mod memory;
mod ported;
mod stacked;
mod wait;

use core::fmt::Debug;

pub use sake_kept::Kept;
use sake_save::{Input, LoadError, Save, Writer};
pub use sake_winapi::{alloc::{Blocks, Dated}, guest::{Guest, Memory}};
pub use self::columns::{args_of, classes_of, wide_args_of};
pub use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::wait::Woken;

use super::api::{Api, At, Call};
use super::callback::Then;
use super::ctx::{Ctx, DllState, SetsLastError, alone};
use super::leaf::Loans;
use super::portable::{PortableArgs, read};
use super::{Env, Reply, Windows, access_violation, state};
pub use called::{Called, arrived};
pub use stacked::begin_stacked;
pub use memory::unfaulted;
pub use ported::{Port, begin_ported, proceed_ported};
pub(in crate::win) use memory::{stopped, touched};
pub(in crate::win) use wait::{Parked, woken};
use crate::end::{Broken, End};

/// 止まった関数 `api` の結果。
pub fn halted(api: &'static str, at: At, halt: Halt) -> Result<Reply, End> {
    Ok(Reply::Raise(access_violation(at.eip, unfaulted(api, halt)?)))
}

/// ゲストのメモリに触れない処理の失敗を、`api` の実行の終わりにする。返事を作らない所で core の関数を呼ぶときに使う。
#[must_use]
pub fn ended(api: &'static str, halt: Halt) -> End {
    match unfaulted(api, halt) {
        Ok(_) => End::Broken(Broken::State("ゲストのメモリに触れない処理がメモリの障害を返した")),
        Err(end) => end,
    }
}

/// 最後のエラーを書いて答える。
fn answered<D: SetsLastError>(ctx: &mut Ctx<'_, '_, D>, answer: Answer) -> Result<Reply, End> {
    if let Some(error) = answer.error {
        ctx.set_last_error(error)?;
    }
    let short = if answer.single { Reply::ReturnSingle } else { Reply::Return };
    Ok(if let Some(long) = answer.long() { Reply::Return64(long) } else { short(answer.value) })
}

/// 済んだ頼みから届いたもの。
#[derive(Clone, Copy, Debug)]
pub enum Arrived<'a> {
    /// 手続きの戻り: 結果と、渡した中身を読み戻したもの。
    Returned(u32, &'a [Vec<u8>]),
    /// 待ちの解け方。
    Woken(Woken),
}

impl Arrived<'_> {
    /// 手続きの結果。
    ///
    /// # Errors
    ///
    /// 手続きの戻りでない。
    pub const fn result(self) -> Result<u32, End> {
        match self {
            Self::Returned(result, _) => Ok(result),
            Self::Woken(_) => Err(state("手続きの戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}

/// 頼みを始めた結果。
pub enum Carried<R, N> {
    /// その場で済んだ。続きはまだ積んでいない。
    Now(R, Keep<N>),
    /// スレッドは呼んだ関数へ戻らずに、答えの通りに進む。続きは積んだ。
    Later(Reply),
}

/// まだ積んでいない、関数 `api` の続き。積むか、[`Carried::Now`] で返す。
#[must_use]
pub struct Keep<N> {
    api: &'static Api,
    next: N,
}

impl<N> Keep<N> {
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

    /// 頼みが済んで `arrived` が届いた後へ進む。
    pub(in crate::win) fn run(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, arrived: Arrived<'_>) -> Result<Reply, End> {
        let (resuming, _) = self.api.resume.0.ok_or(state("続きを持たない関数"))?;
        resuming(loans, process, at, self, arrived)
    }
}

/// 頼みの運び手 `carry` で、関数が答えるか、頼みがその場で済まなくなるまで進める。
fn driven<D: SetsLastError, O: Operation>(
    ctx: &mut Ctx<'_, '_, D>,
    view: impl for<'a> Fn(&'a mut Ctx<'_, '_, D>) -> O::State<'a>,
    mut carry: impl FnMut(O::Ask, &mut Ctx<'_, '_, D>, Keep<O::Next>) -> Result<Carried<<O::Ask as Ask>::Reply, O::Next>, End>,
    api: &'static Api,
    mut step: Result<Step<O::Ask, O::Next>, Halt>,
) -> Result<Reply, End> {
    loop {
        match step {
            Ok(Step::Done(answer)) => return answered(ctx, answer),
            Ok(Step::Ask(ask, next)) => match carry(ask, ctx, Keep { api, next })? {
                Carried::Now(reply, Keep { next, .. }) => step = O::resume(view(ctx), next, reply),
                Carried::Later(reply) => return Ok(reply),
            },
            Err(halt) => return halted(api.name, ctx.at(), halt),
        }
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
    view: impl for<'a> Fn(&'a mut Ctx<'_, '_, D>) -> O::State<'a>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    call: &Call<'_>,
) -> Result<Reply, End> {
    alone(
        |ctx: &mut Ctx<'_, '_, D>, args| {
            let step = O::start(view(ctx), args);
            driven::<D, O>(ctx, &view, Carry::carry, call.api, step)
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
    view: impl for<'a> Fn(&'a mut Ctx<'_, '_, D>) -> O::State<'a>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    at: At,
    Resume { api, next }: Resume,
    arrived: Arrived<'_>,
) -> Result<Reply, End> {
    let next = next.take::<O::Next>().ok_or_else(|| state("別の関数の続き"))?;
    let reply = <O::Ask as Carry<D>>::received(arrived)?;
    let mut ctx = super::leaf::enter::<D>(loans, process, at)?;
    let step = O::resume(view(&mut ctx), next, reply);
    driven::<D, O>(&mut ctx, &view, Carry::carry, api, step)
}
