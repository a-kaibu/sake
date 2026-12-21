//! 動画を映すウィンドウ (クラス VideoRenderer)。
//!
//! Windows の quartz は、映す先のウィンドウの子として、自分のスレッドに枠の無いウィンドウを作り、再生する間そこへ絵を
//! 描く。作るときも壊すときも、映す先のウィンドウへは何も送らない (Windows 実機 guest/mcivideo.golden)。

use std::rc::Rc;

use kome::ThreadId;
use sake_mpeg1::Frame;

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::{Reply, state};

use super::control::SystemClass;
use super::dialog::{Shape, insert};
use super::{Family, Hwnd, Role, User};

const API: &str = "mciSendCommandA";

/// 映すウィンドウの様式: WS_CHILD | WS_VISIBLE (Windows 実機 guest/mcivideo.golden)。
const STYLE: u32 = 0x5000_0000;

/// ウィンドウ `target` のクライアントの大きさ。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None`
/// - 後: クライアントの幅と高さ @test(sake::guests mcivideo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (読むだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Option<(u32, u32)>)]
pub(in crate::win) fn client_size(user: &User, target: Hwnd) -> Option<(u32, u32)> {
    user.window(target.0).map(|window| window.client.size())
}

/// `target` のクライアントを覆う映すウィンドウを、スレッド `owner` のウィンドウとして作る。
///
/// # 契約
/// - 拒む: `target` が無ければ内部の不変条件の違反、ウィンドウの番号が尽きれば `Limit`
/// - 後: `target` の子の並びの終わりに、見える様式のウィンドウが一つ増え、メッセージは送られない @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クラスを登録した後で番号が尽きる
pub(in crate::win) fn open(ctx: &mut Ctx<'_, '_, User>, owner: ThreadId, target: Hwnd) -> Result<Hwnd, End> {
    let area = ctx.dll().window(target.0).ok_or(state("映す先のウィンドウが無い"))?.client;
    let shape = Shape {
        class: SystemClass::Screen, style: STYLE, ex_style: 0, window: area, client: area, text: Vec::new(),
        family: Family::Child { parent: target, id: 0 }, role: Role::Screen,
    };
    let hwnd = insert(ctx, 0, shape)?;
    ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("作ったウィンドウが無い"))?.thread = owner;
    Ok(hwnd)
}

/// 映すウィンドウに絵 `picture` を描いてホストへ見せる。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: ウィンドウの面が絵の画素 (絵の大きさはウィンドウのクライアントの大きさ) で、ホストへ見せた @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(in crate::win) fn show(ctx: &mut Ctx<'_, '_, User>, screen: Hwnd, picture: &Rc<Frame>) -> Result<(), End> {
    let (user, _, env) = ctx.parts();
    let window = user.windows.get_mut(&screen).ok_or(state("映すウィンドウが無い"))?;
    window.surface = picture.bgrx().into_flattened();
    window.drawn = true;
    super::paint::present(user, env, screen);
    Ok(())
}

/// 映す先のウィンドウを隠し (隠れていれば何も送らない)、MCI の成功を答える。
///
/// # 契約
/// - 拒む: 見えるウィンドウ、無いウィンドウなら `End`
/// - 後: 隠れたウィンドウには何も送らず、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(in crate::win) fn hide_target(ctx: &mut Ctx<'_, '_, User>, target: Hwnd) -> Result<Reply, End> {
    if ctx.dll().window(target.0).ok_or(state("映す先のウィンドウが無い"))?.visible {
        return Err(unsupported(API, User32Case::ChildInShownParent));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}

/// 映す先のウィンドウを見せ (見えていれば何も送らない)、MCI の成功を答える。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: 見える様式のウィンドウで、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(in crate::win) fn show_target(ctx: &mut Ctx<'_, '_, User>, target: Hwnd) -> Result<Reply, End> {
    let window = ctx.dll_mut().windows.get_mut(&target).ok_or(state("映す先のウィンドウが無い"))?;
    window.visible = true;
    window.style |= super::api::WS_VISIBLE;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}

/// 映すウィンドウを壊し、MCI の成功を答える。
///
/// # 契約
/// - 拒む: 映すウィンドウが無ければ内部の不変条件の違反
/// - 後: 映すウィンドウが家族から外れ、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(in crate::win) fn close(ctx: &mut Ctx<'_, '_, User>, _target: Hwnd, screen: Hwnd) -> Result<Reply, End> {
    ctx.dll_mut().forget(screen).ok_or(state("映すウィンドウが無い"))?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}
