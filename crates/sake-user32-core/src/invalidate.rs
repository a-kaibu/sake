//! 更新の領域を足す・減らす (user32 の `InvalidateRect`・`ValidateRect`・`GetUpdateRect` と、領域の関数の共通の足し方)。
//!
//! Windows 実機 (guest/validate.golden・validatemore.golden・invalall.golden・clipchild.golden) で測った規則:
//! - 足すのも減らすのも、クライアントの中の点だけ。逆さの矩形は辺を入れ替えて使い、幅か高さの無い矩形は何も足さない。NULL はクライアントの全体。
//!   見えないウィンドウは更新の領域を持たず、TRUE を返すだけ。
//! - 見える子のあるウィンドウへ足すと子の重なる所にも足し、減らすと子からも減らす。子へ足しても親には足さない。
//! - 親から足した子は、bErase が無くても、最初の `WM_PAINT` の処理で枠 (`WM_NCPAINT`) と背景 (`WM_ERASEBKGND`) を描く。

pub mod regions;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::{Broken, Case};
use sake_geom::{Point, Rect, Size};
use sake_raster::gdi::region::{Area, Mode, combine_scanline};
use sake_winapi::args::{Bool32, Flags, Hrgn, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::border::Border;
use crate::cases::User32Case;
use crate::childframe;
use crate::mapping::wide_difference;
use crate::paints::{Paint, Paints};
use crate::stray::{Strays, missing};
use crate::windows::Windows;
use kome::ThreadId;

/// 更新の領域の変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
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
/// - 後: 左右と上下をそれぞれ小さい順に並べた範囲 @kani(user_upright_rect) @test(a_rectangle_is_clipped_to_the_client)
#[must_use]
pub fn upright(given: Rect<i32>) -> Area {
    let (left, right) = (i64::from(given.left), i64::from(given.right));
    let (top, bottom) = (i64::from(given.top), i64::from(given.bottom));
    Area { left: left.min(right), top: top.min(bottom), right: left.max(right), bottom: top.max(bottom) }
}

const fn broken(text: &'static str) -> Broken {
    Broken::State(text)
}

/// ウィンドウ `hwnd` のクライアントの全体 (クライアントの座標)。
///
/// # Errors
///
/// ウィンドウが無い。
///
/// # 契約
/// - 後: クライアントの全体 @test(a_rectangle_is_clipped_to_the_client)
pub fn client_area(windows: &Windows, hwnd: Hwnd) -> Result<Area, Broken> {
    let (width, height) = windows.get(&hwnd).ok_or(broken("ウィンドウが無い"))?.client().size();
    Ok(Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) }))
}

/// ウィンドウ `hwnd` の更新の領域を、`areas` (クライアントの座標、互いに重ならない矩形) で `change` のとおりに変える。
///
/// # Errors
///
/// ウィンドウが無い (内部の不変条件の違反)。
///
/// # 契約
/// - 後: 見えないウィンドウは変えない。見えるウィンドウと、その下に描く見える子孫の、クライアントの中の `areas` を足すか減らす。足した子孫は枠と背景も描き直す。空になれば消去の印を降ろす @test(a_rectangle_is_clipped_to_the_client) @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows) @test(sake::guests clipchild::the_default_host_matches_windows)
pub fn change(windows: &Windows, paints: &mut Paints, hwnd: Hwnd, areas: &[Area], change: Change) -> Result<(), Broken> {
    if !windows.shown(hwnd) {
        return Ok(());
    }
    let bounds = client_area(windows, hwnd)?;
    let client = windows.get(&hwnd).ok_or(broken("ウィンドウが無い"))?.client();
    let mut children = Vec::new();
    for child in windows.overdrawn(hwnd) {
        let (Some(room), Some(entry)) = (windows.child_area(child), windows.get(&child)) else { return Err(broken("子のウィンドウが無い")) };
        let shift = wide_difference(Point { x: client.left, y: client.top }, Point { x: entry.client().left, y: entry.client().top });
        children.push((child, shift, room));
    }
    apply(paints.get_mut(hwnd).ok_or(broken("ウィンドウが無い"))?, areas, Point { x: 0, y: 0 }, bounds, change);
    for (child, shift, room) in children {
        let paint = paints.get_mut(child).ok_or(broken("ウィンドウが無い"))?;
        if apply(paint, areas, shift, room, change) && matches!(change, Change::Add { .. }) {
            paint.erase = true;
            paint.border = Border::Unpainted;
        }
    }
    Ok(())
}

