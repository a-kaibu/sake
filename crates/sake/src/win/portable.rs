//! 32 ビットと 64 ビットのどちらの呼び出しからも呼べる処理の関数。引数の型は [`sake_winapi::portable`]。
//!
//! 表の行は `api!(Dll, "名前", portable 処理)` と書く。

use std::marker::PhantomData;

pub use sake_winapi::portable::*;

use super::api::{Call, Form, MAX_ARGS};
use super::ctx::{Ctx, DllState, Within, alone, requesting};
use super::leaf::{Loans, Requests};
use super::word::Word;
use super::{Env, Reply, Windows, state};
use crate::end::{End, Unsupported};

/// 両方の幅の処理の関数。`M` は関数の形の印 ([`Alone`]、[`Requesting`])。
pub trait PortableHandler<M>: Copy {
    /// 表の行に書く、32 ビットの呼び出しの語の数。
    const ARGS: u8;

    /// 表の行に書く、x64 の呼び出しのスロットの数。
    const WIDE_ARGS: u8;

    /// 引数ごとの読み方。
    const CLASSES: fn() -> Vec<Class>;

    /// 表の行の処理を呼ぶ。
    ///
    /// # Errors
    ///
    /// 引数の数が表と違うか、DLL の状態を借りられないか、処理の関数の失敗。
    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End>;
}

/// 自分の DLL だけで済む処理の関数 (`fn(&mut Ctx<D>, A)`) の印。
pub struct Alone<D, A>(PhantomData<fn() -> (D, A)>);

/// 葉の DLL にも頼む処理の関数 (`fn(&mut Ctx<D>, Requests, A)`、`D` は本体の DLL) の印。
pub struct Requesting<D, A>(PhantomData<fn() -> (D, A)>);

/// 呼び出しのスロットを、引数の組 `A` にする。
pub(super) fn read<A: PortableArgs>(call: &Call<'_>) -> Result<A, End> {
    let mut slots = [0; MAX_ARGS];
    let args = call.form.slots(call.args, &mut slots).and_then(|slots| A::from_slots(slots, match call.form {
        Form::Stdcall => Word::Narrow,
        Form::Slots => Word::Wide,
    })).ok_or_else(|| state("引数の数が表と違う"))?;
    args.map_err(|lost| End::Unsupported(Unsupported::Wide { api: call.api.name, lost }))
}

impl<F, D: DllState, A: PortableArgs> PortableHandler<Alone<D, A>> for F
where
    F: Copy + for<'w, 'e> Fn(&mut Ctx<'w, 'e, D>, A) -> Result<Reply, End>,
{
    const ARGS: u8 = A::ARGS;
    const WIDE_ARGS: u8 = A::WIDE_ARGS;
    const CLASSES: fn() -> Vec<Class> = A::classes;

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        alone(self, (loans, process), call, read::<A>(call), A::any_drawing_dc)
    }
}

impl<F, D: DllState<Lent = Within, Side = Within, Under = Within>, A: PortableArgs> PortableHandler<Requesting<D, A>> for F
where
    F: Copy + for<'w, 'e, 'a, 'l> Fn(&mut Ctx<'w, 'e, D>, Requests<'a, 'l>, A) -> Result<Reply, End>,
{
    const ARGS: u8 = A::ARGS;
    const WIDE_ARGS: u8 = A::WIDE_ARGS;
    const CLASSES: fn() -> Vec<Class> = A::classes;

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        requesting(self, (loans, process), call, read::<A>(call), A::any_drawing_dc)
    }
}

/// 両方の幅の処理の関数の引数の数 (32 ビットの呼び出しで捨てる語の数)。
#[must_use]
pub const fn args_of<M, H: PortableHandler<M>>(_: &H) -> u8 {
    H::ARGS
}

/// 両方の幅の処理の関数の x64 のスロットの数。
#[must_use]
pub const fn wide_args_of<M, H: PortableHandler<M>>(_: &H) -> u8 {
    H::WIDE_ARGS
}

/// 両方の幅の処理の関数の、引数の読み方。
#[must_use]
pub const fn classes_of<M, H: PortableHandler<M>>(_: &H) -> fn() -> Vec<Class> {
    H::CLASSES
}

/// 表の行の、両方の幅の処理を呼ぶ。
///
/// # Errors
///
/// [`PortableHandler::handle`] のもの。
pub fn dispatch<M, H: PortableHandler<M>>(handler: H, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
    handler.handle(loans, process, call)
}
