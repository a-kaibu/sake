//! 関数を、呼び出しの表に置ける形にする。

use super::*;

/// 文脈の形の処理の関数 (`fn(&mut Ctx<D>, A)`) の印。
pub struct Typed<D, A>(PhantomData<fn() -> (D, A)>);

/// 表の行に置ける処理の関数。印 `M` は形を区別するだけで、関数の型から一つに決まる。
pub trait Handle<M>: Copy {
    /// 引数の数 (stdcall で捨てる語の数)。
    const ARGS: u8;

    /// 呼び出しを処理する。
    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End>;
}

/// 描く先の DC を受け取る関数 `name` に、メタファイルの DC を渡した。
///
/// # 契約
/// - 拒む: 引数にメタファイルの DC があれば `Unsupported`
pub(in crate::win) fn refuse_recording(recording: bool, name: &'static str) -> Result<(), End> {
    if recording {
        return Err(super::super::api::unsupported(name, super::super::cases::CoreCase::MetafileDc));
    }
    Ok(())
}

impl<F, D: DllState, A: Args> Handle<Typed<D, A>> for F
where
    F: Copy + for<'w, 'e> Fn(&mut Ctx<'w, 'e, D>, A) -> Result<Reply, End>,
{
    const ARGS: u8 = arg_byte(A::COUNT);

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        alone(self, (loans, process), call, A::from_words(call.args).ok_or_else(|| crate::win::state("引数の数が表と違う")), A::any_drawing_dc)
    }
}

/// 葉の DLL にも頼む処理の関数 (`fn(&mut Ctx<D>, Requests, A)`、`D` は本体の DLL) の印。
pub struct Requesting<D, A>(PhantomData<fn() -> (D, A)>);

impl<F, D: DllState<Lent = Within, Side = Within, Under = Within>, A: Args> Handle<Requesting<D, A>> for F
where
    F: Copy + for<'w, 'e, 'a, 'l> Fn(&mut Ctx<'w, 'e, D>, Requests<'a, 'l>, A) -> Result<Reply, End>,
{
    const ARGS: u8 = arg_byte(A::COUNT);

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        requesting(self, (loans, process), call, A::from_words(call.args).ok_or_else(|| crate::win::state("引数の数が表と違う")), A::any_drawing_dc)
    }
}

/// 自分の DLL だけで済む処理の関数を、読んだ引数 `args` と DLL の文脈で呼び、DLL の後始末 ([`DllState::SETTLE`]) をする。`drawing` は引数に
/// 記録中の DC があるかを見る。
///
/// # Errors
///
/// 引数を読めないか、DLL の状態を借りられないか、記録中の DC を渡されたか、処理の関数の失敗。
// 表の行ごとの `handle` に埋め込むと、行ごとの引数と結果の写しが一段減り、配る wasm が小さくなる。
#[inline]
pub(in crate::win) fn alone<D: DllState, A>(
    handler: impl FnOnce(&mut Ctx<'_, '_, D>, A) -> Result<Reply, End>,
    (loans, process): (&mut Loans<'_>, (&mut Windows, &mut Env<'_>)),
    call: &Call<'_>,
    args: Result<A, End>,
    drawing: fn(&A, &BTreeSet<u32>) -> bool,
) -> Result<Reply, End> {
    let args = args?;
    let mut ctx = super::super::leaf::enter(loans, process, At { thread: call.thread, eip: call.eip })?;
    refuse_recording(drawing(&args, &ctx.core().recording_dcs), call.api.name)?;
    let reply = handler(&mut ctx, args);
    match D::SETTLE {
        Some(settle) => settle(&mut ctx, reply?),
        None => reply,
    }
}

/// 葉の DLL にも頼む処理の関数を、読んだ引数 `args` と本体の DLL の文脈で呼ぶ。`drawing` は引数に記録中の DC があるかを見る。
///
/// # Errors
///
/// 引数を読めないか、記録中の DC を渡されたか、処理の関数の失敗。
pub(in crate::win) fn requesting<D: DllState<Lent = Within, Side = Within, Under = Within>, A>(
    handler: impl FnOnce(&mut Ctx<'_, '_, D>, Requests<'_, '_>, A) -> Result<Reply, End>,
    (loans, (win, env)): (&mut Loans<'_>, (&mut Windows, &mut Env<'_>)),
    call: &Call<'_>,
    args: Result<A, End>,
    drawing: fn(&A, &BTreeSet<u32>) -> bool,
) -> Result<Reply, End> {
    let args = args?;
    refuse_recording(drawing(&args, &win.core.recording_dcs), call.api.name)?;
    handler(&mut Ctx::new(win, env, At { thread: call.thread, eip: call.eip }), Requests::new(loans), args)
}

/// 表の行の処理を呼ぶ。
pub fn dispatch<M, H: Handle<M>>(handler: H, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
    handler.handle(loans, process, call)
}
