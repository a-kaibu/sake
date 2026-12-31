//! 見える親の中の見える子を、左上か大きさの片方だけ替える段 (Windows 実機 guest/movetree.golden・childseen.golden・minimize.golden)。
//!
//! WM_WINDOWPOSCHANGING (と、大きさが変われば WM_NCCALCSIZE) の後、親を WM_ERASEBKGND で消して描き直しを求め、
//! WM_WINDOWPOSCHANGED を送る。WS_CLIPCHILDREN の親の中で広げた子は、親の後に子の枠と中も消す。他の子は広がった所を
//! 次の WM_PAINT で描く。縮めた子と、大きさを変えずに動かした子は描かない。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake_gdi32::regions::{Mode, combine_scanline};
use crate::exposure;
use crate::grow::area;
use crate::input::api::WM_NCPAINT;
use crate::seq::{Check, Effect, Param, Send, Step};
use crate::{Hwnd, Rect, User};

/// 大きさを変えずに `old` から動かす子の段。`changed` は WM_WINDOWPOSCHANGED の段。
///
/// # 契約
/// - 拒む: 親が無ければ内部の不変条件の違反
/// - 後: 子を運び、親が最小化していなければ親を消し、前の長方形が親のクライアントの外だった子は枠と中も消してから `changed` を送る @test(sake::guests movetree::the_default_host_matches_windows) @test(sake::guests minimize::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, (Hwnd, Hwnd), Rect, Step) -> Result<Vec<Step>, End>)]
pub(crate) fn slid(user: &User, (hwnd, parent): (Hwnd, Hwnd), old: Rect, changed: Step) -> Result<Vec<Step>, End> {
    let mut steps = vec![Step::Effect(Effect::Slide(hwnd))];
    let shows = !user.iconics.minimized(parent);
    if shows {
        steps.extend([Step::Effect(Effect::Slid { hwnd, old }), super::super::erase(parent)]);
        if exposure::outside(user, parent, old)? {
            let frame = Send { hwnd, message: WM_NCPAINT, wparam: Param::Value(1), lparam: Param::Value(0), check: Check::FramePainted(hwnd) };
            steps.extend([Step::Effect(Effect::Framed(hwnd)), Step::Send(frame), super::super::erase(hwnd)]);
        }
    }
    steps.push(changed);
    if shows {
        steps.push(Step::Effect(Effect::Present(hwnd)));
    }
    Ok(steps)
}

/// 左上を変えずに大きさを `old` から `new` にする子の段。`around` は WM_NCCALCSIZE と WM_WINDOWPOSCHANGED の段。
///
/// # 契約
/// - 拒む: 親が無ければ内部の不変条件の違反
/// - 後: `around` の間で、親が最小化していなければ変わった所の描き直しを求めて親を消し、WS_CLIPCHILDREN の親の中で広がった子は
///   広がった所の枠と中も消す @test(sake::guests movetree::the_default_host_matches_windows) @test(sake::guests childseen::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hwnd), (Rect, Rect), [Step; 2]) -> Result<Vec<Step>, End>)]
pub(crate) fn resized(ctx: &mut Ctx<'_, '_, User>, (hwnd, parent): (Hwnd, Hwnd), (old, new): (Rect, Rect), around: [Step; 2]) -> Result<Vec<Step>, End> {
    let [calculate, changed] = around;
    let shows = !ctx.dll().iconics.minimized(parent);
    let mut steps = vec![calculate, Step::Effect(Effect::Resized { hwnd, old })];
    if shows {
        steps.push(super::super::erase(parent));
        let grown = combine_scanline(&[area(new)], &[area(old)], Mode::Diff);
        if super::super::clips_children(ctx.dll(), parent) && !grown.is_empty() {
            // 列の WM_NCPAINT が読む枠の領域は、広がった所。
            ctx.dll_mut().exposed.insert(hwnd, grown);
            let mut painted = crate::reshape::repaint(hwnd, false);
            painted.insert(1, Step::Effect(Effect::Framed(hwnd)));
            steps.extend(painted);
        }
    }
    steps.push(changed);
    if shows {
        steps.push(Step::Effect(Effect::Present(hwnd)));
    }
    Ok(steps)
}
