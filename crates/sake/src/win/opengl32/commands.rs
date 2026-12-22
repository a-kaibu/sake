//! 状態を変える関数を表の一行で書くための形。行には、引数から呼び出し ([`Command`]) を作る式だけを書く: 引数の数は式の型から
//! 決まり、今の文脈を引いて呼び出しを行うのは、ここの一つの道だけ。

use sake_gl::command::Command;

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::Layout;
use crate::win::api::Call;
use crate::win::ctx::{Args, Ctx, Handle, Typed, arg_byte};
use crate::win::{Env, Reply, Windows};

use super::Opengl32;

/// 引数の値で呼び出しを作る関数 (glColor3f など)。
#[derive(Clone, Copy)]
pub(super) struct Do<F>(pub(super) F);

/// 一つの引数の指す数の並びで呼び出しを作る関数 (glColor3fv など)。
#[derive(Clone, Copy)]
pub(super) struct Behind<F>(pub(super) F);

impl<F, A: Args> Handle<(Opengl32, A)> for Do<F>
where
    F: Copy + Fn(A) -> Command,
{
    const ARGS: u8 = arg_byte(A::COUNT);

    fn handle(self, win: &mut Windows, env: &mut Env<'_>, call: &Call<'_>) -> Result<Reply, End> {
        let Do(command) = self;
        let run = move |ctx: &mut Ctx<'_, '_, Opengl32>, args: A| Ok(run(ctx, &command(args)));
        Handle::<Typed<Opengl32, A>>::handle(run, win, env, call)
    }
}

impl<F, T: Layout> Handle<(Opengl32, T)> for Behind<F>
where
    F: Copy + Fn(T) -> Command,
{
    const ARGS: u8 = 1;

    fn handle(self, win: &mut Windows, env: &mut Env<'_>, call: &Call<'_>) -> Result<Reply, End> {
        let Behind(command) = self;
        let read = move |ctx: &mut Ctx<'_, '_, Opengl32>, (at,): (Va,)| {
            if !current(ctx) {
                return Ok(Reply::Return(0));
            }
            Ok(match ctx.read_or_raise::<T>(at)? {
                Ok(values) => run(ctx, &command(values)),
                Err(reply) => reply,
            })
        };
        Handle::<Typed<Opengl32, (Va,)>>::handle(read, win, env, call)
    }
}

/// 呼び出したスレッドに今の文脈があるか。
///
/// # 契約
/// - 後: 今の文脈があれば真 @test(sake::guests glstate::the_default_host_matches_windows)
pub(super) fn current(ctx: &mut Ctx<'_, '_, Opengl32>) -> bool {
    let thread = ctx.thread();
    ctx.dll_mut().current_state(thread).is_some()
}

/// 今の文脈で呼び出し `command` を行う。文脈が無ければ何もしない。
///
/// # 契約
/// - 後: 今の文脈の状態が [`sake_gl::context::Context::run`] の通りに変わる。値の無い関数の答え @test(sake::guests glset::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn run(ctx: &mut Ctx<'_, '_, Opengl32>, command: &Command) -> Reply {
    let thread = ctx.thread();
    if let Some(state) = ctx.dll_mut().current_state(thread) {
        state.run(command);
    }
    Reply::Return(0)
}
