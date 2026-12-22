//! 描画の関数: GetDC・ReleaseDC・BeginPaint・EndPaint・InvalidateRect・UpdateWindow と、描いた
//! ウィンドウの面をホストへ見せること。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use super::defproc::WM_ERASEBKGND;
use super::msg::Dispatcher;
use super::retrieve::WM_PAINT;
use super::seq::{self, Check, Done, Param, Send, Step};
use super::{Hwnd, Rect, Window};
use crate::end::End;
use crate::guest::Va;
use crate::host::{Frame, Output};
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::callback::{Arg, Then};
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::display::Release;
use crate::win::error::WinError;
use crate::win::gdi32::surface::{Area, Region};
use crate::win::{Env, Reply, access_violation, state};

#[cfg(kani)]
mod proofs;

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
    /// CS_CLASSDC のクラス (アトム) のウィンドウが分け合う一つの DC (GetDC と BeginPaint は同じ DC の描く先をそのウィンドウへ
    /// 移して返し、ReleaseDC と EndPaint は何も変えず、ウィンドウを壊しても残る。Windows 実機 guest/classdc.golden)。
    Class(u16),
}

impl DcKind {
    /// 様式 `style` のクラス `atom` のウィンドウが、消さずに使い続ける DC の種類。
    ///
    /// # 契約
    /// - 拒む: CS_OWNDC も CS_CLASSDC も無いか、両方あれば (登録が拒む) `None`
    /// - 後: CS_OWNDC だけなら `Own`、CS_CLASSDC だけなら `Class(atom)` @kani(user_kept_dc_kind)
    ///
    /// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
    #[flux_rs::spec(fn(u32, u16) -> Option<DcKind>)]
    pub(in crate::win::user32) const fn kept(style: u32, atom: u16) -> Option<DcKind> {
        match (style & CS_OWNDC != 0, style & CS_CLASSDC != 0) {
            (true, false) => Some(DcKind::Own),
            (false, true) => Some(DcKind::Class(atom)),
            (false, false) | (true, true) => None,
        }
    }
}

/// CS_CLASSDC。
pub(super) const CS_CLASSDC: u32 = 0x0040;
/// CS_OWNDC。
pub const CS_OWNDC: u32 = 0x0020;

/// ウィンドウ `hwnd` のクラスの、使い続ける DC の種類 ([`DcKind::kept`])。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、クラスが CS_OWNDC でも CS_CLASSDC でもなければ `None`
/// - 後: 自分の DC かクラスの DC @test(sake::guests owndc::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
fn kept_kind(user: &User, hwnd: Hwnd) -> Option<DcKind> {
    let window = user.windows.get(&hwnd)?;
    DcKind::kept(user.local.classes.get(&window.atom)?.style, window.atom)
}

