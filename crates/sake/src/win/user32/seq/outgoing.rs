//! 段の引数 ([`Param`]) を、送る時点の状態で中身にして手続きへ送る。

use kome::ThreadId;

use super::{API, Fixed, Lent, Param, SWP_NOCLIENTMOVE, SWP_NOCLIENTSIZE, Send, Sent, WindowPos};
use crate::end::End;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::surface::Region;
use crate::win::user32::grow::Repaint;
use crate::win::user32::{Family, Hwnd, Rect, User};
use crate::win::{Reply, state};

/// 送る間だけのウィンドウの DC (クライアントの全体に描ける。メニューの行のメッセージの UAHMENU の DC)。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、DC を作れなければ `End`
/// - 後: 新しいウィンドウの DC (送り終えたら消す) @test(sake::guests showframed::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作る途中で止まる
fn send_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Hgdi, End> {
    crate::win::user32::needs::window_dc(ctx, hwnd, None)
}

/// ウィンドウ `hwnd` の今の位置と大きさの WINDOWPOS。
///
/// # 契約
/// - 拒む: ウィンドウか親が無ければ内部の不変条件の違反
/// - 後: 子なら親のクライアントから、他は画面の左上から見た位置と、大きさ @test(sake::guests movewin::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32, u32) -> Result<WindowPos, End>)]
fn here(user: &User, hwnd: Hwnd, after: u32, flags: u32) -> Result<WindowPos, End> {
    let window = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
    let mut rect = window.window;
    local(user, window.family, core::slice::from_mut(&mut rect))?;
    Ok(WindowPos { hwnd, after, rect: position(rect), flags })
}

/// メッセージを送る。宛先が既に無ければ送らない (`None`)。
///
/// # 契約
/// - 拒む: DC を作れない、または送っている列が無ければ `End`
/// - 後: 宛先が無ければ `None`。あれば引数 (DC と WINDOWPOS は用意して) を作り、送った記録を残して手続きを呼ぶ答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn send_now(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, send: Send) -> Result<Option<Reply>, End> {
    let Some(window) = ctx.dll().window(send.hwnd.0) else { return Ok(None) };
    let target = window.proc_addr;
    let mut lent = None;
    let mut fixed = None;
    let mut arg = |param: Param, ctx: &mut Ctx<'_, '_, User>| -> Result<Arg, End> {
        Ok(match param {
            Param::Value(value) => Arg::Value(value),
            Param::Pos(value) => {
                fixed = Some((value.bytes(), Fixed::Pos));
                Arg::Block(value.bytes())
            }
            Param::Placed { hwnd, after, flags } => {
                let value = here(ctx.dll(), hwnd, after, flags)?;
                fixed = Some((value.bytes(), Fixed::Pos));
                Arg::Block(value.bytes())
            }
            Param::Style(styles) => {
                let bytes: Vec<u8> = crate::guest::le_bytes(&styles);
                fixed = Some((bytes.clone(), Fixed::Style));
                Arg::Block(bytes)
            }
            Param::Repaint(hwnd) => {
                let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
                match crate::win::user32::grow::repaint(window, ctx.dll().desktop.screen) {
                    Repaint::Whole => Arg::Value(1),
                    Repaint::Part(region) => {
                        let handle = crate::win::user32::needs::region_object(ctx, region)?;
                        lent = Some(Lent::Region(handle));
                        Arg::Value(handle.0)
                    }
                }
            }
            Param::MinMax(hwnd) => {
                let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
                Arg::Block(crate::win::user32::frame::min_max(ctx.dll().desktop.screen, crate::win::user32::frame::window_insets(API, crate::win::user32::frame::era(API, ctx.core())?, window)?))
            }
            Param::CalcSize { hwnd, after, flags } => {
                let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
                let rect = ctx.dll().placing.get(&hwnd).copied().ok_or(state("移す先の長方形が無い"))?;
                let mut rects = [rect, window.window, window.client];
                local(ctx.dll(), window.family, &mut rects)?;
                let [rect, ..] = rects;
                let mut bytes: Vec<u8> = rects.iter().flat_map(|rect| rect.bytes()).collect();
                bytes.extend_from_slice(&0u32.to_le_bytes());
                bytes.extend_from_slice(&WindowPos { hwnd, after, rect: position(rect), flags }.bytes());
                Arg::Linked { bytes, pointer: CALC_POS, target: CALC_POS.saturating_add(4) }
            }
            Param::MenuInit(hwnd) => {
                let menu = ctx.dll().window(hwnd.0).and_then(|window| window.menu.as_ref()).map(|menu| menu.handle).ok_or(state("メニューの無いウィンドウ"))?;
                let flags = ctx.dll().menus.bar(menu).ok_or(state("ウィンドウのメニューが無い"))?.bar.flags();
                let handle = send_dc(ctx, hwnd)?;
                lent = Some(Lent::Dc(handle));
                Arg::Block(crate::win::user32::menu::Measure::Init { menu, dc: handle, flags }.bytes().0)
            }
            Param::MenuDraw(hwnd) => {
                let handle = send_dc(ctx, hwnd)?;
                lent = Some(Lent::Dc(handle));
                Arg::Block(crate::win::user32::menu::draw_menu_bytes(ctx, hwnd, handle)?)
            }
            Param::MenuItem { hwnd, position } => {
                let handle = send_dc(ctx, hwnd)?;
                lent = Some(Lent::Dc(handle));
                Arg::Block(crate::win::user32::menu::draw_item_bytes(ctx, hwnd, position, handle)?)
            }
            Param::ControlDc { control, update } => {
                let handle = crate::win::user32::control::paint::control_dc(ctx, control, update)?;
                lent = Some(Lent::Dc(handle));
                Arg::Value(handle.0)
            }
            Param::Framed { hwnd, client, after, flags } => {
                let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
                let flags = flags
                    | if window.client.size() == client.size() { SWP_NOCLIENTSIZE } else { 0 }
                    | if (window.client.left, window.client.top) == (client.left, client.top) { SWP_NOCLIENTMOVE } else { 0 };
                let value = here(ctx.dll(), hwnd, after, flags)?;
                fixed = Some((value.bytes(), Fixed::Pos));
                Arg::Block(value.bytes())
            }
            Param::Measure(measure) => {
                let (bytes, after) = measure.bytes();
                if let Some(after) = after {
                    fixed = Some((after, Fixed::Measure));
                }
                Arg::Block(bytes)
            }
            Param::UpdateDc => {
                let update = ctx.dll().window(send.hwnd.0).map_or_default(|window| Region::clone(&window.update));
                let handle = crate::win::user32::needs::window_dc(ctx, send.hwnd, Some(update))?;
                lent = Some(Lent::Dc(handle));
                Arg::Value(handle.0)
            }
            Param::Exposed(hwnd) => {
                let region = ctx.dll_mut().exposed.remove(&hwnd).ok_or(state("枠の描き直しの領域が無い"))?;
                // ウィンドウの長方形の全体なら領域を作らず 1 を渡す (Windows 実機 guest/drawbar.golden の bar)。
                if ctx.dll().window(hwnd.0).is_some_and(|window| region.areas() == [crate::win::user32::grow::area(window.window)]) {
                    Arg::Value(1)
                } else {
                    let handle = crate::win::user32::needs::region_object(ctx, region)?;
                    lent = Some(Lent::Region(handle));
                    Arg::Value(handle.0)
                }
            }
            Param::Dc => {
                let update = ctx.dll().window(send.hwnd.0).map_or_default(|window| Region::clone(&window.update));
                let system = if update.is_empty() { None } else { Some(update) };
                let handle = crate::win::user32::needs::window_dc(ctx, send.hwnd, system)?;
                lent = Some(Lent::Dc(handle));
                Arg::Value(handle.0)
            }
        })
    };
    let wparam = arg(send.wparam, ctx)?;
    let lparam = arg(send.lparam, ctx)?;
    let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    sequence.sent = Some(Sent { check: send.check, fixed, lent });
    let args = vec![Arg::Value(send.hwnd.0), Arg::Value(send.message), wparam, lparam];
    Ok(Some(Reply::Call(Callback { target, args, then: Then::Sequence })))
}

