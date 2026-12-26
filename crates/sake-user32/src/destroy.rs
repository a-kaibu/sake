//! ウィンドウの破棄の順序 (DestroyWindow の WM_UAHDESTROYWINDOW・隠す・WM_DESTROY を親から子へ・WM_NCDESTROY を子から親へ)。
//!
//! 次に何をするかは、user32 の状態だけを見る [`turn`] が決める。ここは、決まったことを、手続きを呼ぶ・列を送る・知らせることで実行する。

mod turn;

pub use self::turn::Destruction;
pub(super) use self::turn::{SWP_HIDDEN, SWP_HIDE, hiding_steps};
use sake_save::Save;
use self::turn::{Next, Turn};
use super::api::{send, window_or_fail};
use super::clipboard::Announced;
use super::seq::Done;
use super::{Hwnd, User};
use sake::end::End;
use sake::win::api::{FALSE, unsupported};
use crate::then::UserThen;
use sake::win::callback::Arg;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};

/// ウィンドウの寿命の段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Life {
    /// CreateWindowExA の途中。
    #[save(1)]
    Creating,
    /// 作り終えた。
    #[save(2)]
    Alive,
    /// DestroyWindow が隠し終え、WM_DESTROY を送っている (その子孫は、外すまで [`Life::Alive`] のまま)。
    #[save(3)]
    Destroying,
    /// 木から外し、WM_NCDESTROY を待っている。
    #[save(4)]
    Freeing,
}

/// ウィンドウを壊し始める (WM_DESTROY を送る)。壊し終えたら `done` を返す。
///
/// # 契約
/// - 拒む: 作成の途中のウィンドウなら `End`
/// - 後: 無ければ ERROR_INVALID_WINDOW_HANDLE、別のスレッドのなら ERROR_ACCESS_DENIED で FALSE。見えないダイアログの中の知らせない子の
///   コントロール ([`super::control::remove::removable`]) は何も送らず最後のエラーも変えずに忘れて `done`。他は最後のエラーを 0 にし、WM_UAHDESTROYWINDOW を送る @test(sake::guests createerr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。最後のエラーを書いた後で、手続きが無いと分かる (内部の不変条件の違反)
/// - 順序: 最後のエラーを 0 にしてから WM_UAHDESTROYWINDOW を送る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<Reply, End>)]
pub(super) fn begin_destroy(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, done: u32) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "DestroyWindow";
    let window = match window_or_fail(ctx, hwnd, FALSE)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    match window.life {
        // 壊しかけのウィンドウも、初めから壊し直す (Windows 実機 guest/destroynest.golden の `t/td/destroy t`)。
        Life::Alive | Life::Destroying | Life::Freeing => {}
        Life::Creating => return Err(unsupported(API, User32Case::DestroyDyingWindow)),
    }
    // 見えないダイアログの中の、知らせない子のコントロール (Windows 実機 guest/richedit.golden の destroy.edit)。
    if let Some(control) = super::control::own_control(ctx.dll(), Hwnd(hwnd))
        && super::control::remove::removable(ctx.dll(), control)
        && !ctx.dll().clipboard.holds(Hwnd(hwnd))
    {
        super::control::remove::remove(ctx, control)?;
        return Ok(Reply::Return(done));
    }
    let window = ctx.dll().window(hwnd).ok_or(state("壊すウィンドウが無い"))?;
    if matches!((window.family, &window.role), (super::Family::Child { .. }, super::Role::Control(_)))
        && (super::control::remove::notifying(ctx.dll(), Hwnd(hwnd)).is_none() || super::control::hide::quiet_child(ctx.dll(), Hwnd(hwnd)).is_none() && super::control::hide::change_shown(ctx.dll(), Hwnd(hwnd), false).is_none())
    {
        return Err(unsupported(API, User32Case::DestroyBusyChild));
    }
    start_destroy(ctx, Hwnd(hwnd), done)
}

/// 生きたウィンドウ `hwnd` を壊し始める ([`turn::start`])。壊し終えたら `done` を返す。
///
/// # 契約
/// - 拒む: [`perform`] の拒むもの
/// - 後: [`turn::start`] を実行する @test(sake::guests createerr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (続きへ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn start_destroy(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    let turn = turn::start(ctx.dll(), hwnd, done);
    perform(ctx, turn)
}

/// 手続きが WM_NCCREATE で断った子 `hwnd` を壊す ([`turn::abandon`])。壊し終えたら `done` を返す。
///
/// # 契約
/// - 拒む: [`perform`] の拒むもの
/// - 後: [`turn::abandon`] を実行する @test(sake::guests childwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 木から外した後で止まる
///
/// 篩型で絞らない: 値はどの値でも (続きへ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn abandon(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, done: u32) -> Result<Reply, End> {
    let turn = turn::abandon(ctx.dll_mut(), hwnd, done);
    perform(ctx, turn)
}

/// 待っていた段の済んだ破棄 `it` を続ける ([`turn::advance`])。
///
/// # 契約
/// - 拒む: [`turn::advance`] と [`perform`] の拒むもの
/// - 後: [`turn::advance`] の決めたことを実行する @test(sake::guests childnest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 実行する途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (続きへ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Box<Destruction>) -> Result<Reply, End>)]
pub(super) fn resume(ctx: &mut Ctx<'_, '_, User>, it: Box<Destruction>) -> Result<Reply, End> {
    let (user, gdi, core, _) = ctx.layers();
    let turn = turn::advance((user, &mut gdi.windows), it, |thread| core.thread_id(thread).is_some())?;
    perform(ctx, turn)
}

/// 決まったこと `turn` を実行する。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反。列と知らせの拒むもの
/// - 後: 忘れたウィンドウのプロパティのアトムを放し、決まっていれば最後のエラーを 0 にして、送る・列を始める・知らせる・関数の結果を返すのどれか @test(sake::guests childnest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 実行する途中で止まる
fn perform(ctx: &mut Ctx<'_, '_, User>, turn: Turn) -> Result<Reply, End> {
    let Turn { props, clears_error, next } = turn;
    super::needs::release_props(ctx, &props);
    if clears_error {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    match next {
        Next::Send { to, message, then } => send(ctx, to, message, Arg::Value(0), Arg::Value(0), UserThen::Destroy(then).then()),
        Next::Sequence { steps, then } => {
            let thread = ctx.thread();
            super::seq::run(ctx, thread, steps, Done::Destroy(then))
        }
        Next::Announce { notice, then } => super::clipboard::announce(ctx, notice, Announced::Disowned(then)),
        Next::Finished(done) => Ok(Reply::Return(done)),
    }
}
