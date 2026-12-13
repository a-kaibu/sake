//! 描画の関数: GetDC・ReleaseDC・BeginPaint・EndPaint・InvalidateRect・UpdateWindow と、描いた
//! ウィンドウの面をホストへ見せること。

use super::api::window_or_fail;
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
    /// CS_OWNDC のクラスのウィンドウが持つ DC (GetDC と BeginPaint が同じ DC を返し、ReleaseDC と
    /// EndPaint は消さない。選んだものと原点は残る)。
    Own,
}

/// CS_OWNDC。
pub const CS_OWNDC: u32 = 0x0020;

/// ウィンドウ `hwnd` が CS_OWNDC のクラスなら、その DC を、描ける範囲を `system` にして返す (初めてなら
/// 作る)。CS_OWNDC でなければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC を作れなければ `Limit(Objects)`
/// - 後: CS_OWNDC のクラスのウィンドウなら、描ける範囲を `system` にしたそのウィンドウの DC (選んだものと原点は前のまま)。他は `None` @test(sake::owndc owndc::the_default_host_matches_windows)
/// - 変える: win
/// - 失敗: 変えうる win — DC を作った後で、その状態が無いと分かる
fn own_dc(win: &mut Windows, hwnd: Hwnd, system: Region) -> Result<Option<Hgdi>, End> {
    let window = win.user.windows.get(&hwnd).ok_or(state("ウィンドウが無い"))?;
    let style = win.user.classes.get(&window.atom).map_or(0, |class| class.style);
    if style & CS_OWNDC == 0 {
        return Ok(None);
    }
    let found = win.user.dcs.iter().find(|(_, dc)| dc.hwnd == hwnd && dc.kind == DcKind::Own).map(|(handle, _)| *handle);
    let handle = match found {
        Some(handle) => handle,
        None => {
            let dc = win.gdi.window_dc(hwnd, Region::default()).ok_or(End::Limit(kome::Resource::Objects))?;
            win.user.dcs.insert(dc, WindowDc { hwnd, kind: DcKind::Own });
            dc
        }
    };
    let dc = win.gdi.dc_state_mut(handle).ok_or(state("ウィンドウの DC が無い"))?;
    dc.system = Some(system);
    Ok(Some(handle))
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
///
/// # 契約
/// - 前: なし
/// - 後: 前に見せてから描いていれば、ウィンドウの面の画面をホストへの出力に足し、描いた印を消す。描いていなければ何もしない @test(the_gui_scenario_matches_windows)
/// - 変える: env, win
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
///
/// # 契約
/// - 前: なし
/// - 拒む: 面の大きさが無ければ `None`
/// - 後: クライアントの位置と大きさ、今の時刻、大きさに合わせた画素のウィンドウの画面
fn frame(window: &Window, hwnd: Hwnd, env: &Env<'_>) -> Option<Frame> {
    let layout = window.layout()?;
    let mut pixels = window.surface.clone();
    pixels.resize(crate::guest::host_len(layout.bytes()), 0);
    Some(Frame { window: hwnd.0, left: window.client.left, top: window.client.top, width: layout.width(), height: layout.height(), at: env.kernel.now(), pixels })
}

/// # 契約
/// - 前: なし
/// - 拒む: 別のスレッドのウィンドウなら `End`。DC を作れなければ `Limit(Objects)`
/// - 後: hWnd が NULL なら画面の DC を作って返す。他はクライアントの全体へ描くウィンドウの DC を作って覚え、返す。CS_OWNDC のクラスならウィンドウの持つ DC を返す @test(sake::screen screen::the_default_host_matches_windows) @test(sake::owndc owndc::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 最後のエラーか、ウィンドウの持つ DC を作った後で、その状態が無いと分かる
pub(super) fn get_dc(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "GetDC";
    if hwnd == 0 {
        return Ok(Reply::Return(win.gdi.screen_dc().ok_or(End::Limit(kome::Resource::Objects))?.0));
    }
    let window = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return Err(unsupported(API, "別のスレッドのウィンドウ"));
    }
    let bounds = super::seq::window_bounds(win, Hwnd(hwnd))?;
    if let Some(own) = own_dc(win, Hwnd(hwnd), Region::rect(bounds))? {
        return Ok(Reply::Return(own.0));
    }
    let dc = win.gdi.window_dc(Hwnd(hwnd), Region::rect(bounds)).ok_or(End::Limit(kome::Resource::Objects))?;
    win.user.dcs.insert(dc, WindowDc { hwnd: Hwnd(hwnd), kind: DcKind::Get });
    Ok(Reply::Return(dc.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: GetDC で得ていない、BeginPaint の、または別のウィンドウの DC なら `End`
/// - 後: 画面の DC (hWnd が NULL) なら消して TRUE。他は DC を消し、描いた面をホストへ見せて TRUE。ウィンドウの持つ DC は消さない @test(sake::screen screen::the_default_host_matches_windows) @test(sake::owndc owndc::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる win — DC の覚えを消した後で、DC そのものが無いと分かる
pub(super) fn release_dc(win: &mut Windows, env: &mut Env<'_>, _: At, [hwnd, dc]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "ReleaseDC";
    if hwnd == 0 && win.gdi.is_screen(Hgdi(dc)) {
        win.gdi.remove(Hgdi(dc));
        return Ok(Reply::Return(TRUE));
    }
    match win.user.dcs.get(&Hgdi(dc)).copied() {
        Some(WindowDc { hwnd: owner, kind: DcKind::Get }) if owner.0 == hwnd => {}
        Some(WindowDc { hwnd: owner, kind: DcKind::Own }) if owner.0 == hwnd => {
            present(win, env, Hwnd(hwnd));
            return Ok(Reply::Return(TRUE));
        }
        Some(WindowDc { kind: DcKind::Paint, .. }) => return Err(unsupported(API, "BeginPaint の DC")),
        Some(WindowDc { kind: DcKind::Get | DcKind::Own, .. }) => return Err(unsupported(API, "別のウィンドウの DC")),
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
///
/// # 契約
/// - 前: なし
/// - 拒む: 無いウィンドウか、別のスレッドのウィンドウなら `End`
/// - 後: 呼んだスレッドのウィンドウである
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn own(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, hwnd: u32, value: u32) -> Result<Result<(), Reply>, End> {
    // 実機は無いウィンドウを ERROR_INVALID_WINDOW_HANDLE とする (membad プローブのウィンドウ族)。
    let window = match super::api::window_or_fail(win, env, at, hwnd, value)? {
        Ok(window) => window,
        Err(reply) => return Ok(Err(reply)),
    };
    if window.thread != at.thread {
        return Err(unsupported(api, "別のスレッドのウィンドウ"));
    }
    Ok(Ok(()))
}

/// # 契約
/// - 前: なし
/// - 拒む: 呼んだスレッドのウィンドウでなければ `End`。DC を作れなければ `Limit(Objects)`
/// - 後: 更新の領域を空にしてその領域だけへ描く DC を作り、消去を求められていれば WM_ERASEBKGND を送ってから PAINTSTRUCT を書く列を始める
/// - 変える: env, win
/// - 失敗: 変えうる win — 更新の領域を取り出した後で DC を作れずに止まる
/// - 順序: WM_ERASEBKGND を送り終えてから PAINTSTRUCT を書く
pub(super) fn begin_paint(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "BeginPaint";
    if let Err(reply) = own(win, env, at, API, hwnd, 0)? {
        return Ok(reply);
    }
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
    let dc = match own_dc(win, handle, update.clone())? {
        Some(own) => own,
        None => {
            let dc = win.gdi.window_dc(handle, update).ok_or(End::Limit(kome::Resource::Objects))?;
            win.user.dcs.insert(dc, WindowDc { hwnd: handle, kind: DcKind::Paint });
            dc
        }
    };
    let painting = Painting { hwnd: handle, dc, out, rect, eip: at.eip };
    let mut steps = Vec::new();
    if erase {
        steps.push(Step::Send(Send { hwnd: handle, message: WM_ERASEBKGND, wparam: Param::Value(dc.0), lparam: Param::Value(0), check: Check::Erase(handle) }));
    }
    seq::run(win, env, at.thread, steps, Done::BeginPaint(painting))
}

/// BeginPaint の終わり: PAINTSTRUCT を書いて DC を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: PAINTSTRUCT の先頭 (DC、消していない印、更新の矩形) を書いて DC を返す。書けなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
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

/// # 契約
/// - 前: なし
/// - 拒む: 呼んだスレッドのウィンドウでない、または BeginPaint で得たそのウィンドウの DC でなければ `End`
/// - 後: PAINTSTRUCT の DC を消し、描いた面をホストへ見せて TRUE。ウィンドウの持つ DC は消さずに描ける範囲をクライアントの全体へ戻す。読めなければ access violation @test(sake::owndc owndc::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — DC の覚えを消した後で、DC そのものが無いと分かる
pub(super) fn end_paint(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, paint]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "EndPaint";
    if let Err(reply) = own(win, env, at, API, hwnd, 0)? {
        return Ok(reply);
    }
    let mut head = [0u8; 4];
    if let Err(fault) = env.mem(win.process, |mem| mem.read(Va::new(paint), &mut head))? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let dc = Hgdi(u32::from_le_bytes(head));
    match win.user.dcs.get(&dc).copied() {
        Some(WindowDc { hwnd: owner, kind: DcKind::Paint }) if owner.0 == hwnd => {}
        Some(WindowDc { hwnd: owner, kind: DcKind::Own }) if owner.0 == hwnd => {
            let bounds = super::seq::window_bounds(win, Hwnd(hwnd))?;
            win.gdi.dc_state_mut(dc).ok_or(state("ウィンドウの DC が無い"))?.system = Some(Region::rect(bounds));
            present(win, env, Hwnd(hwnd));
            return Ok(Reply::Return(TRUE));
        }
        Some(WindowDc { kind: DcKind::Get, .. }) => return Err(unsupported(API, "GetDC の DC")),
        Some(WindowDc { kind: DcKind::Paint | DcKind::Own, .. }) => return Err(unsupported(API, "別のウィンドウの BeginPaint の DC")),
        None => return Err(unsupported(API, "BeginPaint で得ていない DC")),
    }
    win.user.dcs.remove(&dc);
    win.gdi.remove(dc).ok_or(state("ウィンドウの DC が無い"))?;
    present(win, env, Hwnd(hwnd));
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 全てのウィンドウ、呼んだスレッドのでない、または隠れたウィンドウなら `End`
/// - 後: 矩形 (0 ならクライアントの全体) をクライアントに切り詰めて更新の領域に足し、`erase` で空でなければ消去を求める。矩形を読めなければ access violation
/// - 変える: env, win
/// - 失敗: 変えうる env — 矩形を読むために借りた後で止まる。ゲストの状態は変えない
pub(super) fn invalidate_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, rect, erase]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "InvalidateRect";
    if hwnd == 0 {
        return Err(unsupported(API, "全てのウィンドウ (hWnd が NULL)"));
    }
    if let Err(reply) = own(win, env, at, API, hwnd, 1)? {
        return Ok(reply);
    }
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

/// # 契約
/// - 前: なし
/// - 拒む: 呼んだスレッドのウィンドウでなければ `End`
/// - 後: 見えていて更新の領域があれば WM_PAINT を直に送ってから TRUE、なければそのまま TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env, win — WM_PAINT を送る列を積んだ後で止まる
pub(super) fn update_window(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "UpdateWindow";
    if let Err(reply) = own(win, env, at, API, hwnd, 0)? {
        return Ok(reply);
    }
    let window = win.user.window(hwnd).ok_or(state("ウィンドウが無い"))?;
    if !window.visible || window.update.is_empty() {
        return Ok(Reply::Return(TRUE));
    }
    // 更新の領域があれば WM_PAINT を直に送り、TRUE を返す (Windows 実機)。
    let send = Send { hwnd: Hwnd(hwnd), message: WM_PAINT, wparam: Param::Value(0), lparam: Param::Value(0), check: Check::Nothing };
    seq::run(win, env, at.thread, vec![Step::Send(send)], Done::Value(TRUE))
}
