//! 更新の領域を足す・減らす・読む関数 (InvalidateRgn・ValidateRect・ValidateRgn・GetUpdateRgn と、InvalidateRect の足し方)。
//!
//! Windows 実機 (guest/validate.golden・validatemore.golden) で測った規則:
//! - 足すのも減らすのも、クライアントの中の点だけ。逆さの矩形は辺を入れ替えて使い、幅か高さの無い矩形は何も足さない。NULL はクライアントの全体。
//!   見えないウィンドウは更新の領域を持たず、TRUE を返すだけ。
//! - 見える子のあるウィンドウへ足すと子の重なる所にも足し、減らすと子からも減らす。子へ足しても親には足さない。
//! - 領域でないハンドルは、InvalidateRgn は何も足さずに TRUE、ValidateRgn は何も減らさずに ERROR_INVALID_HANDLE で TRUE、GetUpdateRgn は
//!   NULLREGION。GetUpdateRgn の NULL は ERROR_INVALID_HANDLE で 0。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。
//! - bErase で足すと、WM_ERASEBKGND を送る印と、BeginPaint の fErase の印が立つ。領域を空にすると送る印だけが降りるので、後の BeginPaint は
//!   送らずに fErase を立てる。
//! - GetUpdateRgn の bErase は、送る印があれば WM_ERASEBKGND を一度送ってから、消す前の領域を返す。

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::regions::{Mode, combine_scanline, complexity};
use crate::win::gdi32::surface::{Area, Region};
use crate::win::user32::defproc::WM_ERASEBKGND;
use crate::win::user32::paint::own;
use crate::win::user32::seq::{self, Check, Done, Param, Send, Step};
use crate::win::user32::{Border, Hwnd, Rect, Role, User, Window, family, needs};
use crate::win::{Reply, access_violation, state};

#[cfg(kani)]
mod proofs;

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(User32, "GetUpdateRgn", get_update_rgn),
    api!(User32, "InvalidateRgn", invalidate_rgn),
    api!(User32, "ValidateRect", validate_rect),
    api!(User32, "ValidateRgn", validate_rgn),
];

/// WS_CLIPCHILDREN。
const WS_CLIPCHILDREN: u32 = 0x0200_0000;

/// 更新の領域の変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    /// 足す。
    Add {
        /// 消去も求めるか (bErase)。
        erase: bool,
    },
    /// 減らす。
    Cut,
}

/// ゲストの矩形 `given` の範囲 (逆さの辺は入れ替える)。
///
/// # 契約
/// - 後: 左右と上下をそれぞれ小さい順に並べた範囲 @kani(user_upright_rect)
///
/// 篩型で絞らない: 座標はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Rect) -> Area)]
pub(super) fn upright(given: Rect) -> Area {
    let (left, right) = (i64::from(given.left), i64::from(given.right));
    let (top, bottom) = (i64::from(given.top), i64::from(given.bottom));
    Area { left: left.min(right), top: top.min(bottom), right: left.max(right), bottom: top.max(bottom) }
}

/// 範囲 `area` を `(dx, dy)` だけずらした範囲。
///
/// # 契約
/// - 後: 四辺をずらした範囲 (端で止まる) @kani(user_shifted_area)
///
/// 篩型で絞らない: 座標はどの値でも (端で止まる)
#[flux_rs::spec(fn(Area, (i64, i64)) -> Area)]
const fn shifted(area: Area, (dx, dy): (i64, i64)) -> Area {
    Area { left: area.left.saturating_add(dx), top: area.top.saturating_add(dy), right: area.right.saturating_add(dx), bottom: area.bottom.saturating_add(dy) }
}