/// NCCALCSIZE_PARAMS の lppos の位置 (三つの RECT の後)。
const CALC_POS: usize = 48;

/// 長方形の WINDOWPOS の位置と大きさ (x、y、cx、cy)。
///
/// # 契約
/// - 後: 左上と幅と高さ (飽和する) @test(the_sdlwindow_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(Rect) -> [i32; 4])]
pub const fn position(rect: Rect) -> [i32; 4] {
    [rect.left, rect.top, rect.right.saturating_sub(rect.left), rect.bottom.saturating_sub(rect.top)]
}

/// 画面の座標の長方形 `rects` のそれぞれを、家族の位置 `family` のウィンドウが WM_NCCALCSIZE と WM_WINDOWPOSCHANGED で受け取る座標にする。
///
/// # 契約
/// - 拒む: 子の親が無いか、座標が 32 ビットを超えれば内部の不変条件の違反
/// - 後: 子は親のクライアントの左上からの座標 (guest/qlieconf.golden の move)、他は画面の座標のまま @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: rects
/// - 失敗: 変えうる rects — 内部の不変条件の違反で実行を終え、途中まで直した長方形は使わない
///
/// 篩型で絞らない: 座標はどの値でも (引くだけ)
#[flux_rs::spec(fn(&User, Family, &mut [Rect]) -> Result<(), End>)]
fn local(user: &User, family: Family, rects: &mut [Rect]) -> Result<(), End> {
    let shift = crate::win::user32::family::relative(user, family, Rect::default()).ok_or(state("子の親が無い"))?;
    for rect in rects {
        *rect = rect.moved(shift.x, shift.y).ok_or(state("子の座標が 32 ビットを超えた"))?;
    }
    Ok(())
}

/// [`local`] の座標の長方形を画面の座標に戻す。
///
/// # 契約
/// - 拒む: 子の親が無いか、座標が 32 ビットを超えれば内部の不変条件の違反
/// - 後: [`local`] の逆 @test(sake::guests qlieconf::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも (足すだけ)
#[flux_rs::spec(fn(&User, Family, Rect) -> Result<Rect, End>)]
pub(super) fn global(user: &User, family: Family, rect: Rect) -> Result<Rect, End> {
    let shift = crate::win::user32::family::relative(user, family, Rect::default()).ok_or(state("子の親が無い"))?;
    rect.moved(shift.x.wrapping_neg(), shift.y.wrapping_neg()).ok_or(state("子の座標が 32 ビットを超えた"))
}
