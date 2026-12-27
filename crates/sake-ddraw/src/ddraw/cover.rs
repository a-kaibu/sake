//! 排他の協調レベルと表示モードの切り替えの手 ([`sake_ddraw_core::cover`]) を、user32 の入口を順に呼んで行う。

use sake_ddraw_core::cover::{Extent, Move};
use sake_save::Save;
use sake::win::api::Dll;
use sake::end::End;
use sake::run::Screen;
use sake::win::{Reply, WinError};
use sake::win::args::Hwnd;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf;

use crate::ddraw::Ddraw;

/// SetWindowPos の HWND_TOPMOST。
const HWND_TOPMOST: u32 = 0xFFFF_FFFF;
/// SetWindowPos の HWND_NOTOPMOST。
const HWND_NOTOPMOST: u32 = 0xFFFF_FFFE;

/// 切り替えの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Covering {
    /// 協調レベルのウィンドウ。無ければ画面の手だけを行う。
    #[save(1)]
    pub(super) window: Option<u32>,
    /// 残りの手。
    #[save(2)]
    pub(super) rest: Vec<Move>,
    /// 全て終えたときの答え。
    #[save(3)]
    pub(super) result: u32,
    /// 手を一つでも行ったか。
    #[save(4)]
    pub(super) moved: bool,
}

/// 画面の大きさ `extent` を、sake の画面がとれる大きさなら返す。
pub(super) fn screen_of(extent: Extent) -> bool {
    Screen::sized(sake_raster::geom::Size { width: extent.width, height: extent.height }).is_some()
}

/// 次の手の user32 の入口を呼ぶ。残りが無ければ答えを返す。
///
/// # 契約
/// - 拒む: user32 の入口を引けないか、入口が拒めば `End`
/// - 後: ウィンドウの無いウィンドウの手は飛ばし、残りの先頭を呼んで残りを続きにする @test(sake::guests ddwindow::the_default_host_matches_windows)
pub(super) fn step(ctx: &mut Ctx<'_, '_, Ddraw>, mut covering: Covering) -> Result<Reply, End> {
    // ウィンドウへの手は、見えるウィンドウだけに行う (隠れたウィンドウの動きは guest/ddwindow.c の測る範囲に無い)。
    let window = covering.window.filter(|window| super::needs::window_of(ctx, Hwnd(*window)).is_some_and(sake_user32::Window::visible));
    while !covering.rest.is_empty() {
        let (name, args) = match (covering.rest.remove(0), window) {
            (Move::Switch(screen), _) => ("sake::ScreenSwitch", vec![screen.width, screen.height]),
            (Move::Announce(screen, bits), _) => ("sake::ScreenAnnounce", vec![screen.width, screen.height, bits]),
            (Move::Cover(screen), Some(window)) => ("sake::Spread", vec![window, screen.width, screen.height]),
            (Move::Front, Some(window)) => ("sake::Topmost", vec![window, HWND_TOPMOST]),
            (Move::Back, Some(window)) => ("sake::Topmost", vec![window, HWND_NOTOPMOST]),
            (Move::Cover(_) | Move::Front | Move::Back, None) => continue,
        };
        let target = ctx.entry_address(Dll::User32, name)?;
        covering.moved = true;
        let next = super::Next::Cover(covering);
        return Ok(leaf::call(ctx, target, args.into_iter().map(Arg::Value).collect(), &next));
    }
    // 実機: 切り替えた呼び出しの後の最後のエラーは 0 (guest/ddwindow.golden)。
    if covering.moved {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(covering.result))
}