/// ウィンドウ `hwnd` のクラスが CS_OWNDC か CS_CLASSDC なら、使い続ける DC の描く先をそのウィンドウにし、描ける範囲を `system`
/// (`None` ならそのときどきのクライアントの全体) にして返す (初めてなら作る)。どちらでもなければ `None`。
///
/// # 契約
/// - 拒む: 様式の書き換えで隠して置き直していない、どちらでもないクラスのウィンドウ (前の DC と描ける範囲が分かれる) なら `Unsupported`。DC を作れなければ `Limit(Objects)`
/// - 後: 使い続ける DC のあるクラスのウィンドウなら、描く先がそのウィンドウで描ける範囲が `system` の DC (選んだものと原点は前のまま)。CS_CLASSDC の DC が別のウィンドウを指していれば、先にそのウィンドウの描いた面を見せる。様式の書き換えで隠したウィンドウの DC の描ける範囲は空になる。他は `None` @test(sake::guests owndc::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で、その状態が無いと分かる
fn kept_dc(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, system: Option<Region>) -> Result<Option<Hgdi>, End> {
    let kind = kept_kind(ctx.dll(), hwnd);
    if kind.is_none() && ctx.dll().style_hidden.drawable(hwnd) {
        return Err(unsupported(api, User32Case::DcAfterStyleHide));
    }
    ctx.dll_mut().style_hidden.settle(hwnd);
    let Some(kind) = kind else { return Ok(None) };
    let Some((handle, before)) = ctx.dll().dcs.kept(kind, hwnd) else {
        let dc = super::needs::window_dc(ctx, hwnd, system)?;
        ctx.dll_mut().dcs.give(dc, WindowDc { hwnd, kind });
        return Ok(Some(dc));
    };
    if before != hwnd {
        let (user, _, env) = ctx.parts();
        present(user, env, before);
        user.dcs.give(handle, WindowDc { hwnd, kind });
    }
    super::needs::aim_dc(ctx, handle, hwnd, system)?;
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

/// 渡したウィンドウの DC の表。返した DC は [`Dcs::release`] だけが外し、最後に返したものを覚える。
#[derive(Debug, Default)]
pub struct Dcs {
    /// まだ返していない DC。
    given: BTreeMap<Hgdi, WindowDc>,
    /// 最後に返した DC と、そのウィンドウ (Windows は返した DC を次に渡すまで取っておくので、返した後の DC を NULL や
    /// 知らない値と区別する。guest/endstray.golden の twice・got)。
    released: Option<(Hgdi, Hwnd)>,
}

impl Dcs {
    /// まだ返していない DC。
    ///
    /// # 契約
    /// - 拒む: 渡していないか、もう返した `dc` は `None`
    /// - 後: 渡して返していない `dc` のウィンドウと出どころ @test(sake::guests endstray::the_default_host_matches_windows)
    #[must_use]
    pub fn get(&self, dc: Hgdi) -> Option<WindowDc> {
        self.given.get(&dc).copied()
    }

    /// ウィンドウ `hwnd` へ渡したままの DC があるか。
    ///
    /// # 契約
    /// - 後: 渡して返していない `hwnd` の DC があれば真 @test(a_resized_form_keeps_its_pixels)
    pub(super) fn any_of(&self, hwnd: Hwnd) -> bool {
        self.given.values().any(|dc| dc.hwnd == hwnd)
    }

    /// 渡した DC を覚える。
    ///
    /// # 契約
    /// - 後: `dc` は `window` の DC @test(sake::guests endstray::the_default_host_matches_windows)
    /// - 変える: self.given
    pub fn give(&mut self, dc: Hgdi, window: WindowDc) {
        self.given.insert(dc, window);
    }

    /// 種類 `kind` の使い続ける DC と、その描く先のウィンドウ。
    ///
    /// # 契約
    /// - 拒む: まだ渡していなければ `None`
    /// - 後: クラスの分け合う DC は描く先に依らず、ウィンドウの持つ DC は `hwnd` のもの @test(sake::guests classdc::the_default_host_matches_windows) @test(sake::guests owndc::the_default_host_matches_windows)
    fn kept(&self, kind: DcKind, hwnd: Hwnd) -> Option<(Hgdi, Hwnd)> {
        let shared = matches!(kind, DcKind::Class(_));
        self.given.iter().find(|(_, dc)| dc.kind == kind && (shared || dc.hwnd == hwnd)).map(|(handle, dc)| (*handle, dc.hwnd))
    }

    /// クラス `atom` の分け合う DC を渡しているか。
    ///
    /// # 契約
    /// - 後: 渡していれば真 @test(sake::guests classdc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: アトムはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u16) -> bool)]
    #[must_use]
    pub fn shares(&self, atom: u16) -> bool {
        self.given.values().any(|dc| dc.kind == DcKind::Class(atom))
    }

    /// 返していない DC のどれかがウィンドウ `hwnd` を指すか。
    ///
    /// # 契約
    /// - 後: 指していれば真 @test(sake::guests classdc::the_default_host_matches_windows)
    #[must_use]
    pub fn aims_at(&self, hwnd: Hwnd) -> bool {
        self.given.values().any(|dc| dc.hwnd == hwnd)
    }

    /// DC を返す。
    ///
    /// # 契約
    /// - 後: `dc` は渡した DC でなく、渡していたなら最後に返した DC である
    /// - 変える: self.given, self.released
    fn release(&mut self, dc: Hgdi) {
        if let Some(window) = self.given.remove(&dc) {
            self.released = Some((dc, window.hwnd));
        }
    }

    /// `dc` がウィンドウ `hwnd` の、最後に返した DC か。
    ///
    /// # 契約
    /// - 後: 最後に返したのがウィンドウ `hwnd` の `dc` なら真
    fn released(&self, dc: Hgdi, hwnd: Hwnd) -> bool {
        self.released == Some((dc, hwnd))
    }

    /// 壊したウィンドウ `hwnd` の DC を忘れる。クラスの分け合う DC は残る (Windows 実機 guest/classdc.golden)。
    ///
    /// # 契約
    /// - 後: `hwnd` の、クラスの分け合う DC の他の DC は無い @test(the_gui_scenario_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
    /// - 変える: self.given, self.released
    pub fn forget(&mut self, hwnd: Hwnd) {
        self.given.retain(|_, dc| dc.hwnd != hwnd || matches!(dc.kind, DcKind::Class(_)));
        if self.released.is_some_and(|(_, released)| released == hwnd) {
            self.released = None;
        }
    }
}

/// 描いたウィンドウの面をホストへ見せる (前に見せてから描いていなければ何もしない)。子はいちばん上の親の面を見せる。
///
/// # 契約
/// - 後: 前に見せてから描いていれば、ウィンドウの面の画面をホストへの出力に足し (様式の書き換えで隠したウィンドウなら足さず)、描いた印を消す。描いていなければ何もしない @test(the_gui_scenario_matches_windows)
/// - 変える: env, user
pub fn present(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd) {
    let now = env.kernel.now();
    let Some(hwnd) = user.root(hwnd) else { return };
    let Some(pixels) = user.take_drawn(hwnd) else { return };
    if let Some(frame) = user.window(hwnd.0).filter(|_| !user.style_hidden.hidden(hwnd)).and_then(|window| frame(window, hwnd, pixels, now)) {
        env.outputs.push(Output::Frame(frame));
    }
}

/// 他の DLL の面 (DirectDraw の主面、Direct3D 9 と DXGI の裏の面) を写すために、ウィンドウの面を `draw` で書き換えてホストへ見せる。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、`draw` が拒めば `End`
/// - 後: `draw` が書いたウィンドウの面をホストへの出力に足した @test(sake::guests ddclip::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: user, env
/// - 失敗: 変えうる user — `draw` が書く途中で止まる
/// - 順序: 書いてから描いた印を付け、最後にホストへ見せる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn<F>(&mut User, &mut Env, Hwnd, F) -> Result<(), End>)]
pub(in crate::win) fn draw_over<F: FnOnce(&mut Vec<u8>) -> Result<(), End>>(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd, draw: F) -> Result<(), End> {
    user.draw(hwnd, draw).ok_or(state("面を写すウィンドウが無い"))??;
    present(user, env, hwnd);
    Ok(())
}

/// ウィンドウ `hwnd` が見えていれば、クライアント領域の画素を他の DLL の描いた `pixels` にしてホストへ見せる。
///
/// # 契約
/// - 前: `pixels` はクライアント領域の大きさの、青・緑・赤・0 の並び @caller
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 見えていれば面は `pixels`。見えていなければ何も変わらない @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: user, env
/// - 失敗: 変えうる user — 面を書き換えた後でホストへ見せる途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, &mut Env, Hwnd, Vec<u8>) -> Result<(), End>)]
pub(in crate::win) fn replace_client(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd, pixels: Vec<u8>) -> Result<(), End> {
    if !user.window(hwnd.0).ok_or(state("画素を見せるウィンドウが無い"))?.visible {
        return Ok(());
    }
    draw_over(user, env, hwnd, |surface| {
        *surface = pixels;
        Ok(())
    })
}

/// 面の画素 `pixels` のウィンドウの画面。大きさが無ければ `None`。
///
/// # 契約
/// - 拒む: 面の大きさが無ければ `None`
/// - 後: クライアントの位置と大きさ、時刻 `now`、大きさに合わせた画素のウィンドウの画面
///
/// 篩型で絞らない: 画素はどの長さでも (クライアントの大きさに合わせる)
#[flux_rs::spec(fn(&Window, Hwnd, Vec<u8>, kome::Instant) -> Option<Frame>)]
fn frame(window: &Window, hwnd: Hwnd, mut pixels: Vec<u8>, now: kome::Instant) -> Option<Frame> {
    let layout = window.layout()?;
    pixels.resize(crate::guest::host_len(layout.bytes()), 0);
    Some(Frame { window: hwnd.0, left: window.client.left, top: window.client.top, width: layout.width(), height: layout.height(), at: now, pixels })
}

/// GetDC・ReleaseDC で画面の DC を指すウィンドウか: NULL とデスクトップのウィンドウ (Windows 実機 guest/deskdc.golden:
/// GetDC(GetDesktopWindow()) は画面の DC を返し、ReleaseDC(NULL, その DC) でも返せる)。
///
/// # 契約
/// - 拒む: なし
/// - 後: `hwnd` が 0 か [`super::desktop::DESKTOP`] なら真 @kani(user_screen_window)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn screen_window(hwnd: u32) -> bool {
    hwnd == 0 || hwnd == super::desktop::DESKTOP
}

