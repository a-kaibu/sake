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
use sake::end::End;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Bool32, Hrgn};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::regions::{Mode, combine_scanline, complexity};
use sake_gdi32::surface::{Area, Region};
use crate::defproc::WM_ERASEBKGND;
use crate::paint::own;
use crate::seq::{self, Check, Done, Param, Send, Step};
use crate::{Border, Hwnd, Role, User, needs};
use sake::win::{Reply, state};

/// 関数の表。
pub static APIS: [Api; 4] = [
    row!(User32, "GetUpdateRgn", portable get_update_rgn),
    row!(User32, "InvalidateRgn", invalidate_rgn),
    row!(User32, "ValidateRect", pure(crate::paint::update_view) invalidate::validate_rect),
    row!(User32, "ValidateRgn", validate_rgn),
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

/// 呼んだスレッドのウィンドウ `hwnd` か、無いウィンドウの答え。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、既定の IME のウィンドウか、最後のエラーを書けなければ `End`
/// - 後: ウィンドウがあればそのハンドル、無いか NULL なら ERROR_INVALID_WINDOW_HANDLE で 0 の答え @test(sake::guests validate::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Hwnd, Reply>, End>)]
fn target(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<Result<Hwnd, Reply>, End> {
    if ctx.dll().window(hwnd).is_none() {
        return Ok(Err(super::imewnd::missing(ctx, hwnd, crate::imewnd::Answer(FALSE))?));
    }
    own(ctx, api, hwnd)?;
    Ok(Ok(Hwnd(hwnd)))
}

/// 領域の引数 `region` の矩形 (NULL はウィンドウ `hwnd` のクライアントの全体)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 領域の矩形。領域でなければ `None` @test(sake::guests validate::the_default_host_matches_windows)
fn shape(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, region: u32) -> Result<Option<Vec<Area>>, End> {
    if region == 0 {
        let bounds = seq::window_bounds(ctx, hwnd)?;
        return Ok(Some(vec![bounds]));
    }
    Ok(needs::region_areas(ctx, region))
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、最後のエラーを書けなければ `End`
/// - 後: 領域 (NULL はクライアントの全体) を更新の領域に足して TRUE。領域でなければ何も足さずに TRUE。動画を映すウィンドウは何も変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hrgn, Bool32)) -> Result<Reply, End>)]
fn invalidate_rgn(ctx: &mut Ctx<'_, '_, User>, (hwnd, region, erase): (Hwnd, Hrgn, Bool32)) -> Result<Reply, End> {
    const API: &str = "InvalidateRgn";
    let hwnd = match target(ctx, API, hwnd.0)? {
        Ok(hwnd) => hwnd,
        Err(reply) => return Ok(reply),
    };
    if *ctx.dll().roles.of(hwnd) == Role::Screen {
        return Ok(Reply::Return(TRUE));
    }
    if let Some(areas) = shape(ctx, hwnd, region.0)? {
        change(ctx, hwnd, &areas, Change::Add { erase: erase.0 != 0 })?;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、最後のエラーを書けなければ `End`
/// - 後: 領域 (NULL はクライアントの全体) を更新の領域から減らして TRUE。領域でなければ何も減らさず ERROR_INVALID_HANDLE で TRUE。無いウィンドウと NULL は ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests validate::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hrgn)) -> Result<Reply, End>)]
fn validate_rgn(ctx: &mut Ctx<'_, '_, User>, (hwnd, region): (Hwnd, Hrgn)) -> Result<Reply, End> {
    const API: &str = "ValidateRgn";
    let hwnd = match target(ctx, API, hwnd.0)? {
        Ok(hwnd) => hwnd,
        Err(reply) => return Ok(reply),
    };
    let Some(areas) = shape(ctx, hwnd, region.0)? else {
        return ctx.fail(WinError::INVALID_HANDLE, TRUE);
    };
    change(ctx, hwnd, &areas, Change::Cut)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、枠をまだ描いていない子の消去、kome の失敗なら `End`
/// - 後: 領域のオブジェクトを更新の領域 (見えないウィンドウは空) にして、その種類を返す。`erase` で消去の印があれば、先に WM_ERASEBKGND を送る。領域でなければ NULLREGION、NULL は ERROR_INVALID_HANDLE で 0、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 領域を書いた後で、消去を送れずに止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hrgn, Bool32)) -> Result<Reply, End>)]
fn get_update_rgn(ctx: &mut Ctx<'_, '_, User>, (hwnd, region, erase): (Hwnd, Hrgn, Bool32)) -> Result<Reply, End> {
    const API: &str = "GetUpdateRgn";
    let hwnd = match target(ctx, API, hwnd.0)? {
        Ok(hwnd) => hwnd,
        Err(reply) => return Ok(reply),
    };
    if region.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let update = if ctx.dll().windows.shown(hwnd) {
        let paint = ctx.dll().paints.get(hwnd).ok_or(state("ウィンドウが無い"))?;
        combine_scanline(paint.update.areas(), &[], Mode::Or)
    } else {
        Region::default()
    };
    if !needs::is_region(ctx, region.0) {
        return Ok(Reply::Return(complexity(&Region::default())));
    }
    let (kind, empty) = (complexity(&update), update.is_empty());
    needs::set_region(ctx, Hgdi(region.0), update);
    let paint = ctx.dll().paints.get(hwnd).ok_or(state("ウィンドウが無い"))?;
    if erase.0 == 0 || empty || !paint.erase {
        return Ok(Reply::Return(kind));
    }
    if paint.border == Border::Unpainted {
        return Err(unsupported(API, User32Case::EraseBeforeFrame));
    }
    let step = Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) });
    seq::run(ctx, ctx.at().thread, vec![step], Done::Value(kind))
}
