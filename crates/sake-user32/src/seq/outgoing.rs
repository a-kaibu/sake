//! 段の引数 ([`Param`]) を、送る時点の状態で中身にして手続きへ送る。

use crate::api::procedure_args;
use kome::ThreadId;

use super::{API, Check, Fixed, Lent, Param, Picture, Send, Sent, WindowPos};
use sake::win::api::Dll;
use sake::end::End;
use crate::then::UserThen;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake_winapi::word::Word;
use sake_gdi32::Hgdi;
use sake_gdi32::surface::Region;
use crate::grow::Repaint;
use sake_user32_core::windowpos::{CALC_POS, CalcSize, inactive_wparam, position};
use crate::{Hwnd, User, moving};
use sake::win::{Reply, state};

/// 値の引数で送るメッセージの語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words {
    /// 番号。
    pub message: u32,
    /// 一つ目の引数。
    pub wparam: u32,
    /// 二つ目の引数。
    pub lparam: u32,
}

/// 送る間だけのウィンドウの DC (クライアントの全体に描ける。メニューの行のメッセージの UAHMENU の DC)。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、DC を作れなければ `End`
/// - 後: 新しいウィンドウの DC (送り終えたら消す) @test(sake::guests showframed::the_default_host_matches_windows)
fn send_dc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Hgdi, End> {
    crate::needs::window_dc(ctx, hwnd, None)
}

