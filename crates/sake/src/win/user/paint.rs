//! 描画の関数: GetDC・ReleaseDC・BeginPaint・EndPaint・InvalidateRect・UpdateWindow と、描いた
//! ウィンドウの面をホストへ見せること。

use std::collections::BTreeMap;

use super::defproc::WM_ERASEBKGND;
use super::retrieve::WM_PAINT;
use super::seq::{self, Check, Done, Param, Send, Step};
use super::{Hwnd, Rect, Window};
use crate::end::End;
use crate::guest::Va;
use crate::host::{Frame, Output};
use crate::win::api::{At, TRUE, unsupported};
use crate::win::gdi::Hgdi;
use crate::win::gdi::surface::{Area, Region};
use crate::win::{Env, Reply, Windows, access_violation, state};

/// ウィンドウの DC の出どころ (返す関数が違う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DcKind {
    /// GetDC (ReleaseDC で返す)。
    Get,
    /// BeginPaint (EndPaint で返す)。
    Paint,
}

/// 渡したウィンドウの DC。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowDc {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 出どころ。
    pub kind: DcKind,
}

/// 渡したウィンドウの DC の表。
pub type Dcs = BTreeMap<Hgdi, WindowDc>;

/// 描いたウィンドウの面をホストへ見せる (前に見せてから描いていなければ何もしない)。
pub fn present(win: &mut Windows, env: &mut Env<'_>, hwnd: Hwnd) {
    let Some(window) = win.user.windows.get_mut(&hwnd) else { return };
    if !window.drawn {
        return;
    }
    window.drawn = false;
    if let Some(frame) = frame(window, hwnd, env) {
        env.outputs.push(Output::Frame(frame));
    }
}

/// ウィンドウの面の画面。大きさが無ければ `None`。
fn frame(window: &Window, hwnd: Hwnd, env: &Env<'_>) -> Option<Frame> {
    let layout = window.layout()?;
    let mut pixels = window.surface.clone();
    pixels.resize(crate::guest::host_len(layout.bytes()), 0);
    Some(Frame { window: hwnd.0, left: window.client.left, top: window.client.top, width: layout.width(), height: layout.height(), at: env.kernel.now(), pixels })
}

pub(super) fn get_dc(win: &mut Windows, _: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "GetDC";
    if hwnd == 0 {
        return Err(unsupported(API, "画面の DC (hWnd が NULL)"));
    }
    let window = win.user.window(hwnd).ok_or(unsupported(API, "無いウィンドウ"))?;
    if window.thread != at.thread {
        return Err(unsupported(API, "別のスレッドのウィンドウ"));
    }
    let bounds = super::seq::window_bounds(win, Hwnd(hwnd))?;
    let dc = win.gdi.window_dc(Hwnd(hwnd), Region::rect(bounds)).ok_or(End::Limit(kome::Resource::Objects))?;
    win.user.dcs.insert(dc, WindowDc { hwnd: Hwnd(hwnd), kind: DcKind::Get });
    Ok(Reply::Return(dc.0))
}

pub(super) fn release_dc(win: &mut Windows, env: &mut Env<'_>, _: At, [hwnd, dc]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "ReleaseDC";
    match win.user.dcs.get(&Hgdi(dc)).copied() {
        Some(WindowDc { hwnd: owner, kind: DcKind::Get }) if owner.0 == hwnd => {}
        Some(WindowDc { kind: DcKind::Paint, .. }) => return Err(unsupported(API, "BeginPaint の DC")),
        Some(WindowDc { kind: DcKind::Get, .. }) => return Err(unsupported(API, "別のウィンドウの DC")),
        None => return Err(unsupported(API, "GetDC で得ていない DC")),
    }
    win.user.dcs.remove(&Hgdi(dc));
    win.gdi.remove(Hgdi(dc)).ok_or(state("ウィンドウの DC が無い"))?;
    present(win, env, Hwnd(hwnd));
    Ok(Reply::Return(TRUE))
}

/// PAINTSTRUCT の、sake が書く部分の長さ (hdc・fErase・rcPaint・fRestore・fIncUpdate)。
const PAINTSTRUCT_HEAD: usize = 32;

/// 途中の BeginPaint: WM_ERASEBKGND を送った後に PAINTSTRUCT を書く。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Painting {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 渡す DC。
    pub dc: Hgdi,
    /// PAINTSTRUCT のアドレス。
    pub out: u32,
    /// rcPaint (更新の領域を囲む矩形。空なら 0)。
    pub rect: Rect,
    /// 呼んだ命令の位置 (書けない PAINTSTRUCT の例外)。
    pub eip: u32,
}

/// 呼んだスレッドのウィンドウ。
fn own(win: &Windows, at: At, api: &'static str, hwnd: u32) -> Result<(), End> {
    let window = win.user.window(hwnd).ok_or(unsupported(api, "無いウィンドウ"))?;
    if window.thread != at.thread {
        return Err(unsupported(api, "別のスレッドのウィンドウ"));
    }
    Ok(())
}

