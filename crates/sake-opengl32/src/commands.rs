//! 状態を変える関数を表の一行で書くための形。行には、引数から呼び出し ([`Command`]) を作る式だけを書く: 引数の数は式の型から
//! 決まり、今の文脈を引いて呼び出しを行うのは、ここの一つの道だけ。

use std::marker::PhantomData;

use sake_gl::command::Command;

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::Layout;
use sake::win::api::Call;
use sake::win::leaf::Loans;
use sake::win::ctx::{Args, Ctx, Handle, Typed, arg_byte};
use sake::win::{Env, Reply, Windows};

use super::Opengl32;

/// 今の文脈への呼び出し。
pub(super) trait Run {
    /// 今の文脈で行う。文脈が無ければ何もしない。
    ///
    /// # 契約
    /// - 拒む: 描く先の画素を読み書きできなければ `End`
    /// - 後: 値の無い関数の答え @test(sake::guests glset::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
    fn run(self, ctx: &mut Ctx<'_, '_, Opengl32>) -> Result<Reply, End>;
}

impl Run for Command {
    fn run(self, ctx: &mut Ctx<'_, '_, Opengl32>) -> Result<Reply, End> {
        Ok(run(ctx, &self))
    }
}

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

impl<F, A: Args, R: Run> Handle<Made<A>> for Do<F>
where
    F: Copy + Fn(A) -> R,
{
    const ARGS: u8 = arg_byte(A::COUNT);

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        let Do(command) = self;
        let run = move |ctx: &mut Ctx<'_, '_, Opengl32>, args: A| command(args).run(ctx);
        Handle::<Typed<Opengl32, A>>::handle(run, loans, process, call)
    }
}

impl<F, T: Layout, R: Run> Handle<Read<T>> for Behind<F>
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
                Ok(values) => command(values).run(ctx),
                Err(reply) => Ok(reply),
            }
        };
        Handle::<Typed<Opengl32, (Va,)>>::handle(read, loans, process, call)
    }
}

impl<F, T, R: Run, const N: usize> Handle<Read<[T; N]>> for Backward<F>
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
                if let Err(reply) = ctx.read_or_raise::<[T; 1]>(Va::new(at.get().wrapping_add(offset)))? {
                    return Ok(reply);
                }
            }
            match ctx.read_or_raise::<[T; N]>(at)? {
                Ok(values) => command(values).run(ctx),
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

/// 今の文脈で呼び出し `command` を行う。文脈が無ければ何もしない。
///
/// # 契約
/// - 後: 今の文脈の状態が [`sake_gl::context::Context::run`] の通りに変わる。値の無い関数の答え @test(sake::guests glset::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn run(ctx: &mut Ctx<'_, '_, Opengl32>, command: &Command) -> Reply {
    let thread = ctx.thread();
    if let Some((state, shared)) = ctx.dll_mut().current_state(thread) {
        state.run(shared, command);
    }
    Reply::Return(0)
}