/// # 契約
/// - 拒む: 無いウィンドウ、別のプロセスのウィンドウ、別のスレッドの CS_OWNDC か CS_CLASSDC のウィンドウなら `End`。DC を作れなければ `Limit(Objects)`
/// - 後: hWnd が NULL かデスクトップのウィンドウなら画面の DC を作って返す (Windows 実機 guest/deskdc.golden)。他は (別のスレッドのウィンドウでも、持ち主に何も送らずに) クライアントの全体へ描くウィンドウの DC を作って覚え、返す。CS_OWNDC と CS_CLASSDC のクラスなら [`kept_dc`] の DC を返す @test(sake::guests screen::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows) @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ウィンドウの持つ DC を作った後で、その状態が無いと分かる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_dc(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "GetDC";
    if screen_window(hwnd) {
        return Ok(Reply::Return(super::needs::screen_dc(ctx)?.0));
    }
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let owner = window.thread;
    if owner != at.thread {
        super::across::same_process(ctx, API, owner)?;
        if kept_kind(ctx.dll(), Hwnd(hwnd)).is_some() {
            return Err(unsupported(API, User32Case::OtherThreadsOwnDc));
        }
    }
    if let Some(kept) = kept_dc(ctx, API, Hwnd(hwnd), None)? {
        return Ok(Reply::Return(kept.0));
    }
    let dc = super::needs::window_dc(ctx, Hwnd(hwnd), None)?;
    ctx.dll_mut().dcs.give(dc, WindowDc { hwnd: Hwnd(hwnd), kind: DcKind::Get });
    Ok(Reply::Return(dc.0))
}