pub(super) fn begin_paint(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "BeginPaint";
    own(win, at, API, hwnd)?;
    let handle = Hwnd(hwnd);
    let window = win.user.windows.get_mut(&handle).ok_or(state("ウィンドウが無い"))?;
    // 更新の領域は BeginPaint で空になり、DC はその領域だけへ描く (Windows 実機: 離れた二つの
    // 矩形の間は描かれない)。
    let update = core::mem::take(&mut window.update);
    let erase = window.erase;
    let rect = update.bounds().map_or(Rect::default(), |area| {
        let side = |value: i64| i32::try_from(value).unwrap_or(0);
        Rect { left: side(area.left), top: side(area.top), right: side(area.right), bottom: side(area.bottom) }
    });
    let dc = win.gdi.window_dc(handle, update).ok_or(End::Limit(kome::Resource::Objects))?;
    win.user.dcs.insert(dc, WindowDc { hwnd: handle, kind: DcKind::Paint });
    let painting = Painting { hwnd: handle, dc, out, rect, eip: at.eip };
    let mut steps = Vec::new();
    if erase {
        steps.push(Step::Send(Send { hwnd: handle, message: WM_ERASEBKGND, wparam: Param::Value(dc.0), lparam: Param::Value(0), check: Check::Erase(handle) }));
    }
    seq::run(win, env, at.thread, steps, Done::BeginPaint(painting))
}

/// BeginPaint の終わり: PAINTSTRUCT を書いて DC を返す。
pub(super) fn begin_paint_done(win: &mut Windows, env: &mut Env<'_>, painting: Painting) -> Result<Reply, End> {
    let unerased = win.user.window(painting.hwnd.0).is_some_and(|window| window.unerased);
    let mut bytes = Vec::with_capacity(PAINTSTRUCT_HEAD);
    bytes.extend_from_slice(&painting.dc.0.to_le_bytes());
    bytes.extend_from_slice(&u32::from(unerased).to_le_bytes());
    bytes.extend_from_slice(&painting.rect.bytes());
    bytes.extend_from_slice(&[0; 8]);
    if let Err(fault) = env.mem(win.process, |mem| mem.write(Va::new(painting.out), &bytes))? {
        return Ok(Reply::Raise(access_violation(painting.eip, fault)));
    }
    Ok(Reply::Return(painting.dc.0))
}

pub(super) fn end_paint(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, paint]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "EndPaint";
    own(win, at, API, hwnd)?;
    let mut head = [0u8; 4];
    if let Err(fault) = env.mem(win.process, |mem| mem.read(Va::new(paint), &mut head))? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let dc = Hgdi(u32::from_le_bytes(head));
    match win.user.dcs.get(&dc).copied() {
        Some(WindowDc { hwnd: owner, kind: DcKind::Paint }) if owner.0 == hwnd => {}
        Some(WindowDc { kind: DcKind::Get, .. }) => return Err(unsupported(API, "GetDC の DC")),
        Some(WindowDc { kind: DcKind::Paint, .. }) => return Err(unsupported(API, "別のウィンドウの BeginPaint の DC")),
        None => return Err(unsupported(API, "BeginPaint で得ていない DC")),
    }
    win.user.dcs.remove(&dc);
    win.gdi.remove(dc).ok_or(state("ウィンドウの DC が無い"))?;
    present(win, env, Hwnd(hwnd));
    Ok(Reply::Return(TRUE))
}

pub(super) fn invalidate_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, rect, erase]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "InvalidateRect";
    if hwnd == 0 {
        return Err(unsupported(API, "全てのウィンドウ (hWnd が NULL)"));
    }
    own(win, at, API, hwnd)?;
    let bounds = super::seq::window_bounds(win, Hwnd(hwnd))?;
    let area = if rect == 0 {
        bounds
    } else {
        let mut bytes = [0u8; 16];
        if let Err(fault) = env.mem(win.process, |mem| mem.read(Va::new(rect), &mut bytes))? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
        let given = Rect::from_bytes(bytes);
        Area { left: i64::from(given.left), top: i64::from(given.top), right: i64::from(given.right), bottom: i64::from(given.bottom) }.intersect(bounds)
    };
    let window = win.user.windows.get_mut(&Hwnd(hwnd)).ok_or(state("ウィンドウが無い"))?;
    if !window.visible {
        return Err(unsupported(API, "隠れたウィンドウ"));
    }
    window.update.add(area);
    if erase != 0 && !area.is_empty() {
        window.erase = true;
    }
    Ok(Reply::Return(TRUE))
}

pub(super) fn update_window(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "UpdateWindow";
    own(win, at, API, hwnd)?;
    let window = win.user.window(hwnd).ok_or(state("ウィンドウが無い"))?;
    if !window.visible || window.update.is_empty() {
        return Ok(Reply::Return(TRUE));
    }
    // 更新の領域があれば WM_PAINT を直に送り、TRUE を返す (Windows 実機)。
    let send = Send { hwnd: Hwnd(hwnd), message: WM_PAINT, wparam: Param::Value(0), lparam: Param::Value(0), check: Check::Nothing };
    seq::run(win, env, at.thread, vec![Step::Send(send)], Done::Value(TRUE))
}