/// `paint` の更新の領域を、`areas` を `shift` だけずらして `room` の内に狭めたもので変える。足すか減らす所があれば真。
fn apply(paint: &mut Paint, areas: &[Area], shift: Point<i64>, room: Area, change: Change) -> bool {
    let mut reached = Vec::with_capacity(areas.len());
    for area in areas {
        let area = area.shift(shift).intersect(room);
        if !area.is_empty() {
            reached.push(area);
        }
    }
    match change {
        Change::Add { erase } => {
            for area in &reached {
                paint.update.add(*area);
            }
            paint.erase |= erase && !reached.is_empty();
            paint.unerased |= erase && !reached.is_empty();
        }
        Change::Cut => {
            let left = combine_scanline(paint.update.areas(), &reached, Mode::Diff);
            if left.is_empty() {
                paint.erase = false;
            }
            paint.update.replace(left);
        }
    }
    !reached.is_empty()
}

/// 更新の領域を囲む `bounds` の RECT の四つの辺。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない辺があれば `None` @kani(user_update_sides)
/// - 後: 左・上・右・下。領域が空 (`None`) なら四つとも 0 @kani(user_update_sides) @test(a_rectangle_is_clipped_to_the_client)
#[must_use]
pub fn update_sides(bounds: Option<Area>) -> Option<[i32; 4]> {
    let Some(Area { left, top, right, bottom }) = bounds else { return Some([0; 4]) };
    let side = |value: i64| i32::try_from(value).ok();
    Some([side(left)?, side(top)?, side(right)?, side(bottom)?])
}

/// ウィンドウの表の外の状態。
pub trait Screens {
    /// `hwnd` が動画を映すウィンドウか。
    fn is_screen(&self, hwnd: Hwnd) -> bool;
}

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 描き直しの状態。
    pub paints: &'a mut Paints,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 表の外の状態。
    pub screens: &'a dyn Screens,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

impl View<'_> {
    /// 呼んだスレッドのウィンドウ `hwnd` か確かめる。
    fn own(&self, hwnd: Hwnd) -> Result<(), Halt> {
        self.windows.owned_by_thread(hwnd, self.thread).map_err(refused)
    }

    /// NULL でない矩形の番地の矩形。
    fn rectangle(&mut self, at: Va) -> Result<Option<Area>, Halt> {
        if at.get() == 0 {
            return Ok(None);
        }
        Ok(Some(upright(Rect::from_bytes(self.guest.read::<16>(at)?))))
    }
}

/// 測った、隠れたウィンドウの全体への RedrawWindow の旗: RDW_INVALIDATE | RDW_ERASE (Windows 実機 guest/qlieconf.golden の redraw) と、
/// それに RDW_ALLCHILDREN | RDW_FRAME を足したものと、さらに RDW_UPDATENOW を足したもの (guest/flatsb.golden の redraw)。
const REDRAW_FLAGS: [u32; 3] = [0x0005, 0x0485, 0x0585];

/// RedrawWindow が何もしないと測った形か: 隠れた (`visible` が偽) ウィンドウの全体 (`whole`) への [`REDRAW_FLAGS`]。
///
/// # 契約
/// - 後: 測った形なら真 @test(sake::guests flatsb::the_default_host_matches_windows) @test(only_a_hidden_whole_window_redraws_nothing) @kani(user_redraw_hidden)
const fn redraws_nothing(visible: bool, whole: bool, flags: u32) -> bool {
    let [client, plain, now] = REDRAW_FLAGS;
    !visible && whole && (flags == client || flags == plain || flags == now)
}

/// `RedrawWindow`。
///
/// # Errors
///
/// 呼んだスレッドのでないウィンドウ、[`redraws_nothing`] でない形。
///
/// # 契約
/// - 後: 何も変えずに TRUE @test(only_a_hidden_whole_window_redraws_nothing) @test(sake::guests flatsb::the_default_host_matches_windows)
pub fn redraw_window(view: View<'_>, (hwnd, rect, region, flags): (Hwnd, Va, Hrgn, Flags)) -> Result<Answer, Halt> {
    view.own(hwnd)?;
    if !redraws_nothing(view.windows.shown(hwnd), rect.get() == 0 && region.0 == 0, flags.0) {
        return Err(refused(User32Case::RedrawForm));
    }
    Ok(Answer::new(TRUE))
}