/// # 契約
/// - 拒む: GetDC で得ていない、BeginPaint の、または別のウィンドウの DC、デスクトップのウィンドウへ返す CreateDCA の DC (Windows で測っていない) なら `End`
/// - 後: CreateDCA の表示の装置の DC (hWnd が NULL) は、作ったままなら残して TRUE、消した後なら 0 と ERROR_DC_NOT_FOUND @test(sake::guests createdc::the_default_host_matches_windows)。画面の DC (hWnd が NULL かデスクトップのウィンドウ) なら消して TRUE。デスクトップのウィンドウへ画面の DC でもウィンドウの DC でもない (返した後の) DC を返すと、最後のエラーを変えずに 0 (guest/deskdc.golden)。ウィンドウへもう返した DC も 0 @test(sake::guests endstray::the_default_host_matches_windows)。他は DC を消し、描いた面をホストへ見せて TRUE。使い続ける DC は消さず、描く先も変えない @test(sake::guests screen::the_default_host_matches_windows) @test(sake::guests owndc::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC の覚えを消した後で、DC そのものが無いと分かる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn release_dc(ctx: &mut Ctx<'_, '_, User>, (hwnd, dc): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ReleaseDC";
    if hwnd == 0 && let Some(display) = super::needs::display_dc(ctx, Hgdi(dc)) {
        return match crate::win::gdi32::display::release_answer(display) {
            Release::Keep => {
                super::needs::release_display_dc(ctx, Hgdi(dc));
                Ok(Reply::Return(TRUE))
            }
            Release::Fail(error) => ctx.fail(error, 0),
            Release::Unmeasured => Err(unsupported(API, User32Case::ReleasedDisplayDc)),
        };
    }
    let desktop = hwnd == super::desktop::DESKTOP;
    if screen_window(hwnd) && super::needs::is_screen_dc(ctx, Hgdi(dc)) {
        super::needs::discard_dc(ctx, Hgdi(dc));
        return Ok(Reply::Return(TRUE));
    }
    if desktop && super::needs::display_dc(ctx, Hgdi(dc)).is_some() {
        return Err(unsupported(API, User32Case::DesktopDisplayDc));
    }
    if desktop && ctx.dll().dcs.get(Hgdi(dc)).is_none() {
        return Ok(Reply::Return(0));
    }
    let Some(window) = ctx.dll().dcs.get(Hgdi(dc)) else {
        if ctx.dll().dcs.released(Hgdi(dc), Hwnd(hwnd)) {
            return Ok(Reply::Return(0));
        }
        return Err(unsupported(API, User32Case::DcNotFromGetDc));
    };
    let same = window.hwnd.0 == hwnd;
    match window.kind {
        DcKind::Paint => return Err(unsupported(API, User32Case::BeginPaintDc)),
        // 分け合う DC が別のウィンドウを指していても、同じクラスのウィンドウからなら返せて、描く先は変わらない。
        DcKind::Class(atom) if ctx.dll().window(hwnd).is_some_and(|window| window.atom == atom) => return Ok(present_kept(ctx, window.hwnd)),
        DcKind::Own if same => return Ok(present_kept(ctx, window.hwnd)),
        DcKind::Get if same => {}
        DcKind::Get | DcKind::Own | DcKind::Class(_) => return Err(unsupported(API, User32Case::OtherWindowDc)),
    }
    ctx.dll_mut().dcs.release(Hgdi(dc));
    if !super::needs::remove_dc(ctx, Hgdi(dc)) {
        return Err(state("ウィンドウの DC が無い"));
    }
    let (user, _, env) = ctx.parts();
    present(user, env, Hwnd(hwnd));
    Ok(Reply::Return(TRUE))
}

/// 使い続ける DC を返した: DC は残し、描く先のウィンドウ `owner` の描いた面をホストへ見せる。
///
/// # 契約
/// - 後: 描いた面を見せて TRUE @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
fn present_kept(ctx: &mut Ctx<'_, '_, User>, owner: Hwnd) -> Reply {
    let (user, _, env) = ctx.parts();
    present(user, env, owner);
    Reply::Return(TRUE)
}

/// DC `dc` の描く先のウィンドウの値 (WindowFromDC の答え)。
///
/// # 契約
/// - 拒む: 表示の装置の DC (CreateDCA)、NULL の他の DC でないハンドルなら `None` (Windows で測っていない)
/// - 後: ウィンドウの DC は描く先のウィンドウ、GetDC の画面の DC はデスクトップのウィンドウ、メモリの DC と NULL は 0 @test(sake::guests classdc::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> Option<u32>)]
fn shown_window(ctx: &Ctx<'_, '_, User>, dc: u32) -> Option<u32> {
    let handle = Hgdi(dc);
    let aim = if let Some(shown) = ctx.dll().dcs.get(handle) {
        DcAim::Window(shown.hwnd)
    } else if dc == 0 || super::needs::is_memory_dc(ctx, handle) {
        DcAim::Nothing
    } else if super::needs::is_screen_dc(ctx, handle) && super::needs::display_dc(ctx, handle).is_none() {
        DcAim::Screen
    } else {
        DcAim::Other
    };
    aim.shown()
}