/// メッセージを送る。宛先が既に無ければ送らない (`None`)。
pub(super) fn send_now(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, send: Send) -> Result<Option<Reply>, End> {
    let Some(window) = ctx.dll().window(send.hwnd.0) else { return Ok(None) };
    let target = window.proc_addr;
    let mut lent = None;
    let mut fixed = None;
    let mut arg = |param: Param, ctx: &mut Ctx<'_, '_, User>| -> Result<Arg, End> {
        Ok(match param {
            Param::Value(value) => Arg::Value(value),
            Param::Msg(key) => {
                let width = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
                Arg::Block(key.message().to_bytes(width).to_vec())
            }
            Param::Pos(value) => {
                fixed = Some((value.bytes(), Fixed::Pos));
                Arg::Block(value.bytes())
            }
            Param::Placed { hwnd, after, flags } => {
                let value = moving::standing(ctx.dll(), hwnd, after, flags)?;
                fixed = Some((value.bytes(), Fixed::Pos));
                Arg::Block(value.bytes())
            }
            Param::Style(styles) => {
                let bytes: Vec<u8> = sake::guest::le_bytes(&styles);
                fixed = Some((bytes.clone(), Fixed::Style));
                Arg::Block(bytes)
            }
            Param::Repaint(hwnd) => {
                let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
                let paint = ctx.dll().paints.get(hwnd).ok_or(state("ウィンドウが無い"))?;
                match crate::grow::repaint(window, paint, ctx.dll().desktop.screen()) {
                    Repaint::Whole => Arg::Value(1),
                    Repaint::Part(region) => {
                        let handle = crate::needs::region_object(ctx, region)?;
                        lent = Some(Lent::Region(handle));
                        Arg::Value(handle.0)
                    }
                }
            }
            Param::Inactive(hwnd) => {
                Arg::Value(inactive_wparam(ctx.dll().iconics.minimized(hwnd)))
            }
            Param::MinMax(hwnd) => {
                let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
                let era = crate::frame::era(API, ctx.core())?;
                let insets = if ctx.dll().iconics.minimized(hwnd) { crate::frame::restored_insets(API, era, window)? } else { crate::frame::window_insets(API, era, window, ctx.dll().roles.of(hwnd))? };
                Arg::Block(crate::frame::min_max(ctx.dll().desktop.screen(), insets))
            }
            Param::CalcSize { hwnd, after, flags } => {
                let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
                let told = |rect| moving::told(ctx.dll(), window.family, rect);
                let rect = told(ctx.dll().placing.get(&hwnd).copied().ok_or(state("移す先の長方形が無い"))?)?;
                let calc = CalcSize { proposed: rect, window: told(window.window)?, client: told(window.client())? };
                let bytes = calc.bytes(WindowPos { hwnd, after, rect: position(rect), flags });
                Arg::Linked { bytes, pointer: CALC_POS, target: CALC_POS.saturating_add(4) }
            }
            Param::MenuInit(hwnd) => {
                let menu = ctx.dll().bars.handle(hwnd).ok_or(state("メニューの無いウィンドウ"))?;
                let flags = ctx.dll().menus.bar(menu).ok_or(state("ウィンドウのメニューが無い"))?.bar.flags();
                let handle = send_dc(ctx, hwnd)?;
                lent = Some(Lent::Dc(handle));
                Arg::Block(crate::menu::measure_message(ctx, hwnd, None, flags)?.bytes(handle).0)
            }
            Param::ParentDc { area, hole } => {
                let [area, hole] = [area, hole].map(|sides| {
                    let [left, top, right, bottom] = sides.map(i64::from);
                    sake_gdi32::surface::Area { left, top, right, bottom }
                });
                let handle = crate::needs::window_dc(ctx, send.hwnd, Some(Region::rect(area).without(hole)))?;
                lent = Some(Lent::Dc(handle));
                Arg::Value(handle.0)
            }
            Param::MenuDraw(hwnd) => {
                let handle = send_dc(ctx, hwnd)?;
                lent = Some(Lent::Dc(handle));
                Arg::Block(crate::menu::draw_menu_bytes(ctx, hwnd, handle)?)
            }
            Param::MenuItem { hwnd, position } => {
                let handle = send_dc(ctx, hwnd)?;
                lent = Some(Lent::Dc(handle));
                Arg::Block(crate::menu::draw_item_bytes(ctx, hwnd, position, handle)?)
            }
            Param::ControlDc { control, update } => {
                let handle = if let Check::Control { part, .. } = send.check { crate::control::paint::asked_dc(ctx, control, update, part)? } else { crate::control::paint::control_dc(ctx, control, update)? };
                lent = Some(Lent::Dc(handle));
                Arg::Value(handle.0)
            }
            Param::Reshaped { hwnd, after, flags, since } => {
                let value = moving::standing(ctx.dll(), hwnd, after, flags | moving::unchanged(ctx.dll(), hwnd, since)?)?;
                fixed = Some((value.bytes(), Fixed::Pos));
                Arg::Block(value.bytes())
            }
            Param::CustomDraw { button, dc, stage } => Arg::Block(crate::derived::paint::custom_draw(ctx.dll(), button, dc, stage)?),
            Param::Text { hwnd, room } => {
                fixed = Some((crate::derived::paint::answered_text(ctx, hwnd, room)?, Fixed::Text));
                Arg::Block(vec![0; sake::guest::host_len(room)])
            }
            Param::Item(note) => Arg::Block(crate::derived::list::note_bytes(ctx.dll(), note)?),
            Param::ListPrepaint(list) => {
                let update = ctx.dll().paints.get(list).map_or_default(|paint| Region::clone(&paint.update));
                let handle = crate::needs::window_dc(ctx, list, Some(update))?;
                lent = Some(Lent::Dc(handle));
                Arg::Block(crate::inherited::listview::prepaint_bytes(ctx.dll(), list, handle)?)
            }
            Param::Notice(notice) => crate::inherited::notice_arg(ctx.dll(), notice)?,
            Param::ListAsk { list, ask } => Arg::Block(crate::inherited::listview::ask_bytes(ctx.dll(), list, ask)?),
            Param::Measure { hwnd, position, flags, dc, last } => {
                if last {
                    lent = Some(Lent::Dc(dc));
                }
                let (bytes, after) = crate::menu::measure_message(ctx, hwnd, position, flags)?.bytes(dc);
                if let Some(after) = after {
                    fixed = Some((after, Fixed::Measure));
                }
                Arg::Block(bytes)
            }
            Param::Chosen(combo) => Arg::Block(crate::control::combo::chosen_text(ctx.dll_mut(), combo)?),
            Param::Region(region) => {
                lent = Some(Lent::Region(region));
                Arg::Value(region.0)
            }
            Param::UpdateDc => {
                let update = ctx.dll().paints.get(send.hwnd).map_or_default(|paint| Region::clone(&paint.update));
                let handle = crate::needs::window_dc(ctx, send.hwnd, Some(update))?;
                lent = Some(Lent::Dc(handle));
                Arg::Value(handle.0)
            }
            Param::Exposed(hwnd) => {
                let region = ctx.dll_mut().exposed.remove(&hwnd).ok_or(state("枠の描き直しの領域が無い"))?;
                // ウィンドウの長方形の全体なら領域を作らず 1 を渡す (Windows 実機 guest/drawbar.golden の bar)。
                if ctx.dll().window(hwnd.0).is_some_and(|window| region.areas() == [crate::grow::area(window.window)]) {
                    Arg::Value(1)
                } else {
                    let handle = crate::needs::region_object(ctx, region)?;
                    lent = Some(Lent::Region(handle));
                    Arg::Value(handle.0)
                }
            }
            Param::Dc => {
                let update = ctx.dll().paints.get(send.hwnd).map_or_default(|paint| Region::clone(&paint.update));
                let system = if update.is_empty() { None } else { Some(update) };
                let handle = crate::needs::window_dc(ctx, send.hwnd, system)?;
                lent = Some(Lent::Dc(handle));
                Arg::Value(handle.0)
            }
        })
    };
    let wparam = arg(send.wparam, ctx)?;
    let lparam = arg(send.lparam, ctx)?;
    let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    sequence.sent = Some(Sent { check: send.check, fixed, lent });
    let args = procedure_args(send.hwnd, send.message, wparam, lparam);
    Ok(Some(Reply::Call(Callback { target, args, then: UserThen::Sequence.then() })))
}

