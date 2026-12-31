//! Release の頼み [`Releasing`] と、画面とウィンドウへの手 [`Shift`] の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::api::Dll;
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Callback};
use sake::win::{Reply, WinError};
use sake_ddraw_core::cover::{Move, Shift};
use sake_ddraw_core::release::calls::Releasing;
use sake_save::Save;

use super::Ddraw;
use super::refs::free;

/// SetWindowPos の HWND_TOPMOST。
const HWND_TOPMOST: u32 = 0xFFFF_FFFF;
/// SetWindowPos の HWND_NOTOPMOST。
const HWND_NOTOPMOST: u32 = 0xFFFF_FFFE;

/// 手 `step` を行う user32 の入口と引数。ウィンドウが無いか見えなければ、ウィンドウへの手は無い。
pub(super) fn entry(ctx: &Ctx<'_, '_, Ddraw>, Shift { window, step }: Shift) -> Option<(&'static str, Vec<u32>)> {
    // ウィンドウへの手は、見えるウィンドウだけに行う (隠れたウィンドウの動きは guest/ddwindow.c の測る範囲に無い)。
    let window = window.filter(|window| super::needs::window_of(ctx, Hwnd(*window)).is_some_and(sake_user32::Window::visible));
    match (step, window) {
        (Move::Switch(screen), _) => Some(("sake::ScreenSwitch", vec![screen.width, screen.height])),
        (Move::Announce(screen, bits), _) => Some(("sake::ScreenAnnounce", vec![screen.width, screen.height, bits])),
        (Move::Cover(screen), Some(window)) => Some(("sake::Spread", vec![window, screen.width, screen.height])),
        (Move::Front, Some(window)) => Some(("sake::Topmost", vec![window, HWND_TOPMOST])),
        (Move::Back, Some(window)) => Some(("sake::Topmost", vec![window, HWND_NOTOPMOST])),
        (Move::Cover(_) | Move::Front | Move::Back, None) => None,
    }
}

impl Carry<Ddraw> for Releasing {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Self::Free(cleanup) => {
                free(ctx, cleanup.0)?;
                Ok(Carried::Now((), keep))
            }
            Self::Shift { shift, clears } => {
                if clears {
                    ctx.set_last_error(WinError::SUCCESS)?;
                }
                match entry(ctx, shift) {
                    None => Ok(Carried::Now((), keep)),
                    Some((name, args)) => {
                        let target = ctx.entry_address(Dll::User32, name)?;
                        let args = args.into_iter().map(Arg::Value).collect();
                        Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() })))
                    }
                }
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        match arrived {
            Arrived::Returned(..) | Arrived::Long(..) => Ok(()),
            Arrived::Woken(_) => Err(state("画面の手を待つ Release に、待ちの解けた知らせが届いた")),
        }
    }
}