/// DC の描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DcAim {
    /// ウィンドウの DC。
    Window(Hwnd),
    /// メモリの DC と NULL。
    Nothing,
    /// GetDC の画面の DC。
    Screen,
    /// 表示の装置の DC と、DC でないハンドル。
    Other,
}

impl DcAim {
    /// WindowFromDC の答え。
    ///
    /// # 契約
    /// - 拒む: `Other` なら `None` (Windows で測っていない)
    /// - 後: ウィンドウの DC はそのウィンドウ、画面の DC はデスクトップのウィンドウ、描く先の無い DC は 0 @test(sake::guests widewin::the_default_host_matches_windows) @kani(user_drawn_window)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
    const fn shown(self) -> Option<u32> {
        match self {
            DcAim::Window(hwnd) => Some(hwnd.0),
            DcAim::Nothing => Some(0),
            DcAim::Screen => Some(super::desktop::DESKTOP),
            DcAim::Other => None,
        }
    }
}

/// # 契約
/// - 拒む: [`shown_window`] の答えの無い DC なら `End`
/// - 後: [`shown_window`] の答え。最後のエラーは変えない @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(super) fn window_from_dc(ctx: &mut Ctx<'_, '_, User>, (dc,): (u32,)) -> Result<Reply, End> {
    shown_window(ctx, dc).map(Reply::Return).ok_or(unsupported("WindowFromDC", User32Case::NotWindowDc))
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
/// - 拒む: 無いウィンドウか、別のスレッドのウィンドウなら `End`
/// - 後: 呼んだスレッドのウィンドウである
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<(), End>)]
pub(super) fn own(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<(), End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?;
    if window.thread != at.thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    Ok(())
}

/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでなければ `End`。DC を作れなければ `Limit(Objects)`
/// - 後: 更新の領域を空にしてその領域 (WS_CLIPCHILDREN なら見える子の下を除く) だけへ描く DC を作り、見せてから枠を描いていない子なら WM_NCPAINT を、消去を求められていれば WM_ERASEBKGND を送ってから PAINTSTRUCT を書く列を始める @test(sake::guests childshow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 更新の領域を取り出した後で DC を作れずに止まる
/// - 順序: WM_ERASEBKGND を送り終えてから PAINTSTRUCT を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn begin_paint(ctx: &mut Ctx<'_, '_, User>, (hwnd, out): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "BeginPaint";
    own(ctx, API, hwnd)?;
    let handle = Hwnd(hwnd);
    let window = ctx.dll_mut().windows.get_mut(&handle).ok_or(state("ウィンドウが無い"))?;
    // 更新の領域は BeginPaint で空になり、DC はその領域だけへ描く (Windows 実機: 離れた二つの
    // 矩形の間は描かれない)。
    let update = core::mem::take(&mut window.update);
    let erase = window.erase;
    let unframed = window.border.painted();
    let update = super::needs::uncovered(ctx.dll(), handle, update);
    let rect = update.bounds().map_or(Rect::default(), |area| {
        let side = |value: i64| i32::try_from(value).unwrap_or(0);
        Rect { left: side(area.left), top: side(area.top), right: side(area.right), bottom: side(area.bottom) }
    });
    let dc = if let Some(kept) = kept_dc(ctx, "BeginPaint", handle, Some(update.clone()))? { kept } else {
        let dc = super::needs::window_dc(ctx, handle, Some(update))?;
        ctx.dll_mut().dcs.give(dc, WindowDc { hwnd: handle, kind: DcKind::Paint });
        dc
    };
    let painting = Painting { hwnd: handle, dc, out, rect, eip: at.eip };
    let mut steps = Vec::new();
    if unframed {
        steps.push(super::child::frame_step(handle));
    }
    if erase {
        steps.push(Step::Send(Send { hwnd: handle, message: WM_ERASEBKGND, wparam: Param::Value(dc.0), lparam: Param::Value(0), check: Check::Erase(handle) }));
    }
    seq::run(ctx, at.thread, steps, Done::BeginPaint(painting))
}

/// BeginPaint の終わり: PAINTSTRUCT を書いて DC を返す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: PAINTSTRUCT の先頭 (DC、消していない印、更新の矩形) を書いて DC を返す。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
pub(super) fn begin_paint_done(ctx: &mut Ctx<'_, '_, User>, painting: Painting) -> Result<Reply, End> {
    let unerased = ctx.dll().window(painting.hwnd.0).is_some_and(|window| window.unerased);
    let mut bytes = Vec::with_capacity(PAINTSTRUCT_HEAD);
    bytes.extend_from_slice(&painting.dc.0.to_le_bytes());
    bytes.extend_from_slice(&u32::from(unerased).to_le_bytes());
    bytes.extend_from_slice(&painting.rect.bytes());
    bytes.extend_from_slice(&[0; 8]);
    if let Err(fault) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(painting.out), &bytes).or_fault()? {
        return Ok(Reply::Raise(access_violation(painting.eip, fault)));
    }
    Ok(Reply::Return(painting.dc.0))
}

