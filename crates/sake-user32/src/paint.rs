//! 描画の関数: GetDC・ReleaseDC・BeginPaint・EndPaint・InvalidateRect・UpdateWindow と、描いた
//! ウィンドウの面をホストへ見せること。

pub use sake_user32_core::styles::CS_OWNDC;
use sake_user32_core::invalidate;
use sake_user32_core::stray::Strays;
use sake_user32_core::dcwindow::{DcAim, Lookup};
use sake_user32_core::updatewindow::{Flush, Updating};
use sake_user32_core::windowdc::{Draw, Drawn, Frame, Framed, Framing, KeptDcs};
use sake_user32_core::endpaint::{Ending, Finish};
use sake_user32_core::releasedc::{Worked, Facts, Releasing, Work};
use sake_save::Save;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use core::fmt::Debug;
use sake_user32_core::beginpaint::{Beginning, Beginnings, Erased, Erasing, NcPaint, head, paint_rect};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::abi::{self, Guest};

use super::defproc::WM_ERASEBKGND;
use super::msg::Dispatcher;
use super::retrieve::WM_PAINT;
use super::seq::{self, Check, Done, Param, Send, Step};
use super::{Hwnd, Rect};
use sake::{end::{End, Unsupported}, win::portable::PaintStructAt};
use sake::win::api::{TRUE, unsupported};
use crate::then::UserThen;
use sake::win::callback::Arg;
use sake_gdi32::Hgdi;
use sake_gdi32::surface::Region;
use sake::win::{Reply, access_violation, state};

pub(crate) mod dcex;
pub use sake_user32_core::dctable::{DcKind, Dcs, WindowDc};
use sake_user32_core::dctable::{Left, erase_left};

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
/// - 失敗: 変えうる ctx — DC を作った後で、その状態が無いと分かる
fn kept_dc(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, system: Option<Region>) -> Result<Option<Hgdi>, End> {
    let kind = kept_kind(ctx.dll(), hwnd);
    if kind.is_none() && super::needs::surfaces(ctx).1.keeps_dc(hwnd) {
        return Err(unsupported(api, User32Case::DcAfterStyleHide));
    }
    super::needs::surfaces(ctx).1.settle(hwnd);
    let Some(kind) = kind else { return Ok(None) };
    let Some((handle, before)) = ctx.dll().dcs.kept(kind, hwnd) else {
        let dc = super::needs::window_dc(ctx, hwnd, system)?;
        ctx.dll_mut().dcs.give(dc, WindowDc { hwnd, kind });
        return Ok(Some(dc));
    };
    if before != hwnd {
        super::needs::present(ctx, before);
        ctx.dll_mut().dcs.give(handle, WindowDc { hwnd, kind });
    }
    super::needs::aim_dc(ctx, handle, hwnd, system)?;
    Ok(Some(handle))
}

/// WindowFromDC の借りる状態 (何も借りず、DC の描く先は [`Lookup`] で調べる)。
pub(crate) const fn dc_lookup(_: &mut Ctx<'_, '_, User>) {}

impl Carry<User> for Lookup {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<DcAim, N>, End> {
        let handle = Hgdi(self.dc.0);
        let aim = if let Some(given) = ctx.dll().dcs.get(handle) {
            DcAim::Window(given.hwnd)
        } else if self.dc.0 == 0 || super::needs::is_memory_dc(ctx, handle) {
            DcAim::Nothing
        } else if super::needs::is_screen_dc(ctx, handle) && super::needs::display_dc(ctx, handle).is_none() {
            DcAim::Screen
        } else {
            DcAim::Other
        };
        Ok(Carried::Now(aim, keep))
    }

    fn received(_: Arrived<'_>) -> Result<DcAim, End> {
        Err(state("DC の描く先は、後から届かない"))
    }
}