/// 像を comctl32 に描かせる。DC は戻ったら返す。
///
/// # 契約
/// - 拒む: DC を作れないか、comctl32 に入口が無いか、送っている列が無ければ `End`
/// - 後: ImageList_Draw を ILD_TRANSPARENT (選んだ項目は ILD_SELECTED も) で呼ぶ @test(sake::guests listshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn picture(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, picture: Picture) -> Result<Reply, End> {
    let Picture { window, images, index, x, y, selected } = picture;
    let clip = update_or_whole(ctx, window)?;
    let handle = crate::needs::window_dc(ctx, window, Some(clip))?;
    let target = crate::needs::api_gate(ctx, Dll::Comctl32, "ImageList_Draw")?;
    let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    sequence.sent = Some(Sent { check: Check::Nothing, fixed: None, lent: Some(Lent::Dc(handle)) });
    let style = if selected { TRANSPARENT | SELECTED } else { TRANSPARENT };
    let words = [images, index, handle.0, x.cast_unsigned(), y.cast_unsigned(), style];
    let args = words.into_iter().map(Arg::Value).collect();
    Ok(Reply::Call(Callback { target, args, then: UserThen::Sequence.then() }))
}

/// `window` の描ける所を切り抜く領域: 更新の領域があればそれ、無ければウィンドウの全体。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 上の通り @test(sake::guests listshow::the_default_host_matches_windows)
pub(crate) fn update_or_whole(ctx: &Ctx<'_, '_, User>, window: Hwnd) -> Result<Region, End> {
    let update = ctx.dll().paints.get(window).map_or_default(|paint| Region::clone(&paint.update));
    Ok(if update.is_empty() { Region::rect(super::window_bounds(ctx, window)?) } else { update })
}

/// 消去を求められていれば (`erase`)、`hwnd` へ WM_ERASEBKGND を送る段。
///
/// # 契約
/// - 後: 上の通り @test(sake::guests listrepaint::the_default_host_matches_windows)
pub(crate) fn erasing(hwnd: Hwnd, erase: bool) -> Vec<super::Step> {
    let send = Send { hwnd, message: crate::defproc::WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) };
    if erase { vec![super::Step::Send(send)] } else { Vec::new() }
}

/// ILD_TRANSPARENT。
const TRANSPARENT: u32 = 1;
/// ILD_SELECTED。
const SELECTED: u32 = 4;