/// EndPaint が PAINTSTRUCT の DC にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ended {
    /// 返して描いた面を見せる。
    Release,
    /// 描ける範囲を戻して描いた面を見せる (ウィンドウの持つ DC)。
    Keep,
    /// 何もせずに ERROR_DC_NOT_FOUND (NULL の DC)。
    Missing,
    /// 何もしない (もう返した DC)。
    Again,
    /// Windows で測っていない。
    Refused(User32Case),
}

/// EndPaint が PAINTSTRUCT の `dc` にすること。`given` はまだ返していない DC の、EndPaint のウィンドウのものかと出どころ。
/// `released` は EndPaint のウィンドウの最後に返した DC か (Windows 実機 guest/endstray.golden・owndc.golden)。
///
/// # 契約
/// - 後: EndPaint のウィンドウの DC は BeginPaint のものも GetDC のものも返し、使い続けるもの (CS_OWNDC・CS_CLASSDC) は残す。NULL は `Missing`、もう返した DC は `Again`。別のウィンドウの DC と知らない値は `Refused` @test(sake::guests endstray::the_default_host_matches_windows) @kani(user_end_paint)
///
/// 篩型で絞らない: DC はどの値でも (0 かを見るだけ)
#[flux_rs::spec(fn(Hgdi, Option<(bool, DcKind)>, bool) -> Ended)]
pub(super) const fn ended(dc: Hgdi, given: Option<(bool, DcKind)>, released: bool) -> Ended {
    let Some((same, kind)) = given else {
        if dc.0 == 0 {
            return Ended::Missing;
        }
        return if released { Ended::Again } else { Ended::Refused(User32Case::DcNotFromBeginPaint) };
    };
    if !same {
        return Ended::Refused(User32Case::OtherWindowBeginPaintDc);
    }
    match kind {
        DcKind::Paint | DcKind::Get => Ended::Release,
        DcKind::Own | DcKind::Class(_) => Ended::Keep,
    }
}

/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、別のウィンドウの DC、または渡したことのない (最後に返したのでもない) DC なら `End`
/// - 後: PAINTSTRUCT の DC (BeginPaint のものも GetDC のものも) を消し、描いた面をホストへ見せて TRUE。DC が NULL なら何もせずに ERROR_DC_NOT_FOUND にして TRUE、もう返した DC なら何もせずに TRUE @test(sake::guests endstray::the_default_host_matches_windows)。ウィンドウの持つ DC は消さずに描ける範囲をクライアントの全体へ戻す。読めなければ access violation @test(sake::guests owndc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC の覚えを消した後で、DC そのものが無いと分かる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn end_paint(ctx: &mut Ctx<'_, '_, User>, (hwnd, paint): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "EndPaint";
    own(ctx, API, hwnd)?;
    let mut head = [0u8; 4];
    if let Err(fault) = abi::read_into(ctx.core().process, ctx.env(), Va::new(paint), &mut head).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let dc = Hgdi(u32::from_le_bytes(head));
    let given = ctx.dll().dcs.get(dc).map(|given| (given.hwnd.0 == hwnd, given.kind));
    match ended(dc, given, ctx.dll().dcs.released(dc, Hwnd(hwnd))) {
        Ended::Release => {}
        Ended::Keep => {
            super::needs::aim_dc(ctx, dc, Hwnd(hwnd), None)?;
            return Ok(present_kept(ctx, Hwnd(hwnd)));
        }
        Ended::Missing => return ctx.fail(WinError::DC_NOT_FOUND, TRUE),
        Ended::Again => return Ok(Reply::Return(TRUE)),
        Ended::Refused(case) => return Err(unsupported(API, case)),
    }
    ctx.dll_mut().dcs.release(dc);
    if !super::needs::remove_dc(ctx, dc) {
        return Err(state("ウィンドウの DC が無い"));
    }
    let (user, _, env) = ctx.parts();
    present(user, env, Hwnd(hwnd));
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 呼んだスレッドのでない、隠れた親の無い、または見える子のあるウィンドウなら `End`
/// - 後: ウィンドウが NULL なら何もせずに TRUE (Windows 実機 guest/invalall.golden: 呼んだプロセスのウィンドウには何も届かず、更新の領域も変わらない)。動画を映すウィンドウは何も変えず TRUE @test(sake::guests mcivideo::the_default_host_matches_windows)。見えない子は何もせず TRUE @test(sake::guests ownedtool::the_default_host_matches_windows)。他は矩形 (0 ならクライアントの全体) をクライアントに切り詰めて更新の領域に足し、`erase` で空でなければ消去を求める。矩形を読めなければ access violation @test(sake::guests invalall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 矩形を読むために借りた後で止まる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn invalidate_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect, erase): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "InvalidateRect";
    let mut bytes = [0u8; 16];
    if rect != 0 && let Err(fault) = abi::read_into(ctx.core().process, ctx.env(), Va::new(rect), &mut bytes).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    if hwnd == 0 {
        return Ok(Reply::Return(TRUE));
    }
    // 動画を映すウィンドウの描き直しは、動画のスレッドが今の絵を描き直すので、絵は変わらない (Windows 実機 guest/mcivideo.golden)。
    if ctx.dll().window(hwnd).is_some_and(|window| window.role == super::Role::Screen) {
        return Ok(Reply::Return(TRUE));
    }
    own(ctx, API, hwnd)?;
    let bounds = super::seq::window_bounds(ctx, Hwnd(hwnd))?;
    let area = if rect == 0 { bounds } else {
        let given = Rect::from_bytes(bytes);
        Area { left: i64::from(given.left), top: i64::from(given.top), right: i64::from(given.right), bottom: i64::from(given.bottom) }.intersect(bounds)
    };
    let children_shown = super::family::descendants(ctx.dll(), Hwnd(hwnd)).into_iter().any(|child| super::family::shown(ctx.dll(), child));
    let shown = super::family::shown(ctx.dll(), Hwnd(hwnd));
    let window = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)).ok_or(state("ウィンドウが無い"))?;
    if !shown {
        // 見えないウィンドウは、子も親の無いものも更新の領域を持たない (Windows 実機 guest/ownedtool.golden・vclform.golden の invalidate: TRUE を
        // 返し、WM_PAINT は来ない)。
        return Ok(Reply::Return(TRUE));
    }
    if children_shown {
        return Err(unsupported(API, User32Case::InvalidateParentOfChildren));
    }
    window.update.add(area);
    if erase != 0 && !area.is_empty() {
        window.erase = true;
    }
    Ok(Reply::Return(TRUE))
}