/// 途中の BeginPaint: WM_ERASEBKGND を送った後に PAINTSTRUCT を書く。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Painting {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 渡す DC。
    pub dc: Hgdi,
    /// PAINTSTRUCT のアドレス。
    pub out: PaintStructAt,
    /// rcPaint (更新の領域を囲む矩形。空なら 0)。
    pub rect: Rect,
    /// 呼んだ命令の位置 (書けない PAINTSTRUCT の例外)。
    pub eip: u32}

/// 呼んだスレッドのウィンドウ。
pub(super) fn own(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<(), End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?;
    if window.thread != at.thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    Ok(())
}

/// BeginPaint の借りる状態。
pub(crate) fn beginning<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Beginning<'a> {
    let thread = ctx.thread();
    let User { windows, paints, .. } = ctx.dll_mut();
    Beginning { windows, paints, thread }
}

impl Carry<User> for Beginnings {
    /// # 契約
    /// - 拒む: DC を作れなければ `Limit(Objects)`
    /// - 後: 描く所だけへ描く DC を作り、枠と消去を送ってから PAINTSTRUCT を書く列を始める
    /// - 順序: WM_ERASEBKGND を送り終えてから PAINTSTRUCT を書く
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, _: Keep<N>) -> Result<Carried<(), N>, End> {
        let at = ctx.at();
        let Beginnings { hwnd, out, update, frame, erase } = self;
        let update = super::needs::surfaces(ctx).1.on_screen(hwnd, &update);
        let rect = paint_rect(&update);
        let frame = match frame {
            NcPaint::Unpainted => Some(super::exposure::frame_region(ctx, hwnd, &update)?),
            NcPaint::Painted => None};
        let dc = if let Some(kept) = kept_dc(ctx, "BeginPaint", hwnd, Some(update.clone()))? {
            kept
        } else {
            let dc = super::needs::window_dc(ctx, hwnd, Some(update))?;
            ctx.dll_mut().dcs.give(dc, WindowDc { hwnd, kind: DcKind::Paint });
            dc
        };
        let painting = Painting { hwnd, dc, out, rect, eip: at.eip };
        let mut steps = Vec::new();
        if let Some(region) = frame {
            steps.push(super::child::frame_step(hwnd, region));
        }
        if erase == Erasing::Send {
            steps.push(Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Value(dc.0), lparam: Param::Value(0), check: Check::Erase(hwnd) }));
        }
        seq::run(ctx, at.thread, steps, Done::BeginPaint(painting)).map(Carried::Later)
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("BeginPaint は頼みから戻らない"))
    }
}

/// BeginPaint の終わり: PAINTSTRUCT を書いて DC を返す。
pub(super) fn begin_paint_done(ctx: &mut Ctx<'_, '_, User>, painting: Painting) -> Result<Reply, End> {
    let unerased = ctx.dll().paints.get(painting.hwnd).is_some_and(|paint| paint.unerased);
    let erased = if unerased { Erased::Left } else { Erased::Done };
    let bytes = head(painting.dc.0, erased, painting.rect);
    let bytes = painting.out.encoded(&bytes).map_err(|lost| End::Unsupported(Unsupported::Wide { api: "BeginPaint", lost }))?;
    if let Err(fault) = abi::write_bytes(ctx.core().process, ctx.env(), painting.out.at(), &bytes).or_fault()? {
        return Ok(Reply::Raise(access_violation(painting.eip, fault)));
    }
    Ok(Reply::Return(painting.dc.0))
}

/// WM_PAINT を送った者。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum PaintSender {
    /// UpdateWindow。答えは TRUE。
    Update,
    /// 取り出したメッセージを配った者。
    Dispatch(Dispatcher)}