/// `InvalidateRect`。
///
/// # Errors
///
/// 呼んだスレッドのでないウィンドウ、読めない矩形。
///
/// # 契約
/// - 後: ウィンドウが NULL なら何もせずに TRUE (guest/invalall.golden)。動画を映すウィンドウは何も変えず TRUE。他は矩形 (0 ならクライアントの全体) をクライアントに切り詰めて更新の領域に足し、`erase` で空でなければ消去を求める @test(a_rectangle_is_clipped_to_the_client) @test(sake::guests invalall::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows)
pub fn invalidate_rect(mut view: View<'_>, (hwnd, rect, erase): (Hwnd, Va, Bool32)) -> Result<Answer, Halt> {
    let given = view.rectangle(rect)?;
    // 動画を映すウィンドウの描き直しは、動画のスレッドが今の絵を描き直すので、絵は変わらない (guest/mcivideo.golden)。
    if hwnd.0 == 0 || view.screens.is_screen(hwnd) {
        return Ok(Answer::new(TRUE));
    }
    view.own(hwnd)?;
    let area = match given {
        Some(area) => area,
        None => client_area(view.windows, hwnd).map_err(Halt::Broken)?,
    };
    change(view.windows, view.paints, hwnd, &[area], Change::Add { erase: erase.0 != 0 }).map_err(Halt::Broken)?;
    Ok(Answer::new(TRUE))
}

/// `ValidateRect`。
///
/// # Errors
///
/// NULL のウィンドウ (全てのウィンドウを描き直させる)、別のスレッドのウィンドウ、読めない矩形。
///
/// # 契約
/// - 後: 矩形 (NULL はクライアントの全体、逆さの辺は入れ替える) を更新の領域から減らして TRUE。無いウィンドウは `ERROR_INVALID_WINDOW_HANDLE` で FALSE @test(a_rectangle_is_clipped_to_the_client) @test(sake::guests validate::the_default_host_matches_windows) @test(sake::guests validatemore::the_default_host_matches_windows)
pub fn validate_rect(mut view: View<'_>, (hwnd, rect): (Hwnd, Va)) -> Result<Answer, Halt> {
    let given = view.rectangle(rect)?;
    if hwnd.0 == 0 {
        return Err(refused(User32Case::ValidateEveryWindow));
    }
    if !view.windows.contains_key(&hwnd) {
        return missing(&view.strays, hwnd, FALSE);
    }
    view.own(hwnd)?;
    let area = match given {
        Some(area) => area,
        None => client_area(view.windows, hwnd).map_err(Halt::Broken)?,
    };
    change(view.windows, view.paints, hwnd, &[area], Change::Cut).map_err(Halt::Broken)?;
    Ok(Answer::new(TRUE))
}

/// `GetUpdateRect`。
///
/// # Errors
///
/// 呼んだスレッドのでないウィンドウ、消去を送る (`erase` が 0 でない) 呼び出し、書けない長方形。
///
/// # 契約
/// - 後: 更新の領域を囲む長方形 (クライアントの座標。空なら 0,0,0,0) を書いて、空でなければ TRUE、空なら FALSE (最後のエラーは変えない)。NULL の長方形には書かない @test(a_rectangle_is_clipped_to_the_client) @test(sake::guests formstay::the_default_host_matches_windows)
pub fn get_update_rect(mut view: View<'_>, (hwnd, rect, erase): (Hwnd, Va, Bool32)) -> Result<Answer, Halt> {
    view.own(hwnd)?;
    if erase.0 != 0 {
        return Err(refused(User32Case::UpdateRectErase));
    }
    let paint = view.paints.get(hwnd).ok_or(Halt::Broken(broken("ウィンドウが無い")))?;
    let (mut bounds, pending) = (paint.update.bounds(), paint.border == Border::Unpainted);
    let window = view.windows.get(&hwnd).ok_or(Halt::Broken(broken("ウィンドウが無い")))?;
    if pending && childframe::barred_window(window) {
        let (width, height) = window.client().size();
        let size = Size { width, height };
        bounds = bounds.map(|bounds| childframe::with_bars(bounds, window.style, size));
    }
    if rect.get() != 0 {
        let sides = update_sides(bounds).ok_or(Halt::Broken(broken("更新の領域の座標")))?;
        let bytes: Vec<u8> = sides.iter().flat_map(|side| side.to_le_bytes()).collect();
        view.guest.write(rect, &bytes)?;
    }
    Ok(Answer::new(if bounds.is_some() { TRUE } else { FALSE }))
}