/// 更新の領域を囲む `bounds` の RECT の四つの辺。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない辺があれば `None` @kani(user_update_sides)
/// - 後: 左・上・右・下。領域が空 (`None`) なら四つとも 0 @kani(user_update_sides)
///
/// 篩型で絞らない: 辺はどの値でも (届かなければ None で返す全関数)
#[flux_rs::spec(fn(Option<Area>) -> Option<[i32; _]>)]
pub(super) fn update_sides(bounds: Option<Area>) -> Option<[i32; 4]> {
    let Some(Area { left, top, right, bottom }) = bounds else { return Some([0; 4]) };
    let side = |value: i64| i32::try_from(value).ok();
    Some([side(left)?, side(top)?, side(right)?, side(bottom)?])
}

/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、消去を送る (`erase` が 0 でない)、書けない長方形なら `End`
/// - 後: 更新の領域を囲む長方形 (クライアントの座標。空なら 0,0,0,0) を書いて、空でなければ TRUE、空なら FALSE (最後のエラーは変えない)。NULL の長方形には書かない @test(sake::guests formstay::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_update_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect, erase): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetUpdateRect";
    own(ctx, API, hwnd)?;
    if erase != 0 {
        return Err(unsupported(API, User32Case::UpdateRectErase));
    }
    let bounds = ctx.dll().window(hwnd).ok_or(state("ウィンドウが無い"))?.update.bounds();
    if rect != 0 {
        let sides = update_sides(bounds).ok_or(state("更新の領域の座標"))?;
        let bytes = crate::guest::le_bytes(&sides.map(i32::cast_unsigned));
        if let Err(reply) = ctx.write_or_raise(Va::new(rect), &bytes)? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(if bounds.is_some() { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでないか、親の更新の領域が子の下の他にもあるゲストのクラスの子なら `End`
/// - 後: ウィンドウが見えていて更新の領域のあるゲストのクラスの子なら、親の更新の領域から子の下を除く ([`Window::release`])。ウィンドウと子孫のうち、見えていて更新の領域があるものへ親から順に WM_PAINT を直に送り、それぞれの [`painted`] の後で TRUE @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests paintkids::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WM_PAINT を送る列を積んだ後で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(super) fn update_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    const API: &str = "UpdateWindow";
    own(ctx, API, hwnd)?;
    // 更新の領域があれば WM_PAINT を直に送り、続けて子孫へも送って TRUE を返す (Windows 実機 guest/bootdlg.golden)。
    let children = super::family::descendants(ctx.dll(), Hwnd(hwnd));
    let own = seq::needs_paint(ctx.dll(), Hwnd(hwnd));
    if !own && !children.iter().any(|child| seq::needs_paint(ctx.dll(), *child)) {
        return Ok(Reply::Return(TRUE));
    }
    let window = ctx.dll().window(hwnd).ok_or(state("ウィンドウが無い"))?;
    let rect = window.window;
    if own && let super::Family::Child { parent, .. } = window.family && window.role == super::Role::Guest {
        let under = ctx.dll_mut().windows.get_mut(&parent).ok_or(state("子の親が無い"))?;
        if !under.release(rect) {
            return Err(unsupported(API, User32Case::UpdateChildOverParent));
        }
    }
    if !children.is_empty() {
        let steps = core::iter::once(Hwnd(hwnd)).chain(children).map(Step::Paint).collect();
        return seq::run(ctx, ctx.at().thread, steps, Done::Value(TRUE));
    }
    // 更新の領域があれば WM_PAINT を直に送り、TRUE を返す (Windows 実機)。
    let then = Then::Painted { hwnd: Hwnd(hwnd), sender: PaintSender::Update };
    super::api::send(ctx, Hwnd(hwnd), WM_PAINT, Arg::Value(0), Arg::Value(0), then)
}

/// WM_PAINT を送った者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintSender {
    /// UpdateWindow。答えは TRUE。
    Update,
    /// 取り出したメッセージを配った者。
    Dispatch(Dispatcher),
}

/// WM_PAINT の手続きが戻ったウィンドウに、Windows が消去を送るか。
///
/// # 契約
/// - 後: 見えていて (`visible`)、消去を求められたままで (`erase`)、更新の領域が残っている (`empty` でない) なら真 @test(sake::guests enddisp::the_default_host_matches_windows) @kani(user_paint_erase_left)
#[flux_rs::spec(fn(bool, bool, bool) -> bool)]
pub(super) const fn erase_left(visible: bool, erase: bool, empty: bool) -> bool {
    visible && erase && !empty
}

/// WM_PAINT の手続きが戻った後: 手続きが描き直しを済ませずに消去が残っていれば、Windows が WM_ERASEBKGND を送る
/// (Windows 実機 guest/enddisp.golden: 更新の領域は残って次の WM_PAINT が来るが、消去は一度だけで、手続きが 0 を返したら次の
/// BeginPaint の fErase が 1 になる)。
///
/// # 契約
/// - 拒む: DC を作れなければ `End`
/// - 後: 見えていて更新の領域と消去が残っていれば WM_ERASEBKGND を送り、消去の答えを覚える。そうでなければ何も送らない。答えは UpdateWindow なら TRUE、DispatchMessageA なら手続きの結果で、ダイアログの輪は次のメッセージへ進む @test(sake::guests enddisp::the_default_host_matches_windows) @test(sake::guests endstray::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消去の列を積んだ後で止まる
///
/// 篩型で絞らない: 手続きの結果はどの値でも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, PaintSender, u32) -> Result<Reply, End>)]
pub(super) fn painted(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, sender: PaintSender, result: u32) -> Result<Reply, End> {
    let done = match sender {
        PaintSender::Update => Done::Value(TRUE),
        PaintSender::Dispatch(Dispatcher::Guest(_)) => Done::Value(result),
        PaintSender::Dispatch(Dispatcher::Dialog(dialog)) => Done::Modal(dialog),
    };
    let thread = ctx.at().thread;
    seq::run(ctx, thread, erase_step(ctx.dll(), hwnd).into_iter().collect(), done)
}

/// WM_PAINT の手続きが戻ったウィンドウ `hwnd` に残った消去 ([`erase_left`]) を送る段。
///
/// # 契約
/// - 拒む: 送る消去が残っていなければ `None`
/// - 後: 消去の答えを覚える WM_ERASEBKGND の段 @test(sake::guests enddisp::the_default_host_matches_windows) @test(sake::guests paintkids::the_default_host_matches_windows)
pub(super) fn erase_step(user: &User, hwnd: Hwnd) -> Option<Step> {
    let left = user.window(hwnd.0).is_some_and(|window| erase_left(super::family::shown(user, hwnd), window.erase, window.update.is_empty()));
    left.then_some(Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) }))
}