/// 呼んだスレッドのウィンドウ `hwnd` の更新の領域を、`areas` (クライアントの座標、互いに重ならない矩形) で `change` のとおりに変える。
///
/// # 契約
/// - 拒む: 見える子のあるウィンドウで、測っていない重なり方 (子の一部だけにかかる、消去を求めて子にかかる、WS_CLIPCHILDREN) なら `Unsupported`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 見えないウィンドウは変えない。見えるウィンドウとその見える子孫の、クライアントの中の `areas` を足すか減らす。空になれば消去の印を降ろす @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 拒むときは何も変えない。確かめたウィンドウが表から消えている (内部の不変条件の違反) ときだけ、途中まで変えて止まる
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, &[Area], Change) -> Result<(), End>)]
pub(super) fn change(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, areas: &[Area], change: Change) -> Result<(), End> {
    if !family::shown(ctx.dll(), hwnd) {
        return Ok(());
    }
    let bounds = seq::window_bounds(ctx, hwnd)?;
    let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
    let (origin, clips) = ((i64::from(window.client.left), i64::from(window.client.top)), window.style & WS_CLIPCHILDREN != 0);
    let mut children = Vec::new();
    for child in family::descendants(ctx.dll(), hwnd) {
        if !family::shown(ctx.dll(), child) {
            continue;
        }
        let user = ctx.dll();
        let (Some(room), Some(entry)) = (user.child_area(child), user.window(child.0)) else { return Err(state("子のウィンドウが無い")) };
        let shift = (origin.0.saturating_sub(i64::from(entry.client.left)), origin.1.saturating_sub(i64::from(entry.client.top)));
        let reached: Vec<Area> = areas.iter().map(|area| shifted(*area, shift).intersect(room)).filter(|area| !area.is_empty()).collect();
        if reached.is_empty() {
            continue;
        }
        let whole = combine_scanline(&[room], &reached, Mode::Diff).is_empty();
        let measured = match change {
            Change::Add { erase } => whole && !erase && !clips,
            Change::Cut => whole || entry.update.is_empty(),
        };
        if !measured {
            return Err(unsupported(api, User32Case::InvalidateParentOfChildren));
        }
        children.push((child, shift, room));
    }
    let windows = &mut ctx.dll_mut().windows;
    apply(windows.get_mut(&hwnd).ok_or(state("ウィンドウが無い"))?, areas, (0, 0), bounds, change);
    for (child, shift, room) in children {
        apply(windows.get_mut(&child).ok_or(state("ウィンドウが無い"))?, areas, shift, room, change);
    }
    Ok(())
}

/// `window` の更新の領域を、`areas` を `shift` だけずらして `room` の内に狭めたもので変える。
///
/// # 契約
/// - 後: 足すか減らす。消去を求めて足せば消去の印が立ち、減らして空になれば降りる @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows)
/// - 変える: window
///
/// 篩型で絞らない: 座標はどの値でも (端で止まる)
#[flux_rs::spec(fn(&mut Window, &[Area], (i64, i64), Area, Change))]
fn apply(window: &mut Window, areas: &[Area], shift: (i64, i64), room: Area, change: Change) {
    match change {
        Change::Add { erase } => {
            for area in areas {
                let area = shifted(*area, shift).intersect(room);
                if area.is_empty() {
                    continue;
                }
                window.update.add(area);
                window.erase |= erase;
                window.unerased |= erase;
            }
        }
        Change::Cut => {
            let mut cut = Vec::with_capacity(areas.len());
            for area in areas {
                let area = shifted(*area, shift).intersect(room);
                if !area.is_empty() {
                    cut.push(area);
                }
            }
            let left = combine_scanline(window.update.areas(), &cut, Mode::Diff);
            window.erase &= !left.is_empty();
            window.update.replace(left);
        }
    }
}