/// WM_PAINT の手続きが戻った後: 手続きが描き直しを済ませずに消去が残っていれば、Windows が WM_ERASEBKGND を送る
/// (Windows 実機 guest/enddisp.golden: 更新の領域は残って次の WM_PAINT が来るが、消去は一度だけで、手続きが 0 を返したら次の
/// BeginPaint の fErase が 1 になる)。
///
/// # 契約
/// - 拒む: DC を作れなければ `End`
/// - 後: 見えていて更新の領域と消去が残っていれば WM_ERASEBKGND を送り、消去の答えを覚える。そうでなければ何も送らない。答えは UpdateWindow なら TRUE、DispatchMessageA なら手続きの結果で、ダイアログの輪は次のメッセージへ進む @test(sake::guests enddisp::the_default_host_matches_windows) @test(sake::guests endstray::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 消去の列を積んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, PaintSender, u32) -> Result<Reply, End>)]
pub(super) fn painted(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, sender: PaintSender, result: u32) -> Result<Reply, End> {
    let done = match sender {
        PaintSender::Update => Done::Value(TRUE),
        PaintSender::Dispatch(dispatcher) => dispatcher.done(result)};
    let thread = ctx.at().thread;
    seq::run(ctx, thread, erase_step(ctx.dll(), hwnd).into_iter().collect(), done)
}

/// WM_PAINT の手続きが戻ったウィンドウ `hwnd` に残った消去 ([`erase_left`]) を送る段。
///
/// # 契約
/// - 拒む: 送る消去が残っていなければ `None`
/// - 後: 消去の答えを覚える WM_ERASEBKGND の段 @test(sake::guests enddisp::the_default_host_matches_windows) @test(sake::guests paintkids::the_default_host_matches_windows)
pub(super) fn erase_step(user: &User, hwnd: Hwnd) -> Option<Step> {
    let left = user.paints.get(hwnd).is_some_and(|paint| erase_left(Left { visible: user.windows.shown(hwnd), erase: paint.erase, empty: paint.update.is_empty() }));
    left.then_some(Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) }))
}

/// UpdateWindow の借りる状態。
pub(crate) fn updating<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Updating<'a> {
    let thread = ctx.thread();
    let User { windows, paints, roles, .. } = ctx.dll_mut();
    Updating { windows, paints, classes: roles, thread }
}

impl sake_user32_core::updatewindow::GuestClasses for crate::roles::Roles {
    fn guest_class(&self, hwnd: Hwnd) -> bool {
        self.of(hwnd).guest_class()
    }
}

impl Carry<User> for Flush {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, _: Keep<N>) -> Result<Carried<(), N>, End> {
        let reply = match self {
            Flush::Tree(windows) => seq::run(ctx, ctx.at().thread, windows.into_iter().map(Step::Paint).collect(), Done::Value(TRUE))?,
            Flush::One(hwnd) => super::api::send(ctx, hwnd, WM_PAINT, Arg::Value(0), Arg::Value(0), UserThen::Painted { hwnd, sender: PaintSender::Update }.then())?};
        Ok(Carried::Later(reply))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("WM_PAINT の知らせは、UpdateWindow に戻らない"))
    }
}

/// RedrawWindow の借りる状態。
pub(crate) fn redrawing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> sake_user32_core::redrawwindow::Redrawing<'a> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let (user, _, _, env) = ctx.layers();
    let User { windows, paints, roles, inherited, ime_windows, .. } = user;
    let strays = Strays { combo: inherited, ime: ime_windows };
    let view = invalidate::View { windows, paints, strays, screens: roles, thread, guest: sake::win::step::Guest::new(env, process) };
    sake_user32_core::redrawwindow::Redrawing { view, classes: roles }
}

/// GetWindowDC の借りる状態。
pub(crate) fn framing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Framing<'a> {
    let (thread, user) = (ctx.thread(), ctx.dll());
    Framing { windows: &user.windows, kept: user, thread }
}

impl KeptDcs for User {
    fn keeps_dc(&self, hwnd: Hwnd) -> bool {
        kept_kind(self, hwnd).is_some()
    }
}

