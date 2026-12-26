//! 状態を変える関数を表の一行で書くための形。行には、引数から呼び出し ([`Order`]) を作る式だけを書く: 引数の数は式の型から
//! 決まり、今の文脈を引いて呼び出しを行うのは、一つの道 ([`submit`]) だけ。

use sake_gl::memory::Places;
use std::marker::PhantomData;

use sake_gl::context::Context;
use sake_gl::error::GlError;
use sake_gl::order::Order;

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::Layout;
use sake::win::api::Call;
use sake::win::leaf::Loans;
use sake::win::ctx::{Args, Ctx, Handle, Typed, arg_byte};
use sake::win::{Env, Reply, Windows};

use super::Opengl32;
use super::orders::submit;
use super::query::ask;

/// 引数の値で呼び出しを作る関数 (glColor3f など)。
#[derive(Clone, Copy)]
pub(super) struct Do<F>(pub(super) F);

/// 一つの引数の指す数の並びで呼び出しを作る関数 (glColor3fv など)。
#[derive(Clone, Copy)]
pub(super) struct Behind<F>(pub(super) F);

/// [`Do`] の印。
pub(crate) struct Made<A>(PhantomData<fn() -> A>);

/// [`Behind`] と [`Backward`] の印。引数は番地の一つだけ。
pub(crate) struct Read<T>(PhantomData<fn() -> T>);

/// 一つの引数の指す数の並びを、最後の数から読んで呼び出しを作る関数 (glTexCoord2fv など)。
#[derive(Clone, Copy)]
pub(super) struct Backward<F>(pub(super) F);

/// 今の文脈に、引数の値を覚えさせる関数 (glVertexPointer など)。リストを作っている間も、すぐに行う。glBegin と glEnd の間は GL_INVALID_OPERATION で何も覚えない。
#[derive(Clone, Copy)]
pub(super) struct Tell<F>(pub(super) F);

impl<F, A: Args> Handle<Made<A>> for Tell<F>
where
    F: Copy + Fn(&mut Context, A) -> Result<(), GlError>,
{
    const ARGS: u8 = arg_byte(A::COUNT);

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        let Tell(told) = self;
        let run = move |ctx: &mut Ctx<'_, '_, Opengl32>, args: A| {
            ask(ctx, |context| {
                context.outside()?;
                told(context, args)
            });
            Ok(Reply::Return(0))
        };
        Handle::<Typed<Opengl32, A>>::handle(run, loans, process, call)
    }
}

impl<F, A: Args, R: Into<Order>> Handle<Made<A>> for Do<F>
where
    F: Copy + Fn(A) -> R,
{
    const ARGS: u8 = arg_byte(A::COUNT);

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        let Do(command) = self;
        let run = move |ctx: &mut Ctx<'_, '_, Opengl32>, args: A| submit(ctx, command(args).into());
        Handle::<Typed<Opengl32, A>>::handle(run, loans, process, call)
    }
}

impl<F, T: Layout, R: Into<Order>> Handle<Read<T>> for Behind<F>
where
    F: Copy + Fn(T) -> R,
{
    const ARGS: u8 = 1;

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        let Behind(command) = self;
        let read = move |ctx: &mut Ctx<'_, '_, Opengl32>, (at,): (Va,)| {
            if !current(ctx) {
                return Ok(Reply::Return(0));
            }
            match ctx.read_or_raise::<T>(at)? {
                Ok(values) => submit(ctx, command(values).into()),
                Err(reply) => Ok(reply),
            }
        };
        Handle::<Typed<Opengl32, (Va,)>>::handle(read, loans, process, call)
    }
}

impl<F, T, R: Into<Order>, const N: usize> Handle<Read<[T; N]>> for Backward<F>
where
    [T; 1]: Layout,
    F: Copy + Fn([T; N]) -> R,
    [T; N]: Layout,
{
    const ARGS: u8 = 1;

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        let Backward(command) = self;
        let read = move |ctx: &mut Ctx<'_, '_, Opengl32>, (at,): (Va,)| {
            if !current(ctx) {
                return Ok(Reply::Return(0));
            }
            let mut offsets = [0; N];
            for (slot, offset) in offsets.iter_mut().zip((0..).step_by(size_of::<T>())) {
                *slot = offset;
            }
            for offset in offsets.into_iter().rev() {
                if let Err(reply) = ctx.read_or_raise::<[T; 1]>(Va::new(Places::bytes(at.get()).at(offset)))? {
                    return Ok(reply);
                }
            }
            match ctx.read_or_raise::<[T; N]>(at)? {
                Ok(values) => submit(ctx, command(values).into()),
                Err(reply) => Ok(reply),
            }
        };
        Handle::<Typed<Opengl32, (Va,)>>::handle(read, loans, process, call)
    }
}

/// 呼び出したスレッドに今の文脈があるか。
///
/// # 契約
/// - 後: 今の文脈があれば真 @test(sake::guests glstate::the_default_host_matches_windows)
pub(super) fn current(ctx: &Ctx<'_, '_, Opengl32>) -> bool {
    ctx.dll().is_current(ctx.thread())
}