/// 呼んだスレッドのウィンドウ `hwnd` か、無いウィンドウの答え。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、既定の IME のウィンドウか、最後のエラーを書けなければ `End`
/// - 後: ウィンドウがあればそのハンドル、無いか NULL なら ERROR_INVALID_WINDOW_HANDLE で 0 の答え @test(sake::guests validate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Hwnd, Reply>, End>)]
fn target(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<Result<Hwnd, Reply>, End> {
    if ctx.dll().window(hwnd).is_none() {
        return Ok(Err(super::imewnd::missing(ctx, hwnd, FALSE)?));
    }
    own(ctx, api, hwnd)?;
    Ok(Ok(Hwnd(hwnd)))
}

/// 領域の引数 `region` の矩形 (NULL はウィンドウ `hwnd` のクライアントの全体)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 領域の矩形。領域でなければ `None` @test(sake::guests validate::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, u32) -> Result<Option<Vec<Area>>, End>)]
fn shape(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, region: u32) -> Result<Option<Vec<Area>>, End> {
    if region == 0 {
        let bounds = seq::window_bounds(ctx, hwnd)?;
        return Ok(Some(vec![bounds]));
    }
    Ok(needs::region_areas(ctx, region))
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、[`change`] の拒むもの、最後のエラーを書けなければ `End`
/// - 後: 領域 (NULL はクライアントの全体) を更新の領域に足して TRUE。領域でなければ何も足さずに TRUE。動画を映すウィンドウは何も変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn invalidate_rgn(ctx: &mut Ctx<'_, '_, User>, (hwnd, region, erase): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "InvalidateRgn";
    let hwnd = match target(ctx, API, hwnd)? {
        Ok(hwnd) => hwnd,
        Err(reply) => return Ok(reply),
    };
    if ctx.dll().window(hwnd.0).is_some_and(|window| window.role == Role::Screen) {
        return Ok(Reply::Return(TRUE));
    }
    if let Some(areas) = shape(ctx, hwnd, region)? {
        change(ctx, API, hwnd, &areas, Change::Add { erase: erase != 0 })?;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: NULL のウィンドウ (全てのウィンドウを描き直させる)、別のスレッドのウィンドウ、[`change`] の拒むもの、最後のエラーを書けなければ `End`
/// - 後: 矩形 (NULL はクライアントの全体、逆さの辺は入れ替える) を更新の領域から減らして TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。矩形を読めなければ access violation @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 矩形を読むために借りた後か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn validate_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ValidateRect";
    let mut bytes = [0u8; 16];
    let eip = ctx.at().eip;
    if rect != 0 && let Err(fault) = abi::read_into(ctx.core().process, ctx.env(), Va::new(rect), &mut bytes).or_fault()? {
        return Ok(Reply::Raise(access_violation(eip, fault)));
    }
    if hwnd == 0 {
        return Err(unsupported(API, User32Case::ValidateEveryWindow));
    }
    let hwnd = match target(ctx, API, hwnd)? {
        Ok(hwnd) => hwnd,
        Err(reply) => return Ok(reply),
    };
    let area = if rect == 0 { seq::window_bounds(ctx, hwnd)? } else { upright(Rect::from_bytes(bytes)) };
    change(ctx, API, hwnd, &[area], Change::Cut)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、[`change`] の拒むもの、最後のエラーを書けなければ `End`
/// - 後: 領域 (NULL はクライアントの全体) を更新の領域から減らして TRUE。領域でなければ何も減らさず ERROR_INVALID_HANDLE で TRUE。無いウィンドウと NULL は ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests validate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn validate_rgn(ctx: &mut Ctx<'_, '_, User>, (hwnd, region): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ValidateRgn";
    let hwnd = match target(ctx, API, hwnd)? {
        Ok(hwnd) => hwnd,
        Err(reply) => return Ok(reply),
    };
    let Some(areas) = shape(ctx, hwnd, region)? else {
        return ctx.fail(WinError::INVALID_HANDLE, TRUE);
    };
    change(ctx, API, hwnd, &areas, Change::Cut)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、枠をまだ描いていない子の消去、kome の失敗なら `End`
/// - 後: 領域のオブジェクトを更新の領域 (見えないウィンドウは空) にして、その種類を返す。`erase` で消去の印があれば、先に WM_ERASEBKGND を送る。領域でなければ NULLREGION、NULL は ERROR_INVALID_HANDLE で 0、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を書いた後で、消去を送れずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_update_rgn(ctx: &mut Ctx<'_, '_, User>, (hwnd, region, erase): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetUpdateRgn";
    let hwnd = match target(ctx, API, hwnd)? {
        Ok(hwnd) => hwnd,
        Err(reply) => return Ok(reply),
    };
    if region == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let update = if family::shown(ctx.dll(), hwnd) {
        let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
        combine_scanline(window.update.areas(), &[], Mode::Or)
    } else {
        Region::default()
    };
    if !needs::is_region(ctx, region) {
        return Ok(Reply::Return(complexity(&Region::default())));
    }
    let (kind, empty) = (complexity(&update), update.is_empty());
    needs::set_region(ctx, Hgdi(region), update);
    let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
    if erase == 0 || empty || !window.erase {
        return Ok(Reply::Return(kind));
    }
    if window.border == Border::Unpainted {
        return Err(unsupported(API, User32Case::EraseBeforeFrame));
    }
    let step = Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) });
    seq::run(ctx, ctx.at().thread, vec![step], Done::Value(kind))
}