/// 測った、隠れたウィンドウの全体への RedrawWindow の旗: RDW_INVALIDATE | RDW_ERASE (Windows 実機 guest/qlieconf.golden の redraw) と、
/// それに RDW_ALLCHILDREN | RDW_FRAME を足したものと、さらに RDW_UPDATENOW を足したもの (guest/flatsb.golden の redraw)。
const REDRAW_FLAGS: [u32; 3] = [0x0005, 0x0485, 0x0585];

/// RedrawWindow が何もしないと測った形か: 隠れた (`visible` が偽) ウィンドウの全体 (`whole`) への [`REDRAW_FLAGS`]。
///
/// # 契約
/// - 後: 測った形なら真 @test(sake::guests flatsb::the_default_host_matches_windows) @kani(user_redraw_hidden)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(bool, bool, u32) -> bool)]
pub(super) const fn redraws_nothing(visible: bool, whole: bool, flags: u32) -> bool {
    let [client, plain, now] = REDRAW_FLAGS;
    !visible && whole && (flags == client || flags == plain || flags == now)
}

/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、[`redraws_nothing`] でない形なら `End`
/// - 後: 隠れたウィンドウには描き直すものが無いので、何も送らず最後のエラーを変えずに TRUE @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn redraw_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect, region, flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RedrawWindow";
    own(ctx, API, hwnd)?;
    if !redraws_nothing(super::family::shown(ctx.dll(), Hwnd(hwnd)), rect == 0 && region == 0, flags) {
        return Err(unsupported(API, User32Case::RedrawForm));
    }
    Ok(Reply::Return(TRUE))
}
