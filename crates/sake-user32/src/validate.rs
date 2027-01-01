//! 更新の領域を足す・減らす・読む関数 (InvalidateRgn・ValidateRect・ValidateRgn・GetUpdateRgn と、InvalidateRect の足し方)。
//!
//! Windows 実機 (guest/validate.golden・validatemore.golden) で測った規則:
//! - 足すのも減らすのも、クライアントの中の点だけ。逆さの矩形は辺を入れ替えて使い、幅か高さの無い矩形は何も足さない。NULL はクライアントの全体。
//!   見えないウィンドウは更新の領域を持たず、TRUE を返すだけ。
//! - 見える子のあるウィンドウへ足すと子の重なる所にも足し、減らすと子からも減らす。子へ足しても親には足さない。WS_CLIPCHILDREN のウィンドウは
//!   子を変えない (guest/clipchild.golden)。
//! - 親から足した子は、bErase が無くても、最初の WM_PAINT の処理で枠 (WM_NCPAINT) と背景 (WM_ERASEBKGND) を描く (guest/clipchild.golden)。
//! - 領域でないハンドルは、InvalidateRgn は何も足さずに TRUE、ValidateRgn は何も減らさずに ERROR_INVALID_HANDLE で TRUE、GetUpdateRgn は
//!   NULLREGION。GetUpdateRgn の NULL は ERROR_INVALID_HANDLE で 0。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。
//! - bErase で足すと、WM_ERASEBKGND を送る印と、BeginPaint の fErase の印が立つ。領域を空にすると送る印だけが降りるので、後の BeginPaint は
//!   送らずに fErase を立てる。
//! - GetUpdateRgn の bErase は、送る印があれば WM_ERASEBKGND を一度送ってから、消す前の領域を返す。

use sake_user32_core::invalidate::{self, Change};
use sake_user32_core::invalidate::regions::{GetUpdateRgn, InvalidateRgn, RegionAreas, UpdateAsk, ValidateRgn};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use core::fmt::Debug;
use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_gdi32::surface::Area;
use crate::defproc::WM_ERASEBKGND;
use crate::seq::{self, Check, Done, Param, Send, Step};
use crate::{Hwnd, User, needs};
use sake::win::{Reply, state};

pub(crate) mod winrgn;

/// 関数の表。
pub static APIS: [Api; 4] = [
    row!(User32, "GetUpdateRgn", step(crate::paint::update_view) GetUpdateRgn),
    row!(User32, "InvalidateRgn", narrow step(crate::paint::update_view) InvalidateRgn, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "ValidateRect", pure(crate::paint::update_view) invalidate::validate_rect),
    row!(User32, "ValidateRgn", narrow step(crate::paint::update_view) ValidateRgn, crate::frame::FirstUse::UNMEASURED),
];

/// 呼んだスレッドのウィンドウ `hwnd` の更新の領域を `areas` で変える ([`invalidate::change`])。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: [`invalidate::change`] @test(sake::guests validate::the_default_host_matches_windows)
pub(super) fn change(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, areas: &[Area], change: Change) -> Result<(), End> {
    let user = ctx.dll_mut();
    invalidate::change(&user.windows, &mut user.paints, hwnd, areas, change).map_err(End::Broken)
}

/// 更新の領域が残るウィンドウに、もう一度消去を求める (プロパティシートは、ページの見せ隠しの間に 0 と答えた消去を次の
/// WM_PAINT で受け直す)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 更新の領域が空でなければ消去を求めて 0 @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(crate) fn erase_again(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    let paint = ctx.dll_mut().paints.get_mut(hwnd).ok_or(state("ウィンドウが無い"))?;
    paint.erase |= paint.update.bounds().is_some();
    Ok(Reply::Return(0))
}

impl Carry<User> for RegionAreas {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<Vec<Area>>, N>, End> {
        Ok(Carried::Now(needs::region_areas(ctx, self.0), keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<Vec<Area>>, End> {
        Err(state("その場で済む領域の尋ねに、済んだ知らせが届いた"))
    }
}

impl Carry<User> for UpdateAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        match self {
            Self::Store { region, update } => {
                let region_object = needs::is_region(ctx, region);
                if region_object {
                    needs::set_region(ctx, Hgdi(region), update);
                }
                Ok(Carried::Now(region_object, keep))
            }
            Self::Erase { hwnd, kind } => {
                let step = Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) });
                seq::run(ctx, ctx.at().thread, vec![step], Done::Value(kind)).map(Carried::Later)
            }
        }
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        Err(state("その場で済む更新の領域の尋ねに、済んだ知らせが届いた"))
    }
}