impl Carry<User> for Draw {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Drawn, N>, End> {
        const API: &str = "GetDC";
        let reply = match self {
            Draw::Screen => Drawn::Dc(super::needs::screen_dc(ctx)?.0),
            Draw::SameProcess { owner } => {
                super::across::same_process(ctx, API, owner)?;
                Drawn::Checked
            }
            Draw::Window { hwnd } => {
                if let Some(kept) = kept_dc(ctx, API, hwnd, None)? {
                    Drawn::Dc(kept.0)
                } else {
                    let dc = super::needs::window_dc(ctx, hwnd, None)?;
                    ctx.dll_mut().dcs.give(dc, WindowDc { hwnd, kind: DcKind::Get });
                    Drawn::Dc(dc.0)
                }
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Drawn, End> {
        Err(state("DC の答えは、後から届かない"))
    }
}

impl Carry<User> for Frame {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Framed, N>, End> {
        let reply = match self {
            Frame::SameProcess { owner } => {
                super::across::same_process(ctx, "GetWindowDC", owner)?;
                Framed::Checked
            }
            Frame::Whole { hwnd, window } => {
                if super::needs::surfaces(ctx).1.frame(hwnd, window) {
                    let dc = ctx.under_mut().whole_dc(hwnd, None).ok_or(End::Limit(kome::Resource::Objects))?;
                    ctx.dll_mut().dcs.give(dc, WindowDc { hwnd, kind: DcKind::Get });
                    Framed::Dc(dc.0)
                } else {
                    Framed::Child
                }
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Framed, End> {
        Err(state("枠の DC の答えは、後から届かない"))
    }
}

/// EndPaint の借りる状態。
pub(crate) fn ending<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Ending<'a> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let (user, _, _, env) = ctx.layers();
    Ending { windows: &user.windows, dcs: &user.dcs, thread, guest: sake::win::step::Guest::new(env, process) }
}

impl Carry<User> for Finish {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Finish::Release { hwnd, dc } => {
                give_back(ctx, hwnd, Hgdi(dc))?;
            }
            Finish::Keep { hwnd, dc } => {
                super::needs::aim_dc(ctx, Hgdi(dc), hwnd, None)?;
                super::needs::present(ctx, hwnd);
            }
        }
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("EndPaint の後始末の答えは、後から届かない"))
    }
}

/// ReleaseDC の借りる状態。
pub(crate) fn releasing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Releasing<'a> {
    let user = ctx.dll();
    Releasing { windows: &user.windows, dcs: &user.dcs }
}

impl Carry<User> for Work {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Worked, N>, End> {
        let reply = match self {
            Work::Inspect(dc) => {
                let dc = Hgdi(dc);
                Worked::Facts(Facts { display: super::needs::display_dc(ctx, dc), screen: super::needs::is_screen_dc(ctx, dc) })
            }
            Work::ReleaseDisplay(dc) => {
                super::needs::release_display_dc(ctx, Hgdi(dc));
                Worked::Made
            }
            Work::Discard(dc) => {
                super::needs::discard_dc(ctx, Hgdi(dc));
                Worked::Made
            }
            Work::Present { owner } => {
                super::needs::present(ctx, owner);
                Worked::Made
            }
            Work::Remove { hwnd, dc } => {
                give_back(ctx, hwnd, Hgdi(dc))?;
                Worked::Made
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Worked, End> {
        Err(state("ReleaseDC の頼みの答えは、後から届かない"))
    }
}

/// 一時の DC `dc` を返して消し、`hwnd` の描いた面をホストへ見せる。
fn give_back(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi) -> Result<(), End> {
    ctx.dll_mut().dcs.release(dc);
    if !super::needs::remove_dc(ctx, dc) {
        return Err(state("ウィンドウの DC が無い"));
    }
    super::needs::present(ctx, hwnd);
    Ok(())
}

/// 更新の領域の関数の借りる状態。
pub(crate) fn update_view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> invalidate::View<'a> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let (user, _, _, env) = ctx.layers();
    let User { windows, paints, roles, inherited, ime_windows, .. } = user;
    let strays = Strays { combo: inherited, ime: ime_windows };
    invalidate::View { windows, paints, strays, screens: roles, thread, guest: sake::win::step::Guest::new(env, process) }
}

impl invalidate::Screens for crate::roles::Roles {
    fn is_screen(&self, hwnd: Hwnd) -> bool {
        *self.of(hwnd) == super::Role::Screen
    }
}
