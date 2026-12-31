//! 画面とウィンドウを切り替える関数と Release の頼み [`Screenwise`] の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::run::Screen;
use sake::win::api::Dll;
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Reply, state};
use sake_ddraw_core::cover::calls::{Looked, Screenwise, Shift, Told};
use sake_ddraw_core::cover::{Extent, Move};
use sake_save::Save;

use super::Ddraw;
use super::needs::window_of;
use super::refs::free;

/// SetWindowPos の HWND_TOPMOST。
const HWND_TOPMOST: u32 = 0xFFFF_FFFF;
/// SetWindowPos の HWND_NOTOPMOST。
const HWND_NOTOPMOST: u32 = 0xFFFF_FFFE;

/// 手を行う user32 の入口と引数。ウィンドウが無いか見えなければ、ウィンドウへの手は無い。
fn entry(ctx: &Ctx<'_, '_, Ddraw>, Shift { window, step, before: _ }: Shift) -> Option<(&'static str, Vec<u32>)> {
    // ウィンドウへの手は、見えるウィンドウだけに行う (隠れたウィンドウの動きは guest/ddwindow.c の測る範囲に無い)。
    let window = window.filter(|window| window_of(ctx, Hwnd(*window)).is_some_and(sake_user32::Window::visible));
    match (step, window) {
        (Move::Switch(screen), _) => Some(("sake::ScreenSwitch", vec![screen.width, screen.height])),
        (Move::Announce(screen, bits), _) => Some(("sake::ScreenAnnounce", vec![screen.width, screen.height, bits])),
        (Move::Cover(screen), Some(window)) => Some(("sake::Spread", vec![window, screen.width, screen.height])),
        (Move::Front, Some(window)) => Some(("sake::Topmost", vec![window, HWND_TOPMOST])),
        (Move::Back, Some(window)) => Some(("sake::Topmost", vec![window, HWND_NOTOPMOST])),
        (Move::Cover(_) | Move::Front | Move::Back, None) => None,
    }
}

/// 画面とウィンドウの様子。
fn looked(ctx: &Ctx<'_, '_, Ddraw>, window: Option<u32>, size: Option<Extent>) -> Looked {
    let (width, height) = super::needs::screen_size(ctx);
    let fits = size.is_none_or(|size| Screen::sized(sake_raster::geom::Size { width: size.width, height: size.height }).is_some());
    Looked { screen: Extent { width: width.cast_unsigned(), height: height.cast_unsigned() }, window: window.is_some_and(|window| window_of(ctx, Hwnd(window)).is_some()), fits }
}

impl Carry<Ddraw> for Screenwise {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        match self {
            Self::Look { window, size } => Ok(Carried::Now(Told::Looked(looked(ctx, window, size)), keep)),
            Self::Free(cleanup) => {
                free(ctx, cleanup.0)?;
                Ok(Carried::Now(Told::Freed, keep))
            }
            Self::Shift(shift) => {
                if let Some(error) = shift.before {
                    ctx.set_last_error(error)?;
                }
                let Some((name, args)) = entry(ctx, shift) else { return Ok(Carried::Now(Told::Shifted(false), keep)) };
                let target = ctx.entry_address(Dll::User32, name)?;
                let args = args.into_iter().map(Arg::Value).collect();
                Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() })))
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        match arrived {
            Arrived::Returned(..) | Arrived::Long(..) => Ok(Told::Shifted(true)),
            Arrived::Woken(_) => Err(state("画面の手を待つ関数に、待ちの解けた知らせが届いた")),
        }
    }
}
